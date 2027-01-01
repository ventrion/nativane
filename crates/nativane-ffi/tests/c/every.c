/* Every function of the ABI is called with valid arguments and does what it
   says: a property reaches the core with its value, an event arrives with its
   payload. What there is comes from the spec, through every.h; this file only
   knows types. The last test fails for a function that nothing has called. */

#include <time.h>

#include "scene.h"

static struct {
    const char *name;
    int calls;
} functions[] = {
#define FUNCTION(name) {#name, 0},
    EVERY_FUNCTION(FUNCTION)
#undef FUNCTION
};

static void count_call(const char *name)
{
    for (size_t i = 0; i < COUNT(functions); i++)
        if (strcmp(functions[i].name, name) == 0) {
            functions[i].calls++;
            return;
        }
    fprintf(stderr, "%s is not in the list\n", name);
    exit(1);
}

/* The function, which is counted as called. */
#define USE(function) (count_call(#function), function)

/* ---- Properties ---- */

#define CHECK_PROPERTY(node, name, expected) \
    CHECK_TEXT(nva_test_property(node, name), expected)

static void bool_arrives(nva_node node, const char *name, nva_status (*set)(nva_node, nva_bool))
{
    CHECK(set(node, 0) == NVA_OK);
    CHECK_PROPERTY(node, name, "Bool(false)");
    /* Everything but 0 is true. */
    const nva_bool truths[] = {2, INT32_MIN, -1, 1};
    for (size_t i = 0; i < COUNT(truths); i++) {
        CHECK(set(node, 0) == NVA_OK && set(node, truths[i]) == NVA_OK);
        CHECK_PROPERTY(node, name, "Bool(true)");
    }
}

static void f64_arrives(nva_node node, const char *name, nva_status (*set)(nva_node, double),
                        double min)
{
    CHECK(set(node, 1234.0625) == NVA_OK);
    CHECK_PROPERTY(node, name, "F64(1234.0625)");
    if (isfinite(min)) {
        char expected[64];
        CHECK(set(node, min) == NVA_OK);
        snprintf(expected, sizeof expected, "F64(%.1f)", min);
        CHECK_PROPERTY(node, name, expected);
    }
}

/* The one text that does not take any other. */
static int is_shortcut(const char *name)
{
    return strcmp(name, "shortcut") == 0;
}

static void shortcut_arrives(nva_node node, const char *name,
                             nva_status (*set)(nva_node, const char *, size_t))
{
    CHECK(set(node, "shift+ctrl+s", NVA_STRLEN) == NVA_OK);
    CHECK_PROPERTY(node, name, "String(\"Ctrl+Shift+S\")");
    CHECK(set(node, NULL, 0) == NVA_OK);
    CHECK_PROPERTY(node, name, "String(\"\")");
    CHECK(set(node, "F12", 2) == NVA_OK);
    CHECK_PROPERTY(node, name, "String(\"F1\")");
}

static void string_arrives(nva_node node, const char *name,
                           nva_status (*set)(nva_node, const char *, size_t))
{
    if (is_shortcut(name)) {
        shortcut_arrives(node, name, set);
        return;
    }
    /* A Message always has the button that confirms. */
    const char *empty = strcmp(name, "confirm") == 0 ? "String(\"OK\")" : "String(\"\")";
    CHECK(set(node, "Gr\303\274\303\237e \360\237\221\213", NVA_STRLEN) == NVA_OK);
    CHECK_PROPERTY(node, name, "String(\"Gr\303\274\303\237e \360\237\221\213\")");
    CHECK(set(node, NULL, 0) == NVA_OK);
    CHECK_PROPERTY(node, name, empty);
    CHECK(set(node, "Cut off", 3) == NVA_OK);
    CHECK_PROPERTY(node, name, "String(\"Cut\")");
    CHECK(set(node, "", NVA_STRLEN) == NVA_OK);
    CHECK_PROPERTY(node, name, empty);
    /* A length may count a NUL, which is a character like others. */
    CHECK(set(node, "a\0b", 3) == NVA_OK);
    CHECK_PROPERTY(node, name, "String(\"a\\0b\")");
}

static void bytes_arrive(nva_node node, const char *name,
                         nva_status (*set)(nva_node, const void *, size_t))
{
    enum { MANY = 100000 };
    /* Gone after the call. */
    unsigned char *file = calloc(MANY, 1);
    CHECK(file != NULL && set(node, file, MANY) == NVA_OK);
    free(file);
    CHECK_PROPERTY(node, name, "Bytes(<100000 bytes>)");
    CHECK(set(node, NULL, 0) == NVA_OK);
    CHECK_PROPERTY(node, name, "Bytes(<0 bytes>)");
    CHECK(set(node, "a\0b", 3) == NVA_OK && set(node, "", 0) == NVA_OK);
    CHECK_PROPERTY(node, name, "Bytes(<0 bytes>)");
    CHECK(set(node, "a\0b", 3) == NVA_OK);
    CHECK_PROPERTY(node, name, "Bytes(<3 bytes>)");
}

/* How Rust shows a handle is its own business. */
static void node_arrives(nva_node node, const char *name, nva_status (*set)(nva_node, nva_node),
                         nva_node other)
{
    CHECK(set(node, other) == NVA_OK);
    CHECK(strncmp(nva_test_property(node, name), "Node(Some(", 10) == 0);
}

static void strings_arrive(nva_node node, const char *name,
                           nva_status (*set)(nva_node, const char *const *, const size_t *, size_t))
{
    /* A length may count a NUL, and leave out what comes after it. No file name has a NUL,
       so none is taken for the end of one. */
    int is_extension = strcmp(name, "extensions") == 0;
    const char *const texts[] = {"Gr\303\274\303\237e \360\237\221\213",
                                 is_extension ? "a b" : "a\0b", "Cut off"};
    const size_t lengths[] = {NVA_STRLEN, 3, 3};
    CHECK(set(node, texts, lengths, 3) == NVA_OK);
    CHECK_PROPERTY(node, name,
                   is_extension
                       ? "Strings(Strings([\"Gr\303\274\303\237e \360\237\221\213\", \"a b\", \"Cut\"]))"
                       : "Strings(Strings([\"Gr\303\274\303\237e \360\237\221\213\", \"a\\0b\", \"Cut\"]))");
    CHECK(set(node, NULL, NULL, 0) == NVA_OK);
    CHECK_PROPERTY(node, name, "Strings(Strings([]))");
    CHECK(set(node, texts, lengths, 1) == NVA_OK && set(node, texts, lengths, 0) == NVA_OK);
    CHECK_PROPERTY(node, name, "Strings(Strings([]))");
    /* Long, and gone after the call. The last is what the user chooses. */
    enum { MANY = 5000 };
    char (*made)[16] = calloc(MANY, sizeof *made);
    const char **list = calloc(MANY, sizeof *list);
    CHECK(made != NULL && list != NULL);
    for (int i = 0; i < MANY; i++) {
        snprintf(made[i], sizeof made[i], "Option %d", i);
        list[i] = made[i];
    }
    CHECK(set(node, list, NULL, MANY) == NVA_OK);
    memset(made, 'x', MANY * sizeof *made);
    CHECK(strstr(nva_test_property(node, name), "\"Option 4999\"]") != NULL);
    free(list);
    free(made);
    const char *const few[] = {"first", "W\303\266rter"};
    CHECK(set(node, few, NULL, 2) == NVA_OK);
    CHECK_PROPERTY(node, name, "Strings(Strings([\"first\", \"W\303\266rter\"]))");
}

static void length_arrives(nva_node node, const char *name, nva_status (*set)(nva_node, double))
{
    CHECK(set(node, 48.5) == NVA_OK);
    CHECK_PROPERTY(node, name, "Length(Length(Some(48.5)))");
    CHECK(set(node, NVA_AUTO) == NVA_OK);
    CHECK_PROPERTY(node, name, "Length(Length(None))");
    CHECK(set(node, 0) == NVA_OK);
    CHECK_PROPERTY(node, name, "Length(Length(Some(0.0)))");
    CHECK(set(node, NVA_AUTO) == NVA_OK);
}

static void insets_arrive(nva_node node, const char *name,
                          nva_status (*set)(nva_node, double, double, double, double))
{
    CHECK(set(node, 1, 2.5, 3, 4) == NVA_OK);
    CHECK_PROPERTY(node, name,
                   "Insets(Insets { top: 1.0, right: 2.5, bottom: 3.0, left: 4.0 })");
}

static void enum_arrives(nva_node node, const char *name, const char *of,
                         nva_status (*set)(nva_node, int32_t))
{
    int values = 0;
    for (size_t i = 0; i < COUNT(codes); i++)
        if (strcmp(codes[i].of, of) == 0) {
            char expected[128];
            CHECK(set(node, codes[i].code) == NVA_OK);
            snprintf(expected, sizeof expected, "Enum(%s(%s))", of, codes[i].name);
            CHECK_PROPERTY(node, name, expected);
            values++;
        }
    CHECK(values > 1);
}

static void every_property_arrives(const struct scene *scene)
{
#define ARRIVES(kind, property) \
    scene->nodes[KIND_##kind], #property, USE(nva_##kind##_set_##property)
#define BOOL(kind, property) bool_arrives(ARRIVES(kind, property));
#define F64(kind, property, min) f64_arrives(ARRIVES(kind, property), min);
#define STRING(kind, property) string_arrives(ARRIVES(kind, property));
#define LENGTH(kind, property) length_arrives(ARRIVES(kind, property));
#define INSETS(kind, property, min) insets_arrive(ARRIVES(kind, property));
#define STRINGS(kind, property) strings_arrive(ARRIVES(kind, property));
#define BYTES(kind, property) bytes_arrive(ARRIVES(kind, property));
#define NODE(kind, property, other) \
    node_arrives(ARRIVES(kind, property), scene->nodes[KIND_##other]);
#define ENUM(kind, property, Of) \
    enum_arrives(scene->nodes[KIND_##kind], #property, #Of, USE(nva_##kind##_set_##property));
    EVERY_PROPERTY(BOOL, F64, STRING, LENGTH, INSETS, STRINGS, BYTES, NODE, ENUM)
#undef ARRIVES
#undef BOOL
#undef F64
#undef STRING
#undef LENGTH
#undef INSETS
#undef STRINGS
#undef BYTES
#undef NODE
#undef ENUM
}

/* ---- Events ---- */

/* What has arrived at a handler. */
struct arrival {
    int calls, releases;
    nva_node node;
    char text[64];
};

static void plain_event(void *user_data, nva_node node)
{
    struct arrival *arrival = user_data;
    arrival->calls++;
    arrival->node = node;
}

static void string_event(void *user_data, nva_node node, const char *value, size_t value_len)
{
    struct arrival *arrival = user_data;
    plain_event(user_data, node);
    CHECK(value[value_len] == '\0' && strlen(value) == value_len);
    snprintf(arrival->text, sizeof arrival->text, "String(\"%s\")", value);
}

static void bool_event(void *user_data, nva_node node, nva_bool value)
{
    struct arrival *arrival = user_data;
    plain_event(user_data, node);
    CHECK(value == 0 || value == 1);
    snprintf(arrival->text, sizeof arrival->text, "Bool(%s)", value ? "true" : "false");
}

static void f64_event(void *user_data, nva_node node, double value)
{
    struct arrival *arrival = user_data;
    plain_event(user_data, node);
    snprintf(arrival->text, sizeof arrival->text, "F64(%.1f)", value);
}

static void strings_event(void *user_data, nva_node node, const char *const *texts,
                          const size_t *lengths, size_t count)
{
    struct arrival *arrival = user_data;
    plain_event(user_data, node);
    CHECK(count == 1);
    CHECK(texts[0][lengths[0]] == '\0' && strlen(texts[0]) == lengths[0]);
    snprintf(arrival->text, sizeof arrival->text, "Strings(Strings([\"%s\"]))", texts[0]);
}

static void arrival_release(void *user_data)
{
    ((struct arrival *)user_data)->releases++;
}

/* Each event of the spec, and what makes the user cause it. */
#define PLAIN(kind, event, property)                                                 \
    static nva_status handle_##kind##_##event(nva_node node, struct arrival *arrival) \
    {                                                                                \
        return USE(nva_##kind##_on_##event)(node, plain_event, arrival, arrival_release); \
    }
#define STRING(kind, event, property)                                                \
    static nva_status handle_##kind##_##event(nva_node node, struct arrival *arrival) \
    {                                                                                \
        return USE(nva_##kind##_on_##event)(node, string_event, arrival, arrival_release); \
    }
#define BOOL(kind, event, property)                                                  \
    static nva_status handle_##kind##_##event(nva_node node, struct arrival *arrival) \
    {                                                                                \
        return USE(nva_##kind##_on_##event)(node, bool_event, arrival, arrival_release); \
    }
#define NUMBER(kind, event, property)                                                \
    static nva_status handle_##kind##_##event(nva_node node, struct arrival *arrival) \
    {                                                                                \
        return USE(nva_##kind##_on_##event)(node, f64_event, arrival, arrival_release); \
    }
#define STRINGS(kind, event, property)                                               \
    static nva_status handle_##kind##_##event(nva_node node, struct arrival *arrival) \
    {                                                                                \
        return USE(nva_##kind##_on_##event)(node, strings_event, arrival, arrival_release); \
    }
EVERY_EVENT(PLAIN, STRING, BOOL, NUMBER, STRINGS)
#undef PLAIN
#undef STRING
#undef BOOL
#undef NUMBER
#undef STRINGS

static const struct event {
    int kind;
    const char *name, *type, *property;
    nva_status (*handle)(nva_node node, struct arrival *arrival);
} events[] = {
#define PLAIN(kind, event, property) {KIND_##kind, #event, "", property, handle_##kind##_##event},
#define STRING(kind, event, property) \
    {KIND_##kind, #event, "string", property, handle_##kind##_##event},
#define BOOL(kind, event, property) \
    {KIND_##kind, #event, "bool", property, handle_##kind##_##event},
#define NUMBER(kind, event, property) \
    {KIND_##kind, #event, "number", property, handle_##kind##_##event},
#define STRINGS(kind, event, property) \
    {KIND_##kind, #event, "strings", property, handle_##kind##_##event},
    EVERY_EVENT(PLAIN, STRING, BOOL, NUMBER, STRINGS)
#undef PLAIN
#undef STRING
#undef BOOL
#undef NUMBER
#undef STRINGS
};

/* The only thing here that a new event needs. NULL for `closed`, which comes
   when the test closes the window. */
static const char *action_for(const struct event *event)
{
    if (strcmp(event->name, "click") == 0)
        return "click";
    if (strcmp(event->name, "submit") == 0)
        return "submit";
    if (strcmp(event->name, "close_requested") == 0)
        return "close";
    if (strcmp(event->name, "change") == 0 && strcmp(event->type, "number") == 0)
        return "number 2000"; /* The end of the range that has_a_range gives. */
    if (strcmp(event->name, "change") == 0)
        return strcmp(event->type, "bool") == 0 ? "toggle" : "type W\303\266rter";
    if (strcmp(event->name, "set_value") == 0)
        return "type W\303\266rter";
    if (strcmp(event->name, "click_part") == 0)
        return "part left"; /* That has_a_part tells. */
    /* Of an OpenDialog and a SaveDialog. */
    if (strcmp(event->name, "confirm") == 0 && event->type[0] != '\0')
        return "type /W\303\266rter";
    if (strcmp(event->name, "cancel") == 0 && event->kind != KIND_message)
        return "close";
    if (strcmp(event->name, "confirm") == 0)
        return "answer confirm";
    if (strcmp(event->name, "reject") == 0)
        return "answer reject";
    if (strcmp(event->name, "cancel") == 0)
        return "answer cancel";
    if (strcmp(event->name, "closed") == 0)
        return NULL;
    fprintf(stderr, "say in action_for what causes the event %s\n", event->name);
    exit(1);
}

/* ---- The run, one step in each turn ---- */

struct run {
    struct scene scene;
    struct arrival arrivals[COUNT(events)];
    size_t step, next_event, next_answer;
    nva_node message;
    int kind, errors, steps_released, rows;
};

static void failed(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)status;
    (void)is_returned;
    fprintf(stderr, "%s: %s\n", nva_last_error_function(), nva_last_error_message());
    ((struct run *)user_data)->errors++;
}

/* Whether the backend does not have the kind of this event yet, or cannot show it here. */
static int is_left_out(struct run *run, size_t event)
{
#if defined(__SANITIZE_ADDRESS__) && defined(GTK)
    /* GTK loses what it was about to read of the folder when its dialog for files goes, some
       objects of GIO, and nothing in the report names them for leaks.supp alone. The same
       calls run without AddressSanitizer, and with it for the events of other kinds. */
    if (events[event].kind == KIND_open_dialog || events[event].kind == KIND_save_dialog)
        return 1;
#endif
    return nva_test_is_unfinished(run->scene.nodes[events[event].kind]);
}

static int open_the_dialog(struct run *run)
{
    nva_node dialog = run->scene.nodes[KIND_dialog];
    if (nva_test_is_unfinished(dialog)) {
        CHECK(USE(nva_node_open)(dialog, 0) == NVA_ERROR_HANDLE);
        return 1;
    }
    CHECK(USE(nva_dialog_set_visible)(dialog, 1) == NVA_OK);
    CHECK(USE(nva_node_open)(dialog, run->scene.nodes[KIND_window]) == NVA_OK);
    return 1;
}

/* Before the others, as nothing in the window can be operated until it is hidden. */
static int ask_to_close_the_dialog(struct run *run)
{
    nva_node dialog = run->scene.nodes[KIND_dialog];
    size_t index = 0;
    if (nva_test_is_unfinished(dialog))
        return 1;
    while (events[index].kind != KIND_dialog || action_for(&events[index]) == NULL)
        index++;
    if (run->step % 2 == 0) {
        CHECK(nva_test_perform(dialog, action_for(&events[index])) == NVA_OK);
        return 0;
    }
    CHECK(run->arrivals[index].calls == 1);
    CHECK(run->arrivals[index].node == dialog);
    CHECK(nva_dialog_set_visible(dialog, 0) == NVA_OK);
    return 1;
}

/* A new node of a kind that ends with its first answer, or 0. */
static nva_node new_question(nva_app app, int kind)
{
    nva_node message = 0;
    switch (kind) {
    case KIND_message:
        message = nva_message_new(app);
        CHECK(nva_message_set_reject(message, "Reject", NVA_STRLEN) == NVA_OK);
        CHECK(nva_message_set_cancel(message, "Cancel", NVA_STRLEN) == NVA_OK);
        return message;
    case KIND_open_dialog:
        return nva_open_dialog_new(app);
    case KIND_save_dialog:
        return nva_save_dialog_new(app);
    default:
        return 0;
    }
}

static int is_question(int kind)
{
    return kind == KIND_message || kind == KIND_open_dialog || kind == KIND_save_dialog;
}

/* Each on a node of its own, as the first answer destroys it. */
static int answer_every_question(struct run *run)
{
    while (run->next_answer < COUNT(events)
           && (!is_question(events[run->next_answer].kind) || is_left_out(run, run->next_answer)))
        run->next_answer++;
    if (run->next_answer == COUNT(events))
        return 1;
    const struct event *event = &events[run->next_answer];
    struct arrival *arrival = &run->arrivals[run->next_answer];
    switch (run->step % 3) {
    case 0:
        run->message = new_question(run->scene.app, event->kind);
        CHECK(event->handle(run->message, arrival) == NVA_OK);
        CHECK(nva_node_open(run->message, run->scene.nodes[KIND_window]) == NVA_OK);
        break;
    case 1:
        CHECK(nva_test_perform(run->message, action_for(event)) == NVA_OK);
        break;
    default:
        CHECK(arrival->calls == 1 && arrival->node == run->message && arrival->releases == 1);
        if (strcmp(event->type, "string") == 0)
            CHECK_TEXT(arrival->text, "String(\"/W\303\266rter\")");
        if (strcmp(event->type, "strings") == 0)
            CHECK_TEXT(arrival->text, "Strings(Strings([\"/W\303\266rter\"]))");
        run->next_answer++;
    }
    return 0;
}

/* Returns whether the step is done; otherwise it is repeated. */
static int cause_and_check_an_event(struct run *run)
{
    if (run->step % 2 == 0) {
        while (run->next_event < COUNT(events)
               && (events[run->next_event].kind == KIND_dialog
                   || is_question(events[run->next_event].kind)
                   || action_for(&events[run->next_event]) == NULL || is_left_out(run, run->next_event)))
            run->next_event++;
        if (run->next_event == COUNT(events))
            return 1;
        const struct event *event = &events[run->next_event];
        CHECK(run->arrivals[run->next_event].calls == 0);
        CHECK(nva_test_perform(run->scene.nodes[event->kind], action_for(event)) == NVA_OK);
    } else {
        const struct event *event = &events[run->next_event];
        const struct arrival *arrival = &run->arrivals[run->next_event++];
        if (arrival->calls != 1)
            fprintf(stderr, "%s of a %s came %d times\n", event->name, kinds[event->kind].name,
                    arrival->calls);
        CHECK(arrival->calls == 1);
        CHECK(arrival->node == run->scene.nodes[event->kind]);
        if (event->property[0] != '\0')
            CHECK_TEXT(nva_test_property(arrival->node, event->property), arrival->text);
    }
    return 0;
}

/* The same for the focus, which a turn gives last. */
static int focus_every_kind(struct run *run)
{
    if (run->kind < KINDS && run->step % 2 == 1) {
        /* An empty NativeHost has nothing to pass it on to, which is no error. */
        int takes_it = run->kind != KIND_native_host;
        CHECK(nva_test_is_focused(run->scene.nodes[run->kind]) == takes_it);
        run->kind++;
    }
    while (run->kind < KINDS
           && (!kinds[run->kind].is_focusable || nva_test_is_unfinished(run->scene.nodes[run->kind])))
        run->kind++;
    if (run->kind == KINDS)
        return 1;
    CHECK(USE(nva_node_focus)(run->scene.nodes[run->kind]) == NVA_OK);
    return 0;
}

static void step_released(void *user_data)
{
    ((struct run *)user_data)->steps_released++;
}

static int shows_every_property(struct run *run)
{
    every_property_arrives(&run->scene);
    return 1;
}

/* A NUL and other things from before would be in the way of the user. */
static int has_normal_texts(struct run *run)
{
#define IGNORE(...)
#define STRING(kind, property) \
    CHECK(nva_##kind##_set_##property(run->scene.nodes[KIND_##kind],                   \
                                      is_shortcut(#property) ? "F5" : #property, NVA_STRLEN) \
          == NVA_OK);
    EVERY_PROPERTY(IGNORE, IGNORE, STRING, IGNORE, IGNORE, IGNORE, IGNORE, IGNORE, IGNORE)
#undef IGNORE
#undef STRING
    /* With most roles, an item does something else than to tell of a click. */
    nva_node item = run->scene.nodes[KIND_menu_item];
    CHECK(USE(nva_menu_item_set_role)(item, NVA_MENU_ROLE_NONE) == NVA_OK);
    return 1;
}

/* A user can move a slider only where its limits are apart. */
static int has_a_range(struct run *run)
{
    CHECK(USE(nva_slider_set_maximum)(run->scene.nodes[KIND_slider], 2000) == NVA_OK);
    return 1;
}

/* The one record that action_for selects: its key is its text. */
static void one_cell(void *user_data, size_t first, size_t count, size_t columns, nva_value out)
{
    const char *const texts[] = {"W\303\266rter"};
    (void)user_data;
    CHECK(first == 0 && count == 1 && columns == 1);
    CHECK(nva_value_set_strings(out, texts, NULL, 1) == NVA_OK);
}

static void one_key(void *user_data, size_t first, size_t count, nva_value out)
{
    one_cell(user_data, first, count, 1, out);
}

static int has_a_record(struct run *run)
{
    nva_node table = run->scene.nodes[KIND_table];
    CHECK(nva_table_set_selection(table, NULL, NULL, 0) == NVA_OK);
    CHECK(USE(nva_table_set_records)(table, 1, one_cell, one_key, NULL, NULL, NULL) == NVA_OK);
    CHECK(USE(nva_node_update_record)(table, 0) == NVA_OK);
    CHECK(USE(nva_node_reset_records)(table, 1) == NVA_OK);
    CHECK(USE(nva_node_scroll_to)(table, "gone", NVA_STRLEN) == NVA_OK);
    return 1;
}

/* A row for it, which is a Label. */
static void one_row(void *user_data, size_t index, nva_signal record, nva_node parent)
{
    struct run *run = user_data;
    CHECK(index == 0 && record != 0 && parent == run->scene.nodes[KIND_list]);
    nva_node label = nva_label_new(run->scene.app);
    CHECK(nva_node_append(parent, label) == NVA_OK);
    run->rows++;
}

static int has_a_row(struct run *run)
{
    nva_node list = run->scene.nodes[KIND_list];
    if (run->step == 0) {
        CHECK(USE(nva_list_set_records)(list, 1, one_row, one_key, NULL, run, NULL) == NVA_OK);
        CHECK(nva_node_update_record(list, 0) == NVA_OK);
        CHECK(nva_node_reset_records(list, 1) == NVA_OK);
        CHECK(nva_node_scroll_to(list, "gone", NVA_STRLEN) == NVA_OK);
        return 0;
    }
    CHECK(run->rows == 1 && nva_test_child(list, 0) != 0);
    return 1;
}

static void one_part(void *user_data, nva_value out)
{
    (void)user_data;
    CHECK(USE(nva_value_add_part)(out, "left", NVA_STRLEN, "W\303\266rter", NVA_STRLEN, 1, 2, 30, 40)
          == NVA_OK);
}

static int has_a_part(struct run *run)
{
    nva_node host = run->scene.nodes[KIND_native_host];
    CHECK(USE(nva_native_host_set_parts)(host, one_part, NULL, NULL) == NVA_OK);
    CHECK_TEXT(nva_test_parts(host), "left=W\303\266rter 1,2,30,40");
    return 1;
}

static int close_the_window(struct run *run)
{
    CHECK(run->errors == 0);
    CHECK(USE(nva_node_close)(run->scene.nodes[KIND_window]) == NVA_OK);
    return 1;
}

static int (*const parts[])(struct run *) = {
    shows_every_property, has_normal_texts, has_a_range, has_a_record, has_a_row, has_a_part,
    open_the_dialog, ask_to_close_the_dialog, answer_every_question, cause_and_check_an_event,
    focus_every_kind,
    close_the_window,
};

static size_t part;

static void next_step(void *user_data)
{
    struct run *run = user_data;
    if (parts[part](run)) {
        part++;
        run->step = 0;
    } else {
        run->step++;
    }
    if (part < COUNT(parts))
        CHECK(nva_app_post(run->scene.app, next_step, run, step_released) == NVA_OK);
}

static void every_kind_property_and_event_works(void)
{
    static struct run run;
    run.scene = scene_new();
#define KIND(kind, Name, children, focusable) (void)USE(nva_##kind##_new);
    EVERY_KIND(KIND)
#undef KIND
    CHECK(USE(nva_app_on_error)(run.scene.app, failed, &run, NULL) == NVA_OK);
    every_property_arrives(&run.scene);
    for (size_t i = 0; i < COUNT(events); i++)
        if (!is_question(events[i].kind) || is_left_out(&run, i))
            CHECK(events[i].handle(run.scene.nodes[events[i].kind], &run.arrivals[i]) == NVA_OK);

    /* Asked now, as the nodes are gone at the end. */
    int left_out[COUNT(events)];
    for (size_t i = 0; i < COUNT(events); i++)
        left_out[i] = is_left_out(&run, i);

    CHECK(USE(nva_app_post)(run.scene.app, next_step, &run, step_released) == NVA_OK);
    CHECK(USE(nva_app_run)(run.scene.app) == NVA_OK);
    CHECK(part == COUNT(parts) && run.errors == 0);
    CHECK(run.steps_released > (int)COUNT(parts));
    for (size_t i = 0; i < COUNT(events); i++) {
        CHECK(run.arrivals[i].calls == !left_out[i]);
        CHECK(run.arrivals[i].releases == 1);
    }
}

/* ---- Bound properties ---- */

/* What a property follows, and how often its callback was called and released. */
struct bound {
    enum { BOOL, F64, STRING, LENGTH, INSETS, STRINGS, BYTES, ENUM } type;
    int kind;
    const char *property, *of;
    nva_status (*bind)(nva_node, const nva_signal *, size_t, nva_value_fn, void *, nva_release_fn);
    int calls, releases;
};

static struct bound bounds[] = {
#define ENTRY(type, kind, property, of) \
    {type, KIND_##kind, #property, #of, nva_##kind##_bind_##property, 0, 0},
#define ENTRY_BOOL(kind, property) ENTRY(BOOL, kind, property, )
#define ENTRY_F64(kind, property, min) ENTRY(F64, kind, property, )
#define ENTRY_STRING(kind, property) ENTRY(STRING, kind, property, )
#define ENTRY_LENGTH(kind, property) ENTRY(LENGTH, kind, property, )
#define ENTRY_INSETS(kind, property, min) ENTRY(INSETS, kind, property, )
#define ENTRY_STRINGS(kind, property) ENTRY(STRINGS, kind, property, )
#define ENTRY_BYTES(kind, property) ENTRY(BYTES, kind, property, )
/* No signal has a node for its value. */
#define ENTRY_NODE(kind, property, other)
#define ENTRY_ENUM(kind, property, Of) ENTRY(ENUM, kind, property, Of)
    EVERY_PROPERTY(ENTRY_BOOL, ENTRY_F64, ENTRY_STRING, ENTRY_LENGTH, ENTRY_INSETS,
                   ENTRY_STRINGS, ENTRY_BYTES, ENTRY_NODE, ENTRY_ENUM)
};

static struct {
    struct scene scene;
    nva_signal source, twice;
    /* The value of the source, and of the signal derived from it. */
    int version, doubled;
    int effects, effect_releases, twice_releases, closed;
    nva_effect effect;
} follows;

static const struct code *code_of(const char *of, int index)
{
    for (size_t i = 0; i < COUNT(codes); i++)
        if (strcmp(codes[i].of, of) == 0 && index-- == 0)
            return &codes[i];
    CHECK(!"an enum has two values");
    return NULL;
}

static void compute_value(void *user_data, nva_value out)
{
    struct bound *bound = user_data;
    int doubled = follows.doubled;
    char text[32];
    bound->calls++;
    switch (bound->type) {
    case BOOL:
        CHECK(USE(nva_value_set_bool)(out, doubled) == NVA_OK);
        break;
    case F64:
        /* Also the properties whose smallest number is 1 take it. */
        CHECK(USE(nva_value_set_f64)(out, doubled + 1.5) == NVA_OK);
        break;
    case STRING:
        snprintf(text, sizeof text, is_shortcut(bound->property) ? "F%d and " : "%d and more",
                 doubled + is_shortcut(bound->property));
        CHECK(USE(nva_value_set_string)(out, text, strlen(text) - 5) == NVA_OK);
        /* It is copied. */
        memset(text, 'x', sizeof text);
        break;
    case LENGTH:
        CHECK(USE(nva_value_set_length)(out, doubled == 0 ? 40 : NVA_AUTO) == NVA_OK);
        break;
    case INSETS:
        CHECK(USE(nva_value_set_insets)(out, doubled, 2.5, 3, 4) == NVA_OK);
        break;
    case STRINGS: {
        snprintf(text, sizeof text, "%d and more", doubled);
        const char *const texts[] = {"first", text};
        const size_t lengths[] = {NVA_STRLEN, strlen(text) - 5};
        CHECK(USE(nva_value_set_strings)(out, texts, lengths, 2) == NVA_OK);
        memset(text, 'x', sizeof text);
        break;
    }
    case BYTES:
        memset(text, 'x', sizeof text);
        CHECK(USE(nva_value_set_bytes)(out, text, (size_t)doubled + 1) == NVA_OK);
        break;
    case ENUM:
        CHECK(USE(nva_value_set_enum)(out, code_of(bound->of, doubled / 2)->code) == NVA_OK);
        break;
    }
}

static void check_bound(const struct bound *bound, int doubled)
{
    char expected[128] = "";
    switch (bound->type) {
    case BOOL:
        snprintf(expected, sizeof expected, "Bool(%s)", doubled ? "true" : "false");
        break;
    case F64:
        snprintf(expected, sizeof expected, "F64(%.1f)", doubled + 1.5);
        break;
    case STRING:
        if (is_shortcut(bound->property))
            snprintf(expected, sizeof expected, "String(\"F%d\")", doubled + 1);
        else
            snprintf(expected, sizeof expected, "String(\"%d and\")", doubled);
        break;
    case LENGTH:
        snprintf(expected, sizeof expected, "Length(Length(%s))", doubled ? "None" : "Some(40.0)");
        break;
    case INSETS:
        snprintf(expected, sizeof expected,
                 "Insets(Insets { top: %d.0, right: 2.5, bottom: 3.0, left: 4.0 })", doubled);
        break;
    case STRINGS:
        snprintf(expected, sizeof expected, "Strings(Strings([\"first\", \"%d and\"]))", doubled);
        break;
    case BYTES:
        snprintf(expected, sizeof expected, "Bytes(<%d bytes>)", doubled + 1);
        break;
    case ENUM:
        snprintf(expected, sizeof expected, "Enum(%s(%s))", bound->of,
                 code_of(bound->of, doubled / 2)->name);
        break;
    }
    CHECK_TEXT(nva_test_property(follows.scene.nodes[bound->kind], bound->property), expected);
}

static void bound_release(void *user_data)
{
    ((struct bound *)user_data)->releases++;
}

static nva_bool compute_twice(void *user_data)
{
    CHECK(user_data == &follows);
    int before = follows.doubled;
    follows.doubled = 2 * follows.version;
    return follows.doubled != before;
}

static void count_effect(void *user_data)
{
    CHECK(user_data == &follows);
    follows.effects++;
}

static void effect_released(void *user_data)
{
    CHECK(user_data == &follows);
    follows.effect_releases++;
}

static void twice_released(void *user_data)
{
    CHECK(user_data == &follows);
    follows.twice_releases++;
}

static void window_closed(void *user_data, nva_node window)
{
    (void)user_data;
    CHECK(window == follows.scene.nodes[KIND_window]);
    follows.closed++;
}

static void check_and_quit(void *user_data)
{
    (void)user_data;
    for (size_t i = 0; i < COUNT(bounds); i++) {
        check_bound(&bounds[i], 2);
        CHECK(bounds[i].calls == 2 && bounds[i].releases == 0);
    }
    /* At first and after the change. */
    CHECK(follows.effects == 2 && follows.effect_releases == 0);
    CHECK(USE(nva_effect_release)(follows.effect) == NVA_OK);
    CHECK(follows.effect_releases == 1);
    CHECK(USE(nva_app_quit)(follows.scene.app) == NVA_OK);
}

static void change_the_source(void *user_data)
{
    (void)user_data;
    CHECK(USE(nva_source_changed)(follows.source) == NVA_OK);
    follows.version = 1;
    /* It is read before the turn settles. */
    CHECK(follows.doubled == 0);
    CHECK(USE(nva_signal_refresh)(follows.twice) == NVA_OK);
    CHECK(follows.doubled == 2);
    /* The properties keep it. */
    CHECK(USE(nva_signal_release)(follows.twice) == NVA_OK);
    CHECK(nva_signal_release(follows.source) == NVA_OK);
    CHECK(follows.twice_releases == 0);
    CHECK(nva_app_post(follows.scene.app, check_and_quit, NULL, NULL) == NVA_OK);
}

static void after_the_first_turn(void *user_data)
{
    CHECK(nva_app_post(follows.scene.app, change_the_source, user_data, NULL) == NVA_OK);
}

static void every_property_follows_signals(void)
{
    struct scene scene = follows.scene = scene_new();
    follows.source = USE(nva_source_new)(scene.app);
    follows.twice = USE(nva_derived_new)(scene.app, &follows.source, 1, compute_twice, &follows,
                                         twice_released);
    CHECK(follows.source != 0 && follows.twice != 0);
    follows.effect = USE(nva_effect_new)(scene.nodes[KIND_window], &follows.twice, 1, count_effect,
                                         &follows, effect_released);
    CHECK(follows.effect != 0);
    for (size_t i = 0; i < COUNT(bounds); i++) {
        struct bound *bound = &bounds[i];
        CHECK(bound->bind(scene.nodes[bound->kind], &follows.twice, 1, compute_value, bound,
                          bound_release) == NVA_OK);
        check_bound(bound, 0);
    }
/* For the list of functions that were called. */
#define ANY(kind, ...) FIRST(kind, __VA_ARGS__, )
#define FIRST(kind, property, ...) count_call("nva_" #kind "_bind_" #property);
#define NONE(...)
    EVERY_PROPERTY(ANY, ANY, ANY, ANY, ANY, ANY, ANY, NONE, ANY)
#undef NONE
#undef ANY
#undef FIRST
    CHECK(nva_window_on_closed(scene.nodes[KIND_window], window_closed, NULL, NULL) == NVA_OK);
    CHECK(nva_app_post(scene.app, after_the_first_turn, NULL, NULL) == NVA_OK);
    CHECK(test_run(scene.app) == NVA_OK);
    CHECK(follows.twice_releases == 1 && follows.closed == 1);
    for (size_t i = 0; i < COUNT(bounds); i++)
        CHECK(bounds[i].calls == 2 && bounds[i].releases == 1);
}

/* ---- What is not of one kind ---- */

static void the_tree_takes_the_shape_that_is_asked_for(void)
{
    nva_app app = USE(nva_app_new)(NVA_ABI_VERSION, "org.example.Test and more", 16);
    CHECK(app != 0);
    nva_node window = nva_window_new(app), column = nva_column_new(app);
    nva_node label = nva_label_new(app), button = nva_button_new(app), row = nva_row_new(app);
    CHECK(USE(nva_node_append)(window, column) == NVA_OK);
    CHECK(nva_node_append(column, label) == NVA_OK);
    CHECK(nva_node_append(column, button) == NVA_OK);
    CHECK(USE(nva_node_insert)(column, row, 1) == NVA_OK);
    CHECK_TEXT(nva_test_describe(window), "Window(Column(Label, Row, Button))");
    /* A child is moved, within its parent or from another one. */
    CHECK(nva_node_insert(column, label, 2) == NVA_OK);
    CHECK_TEXT(nva_test_describe(window), "Window(Column(Row, Button, Label))");
    CHECK(nva_node_append(row, button) == NVA_OK);
    CHECK_TEXT(nva_test_describe(window), "Window(Column(Row(Button), Label))");
    CHECK(USE(nva_node_detach)(row) == NVA_OK);
    CHECK_TEXT(nva_test_describe(window), "Window(Column(Label))");
    CHECK_TEXT(nva_test_describe(row), "Row(Button)");
    CHECK(nva_node_append(column, row) == NVA_OK);
    CHECK(USE(nva_node_destroy)(label) == NVA_OK);
    CHECK_TEXT(nva_test_describe(window), "Window(Column(Row(Button)))");
    CHECK(USE(nva_node_clear)(column) == NVA_OK);
    CHECK_TEXT(nva_test_describe(window), "Window(Column)");
    CHECK(nva_node_detach(button) == NVA_ERROR_HANDLE);

    for (size_t i = 0; i < COUNT(codes); i++)
        if (strcmp(codes[i].of, "Capability") == 0) {
            int32_t expected = strstr(nva_test_capabilities(app), codes[i].name) != NULL;
            CHECK(USE(nva_app_has)(app, codes[i].code) == expected);
        }
    CHECK(USE(nva_app_destroy)(app) == NVA_OK);
}

static struct {
    nva_app app;
    nva_node view, first, last;
    int is_back;
    time_t begun;
} scrolled;

/* Runs in every turn until the last node is in view and the first is not, and then
   the other way round. The platform may show it later than the turn does it. */
static void look_what_is_in_view(void *user_data)
{
    nva_node in = scrolled.is_back ? scrolled.first : scrolled.last;
    nva_node out = scrolled.is_back ? scrolled.last : scrolled.first;
    CHECK(time(NULL) - scrolled.begun < 10);
    if (nva_test_is_unfinished(scrolled.view) ||
        (!nva_test_is_out_of_view(in) && nva_test_is_out_of_view(out))) {
        if (scrolled.is_back++) {
            CHECK(nva_app_quit(scrolled.app) == NVA_OK);
            return;
        }
        double height = 0;
        CHECK(nva_node_computed_size(scrolled.view, NULL, &height) == NVA_OK);
        CHECK(height == 100);
        CHECK(nva_node_scroll_into_view(scrolled.first) == NVA_OK);
    }
    CHECK(nva_app_post(scrolled.app, look_what_is_in_view, user_data, NULL) == NVA_OK);
}

static void a_node_is_scrolled_into_view(void)
{
    nva_app app = scrolled.app = test_app();
    nva_node window = nva_window_new(app), column = nva_column_new(app);
    scrolled.view = nva_scroll_view_new(app);
    CHECK(nva_scroll_view_set_height(scrolled.view, 100) == NVA_OK);
    CHECK(nva_node_append(window, scrolled.view) == NVA_OK);
    CHECK(nva_node_append(scrolled.view, column) == NVA_OK);
    for (int i = 0; i < 20; i++) {
        nva_node button = nva_button_new(app);
        CHECK(nva_button_set_height(button, 50) == NVA_OK);
        CHECK(nva_node_append(column, button) == NVA_OK);
        if (i == 0)
            scrolled.first = button;
        scrolled.last = button;
    }
    CHECK(USE(nva_node_scroll_into_view)(scrolled.last) == NVA_OK);
    double width = 1, height = 1;
    CHECK(USE(nva_node_computed_size)(scrolled.view, &width, &height) == NVA_OK);
    CHECK(width == 0 && height == 0);
    scrolled.begun = time(NULL);
    CHECK(nva_app_post(app, look_what_is_in_view, NULL, NULL) == NVA_OK);
    CHECK(test_run(app) == NVA_OK);
}

static struct {
    nva_app app;
    nva_node item;
    time_t begun;
    int clicks;
} at_label;

static void count_click(void *user_data, nva_node node)
{
    (void)user_data;
    CHECK(node == at_label.item);
    at_label.clicks++;
    CHECK(nva_app_quit(at_label.app) == NVA_OK);
}

static void choose_the_item(void *user_data)
{
    if (nva_test_perform(at_label.item, "click") == NVA_OK)
        return;
    /* The backend does not have it before the turn is over. */
    CHECK(time(NULL) - at_label.begun < 20);
    CHECK(nva_app_post(at_label.app, choose_the_item, user_data, NULL) == NVA_OK);
}

static void a_context_menu_belongs_to_its_node(void)
{
    nva_app app = at_label.app = test_app();
    nva_node window = nva_window_new(app), label = nva_label_new(app);
    CHECK(nva_node_append(window, label) == NVA_OK);
    for (int i = 0; i < 2; i++) {
        nva_node menu = nva_menu_new(app);
        at_label.item = nva_menu_item_new(app);
        CHECK(nva_menu_item_on_click(at_label.item, count_click, NULL, NULL) == NVA_OK);
        CHECK(nva_node_append(menu, at_label.item) == NVA_OK);
        CHECK(USE(nva_node_set_context_menu)(label, menu) == NVA_OK);
        CHECK_TEXT(nva_test_describe(label),
                   "Label context_menu=Menu(MenuItem +click)");
        if (i == 0)
            CHECK(USE(nva_node_remove_context_menu)(label) == NVA_OK);
    }
    /* While a milestone is built: see AGENTS.md. */
    if (nva_test_is_unfinished(label)) {
        CHECK(nva_app_destroy(app) == NVA_OK);
        return;
    }
    at_label.begun = time(NULL);
    CHECK(nva_app_post(app, choose_the_item, NULL, NULL) == NVA_OK);
    CHECK(test_run(app) == NVA_OK);
    CHECK(at_label.clicks == 1);
}

static struct {
    nva_app app;
    int calls, releases;
} pasted;

static void take_the_text(void *user_data, const char *text, size_t length)
{
    CHECK(user_data == &pasted && length == 5 && memcmp(text, "a\nb\303", 4) == 0);
    CHECK(text[length] == '\0');
    pasted.calls++;
    CHECK(nva_app_quit(pasted.app) == NVA_OK);
}

static void text_released(void *user_data)
{
    CHECK(user_data == &pasted && pasted.calls == 1);
    pasted.releases++;
}

static void a_text_is_copied_and_pasted(void)
{
    nva_app app = pasted.app = test_app();
    CHECK(nva_window_new(app) != 0);
    CHECK(USE(nva_app_copy_text)(app, "a\r\nb\303\274 and more", 6) == NVA_OK);
    CHECK(USE(nva_app_paste_text)(app, take_the_text, &pasted, text_released) == NVA_OK);
    CHECK(pasted.calls == 0);
    CHECK(test_run(app) == NVA_OK);
    CHECK(pasted.calls == 1 && pasted.releases == 1);
}

static void an_error_can_be_asked_for(void)
{
    CHECK(USE(nva_abi_version)() == NVA_ABI_VERSION);
    CHECK(nva_window_new(1) == 0);
    CHECK(USE(nva_last_error)() == NVA_ERROR_HANDLE);
    CHECK_TEXT(USE(nva_last_error_message)(), "the number is not a handle");
    CHECK_TEXT(USE(nva_last_error_function)(), "nva_window_new");
}

static void not_run(void *user_data)
{
    (void)user_data;
    CHECK(!"the application does not run");
}

static void fails(void *user_data)
{
    (void)user_data;
    CHECK(USE(nva_callback_fail)("no reason", NVA_STRLEN) == NVA_OK);
}

static void a_callback_can_fail(void)
{
    nva_app app = test_app();
    CHECK(nva_app_post(app, not_run, NULL, fails) == NVA_OK);
    CHECK(nva_app_destroy(app) == NVA_OK);
    CHECK(nva_last_error() == NVA_ERROR_CALLBACK);
    CHECK_TEXT(nva_last_error_message(), "no reason");
}

/* The rest is in step.c. */
static void an_application_runs_in_steps(void)
{
    nva_app app = test_app();
    int32_t answer;
    CHECK(nva_node_append(nva_window_new(app), nva_label_new(app)) == NVA_OK);
    CHECK(USE(nva_app_step)(app, 0) == 1);
    CHECK(nva_app_quit(app) == NVA_OK);
    while ((answer = nva_app_step(app, -1)) == 1)
        continue;
    CHECK(answer == 0);
}

/* The rest is in embedded.h, for the platforms that have windows. */
static void an_application_can_be_a_part_of_a_program(void)
{
    nva_app app = USE(nva_app_new_within)(NVA_ABI_VERSION, "org.example.Page", NVA_STRLEN);
#ifdef HEADLESS
    CHECK(app == 0 && nva_last_error() == NVA_ERROR_CAPABILITY);
    CHECK(USE(nva_app_start)(app) == NVA_ERROR_HANDLE);
    CHECK(USE(nva_app_quit_now)(app) == NVA_ERROR_HANDLE);
#else
    CHECK(nva_node_append(nva_window_new(app), nva_label_new(app)) == NVA_OK);
    CHECK(USE(nva_app_start)(app) == NVA_OK);
    CHECK(USE(nva_app_quit_now)(app) == NVA_OK);
    CHECK_REFUSED(nva_app_quit(app), NVA_ERROR_ENDED);
#endif
}

static void nothing_was_left_out(void)
{
    int missing = 0;
    for (size_t i = 0; i < COUNT(functions); i++)
        if (functions[i].calls == 0) {
            fprintf(stderr, "no test calls %s\n", functions[i].name);
            missing++;
        }
    CHECK(missing == 0);
}

int main(void)
{
    every_kind_property_and_event_works();
    every_property_follows_signals();
    the_tree_takes_the_shape_that_is_asked_for();
    a_node_is_scrolled_into_view();
    a_context_menu_belongs_to_its_node();
    a_text_is_copied_and_pasted();
    an_error_can_be_asked_for();
    a_callback_can_fail();
    an_application_runs_in_steps();
    an_application_can_be_a_part_of_a_program();
    nothing_was_left_out();
    return 0;
}
