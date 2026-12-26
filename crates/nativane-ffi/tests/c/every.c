/* Every function of the ABI is called with valid arguments and does what it
   says: a property reaches the core with its value, an event arrives with its
   payload. What there is comes from the spec, through every.h; this file only
   knows types. The last test fails for a function that nothing has called. */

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

static void string_arrives(nva_node node, const char *name,
                           nva_status (*set)(nva_node, const char *, size_t))
{
    CHECK(set(node, "Gr\303\274\303\237e \360\237\221\213", NVA_STRLEN) == NVA_OK);
    CHECK_PROPERTY(node, name, "String(\"Gr\303\274\303\237e \360\237\221\213\")");
    CHECK(set(node, NULL, 0) == NVA_OK);
    CHECK_PROPERTY(node, name, "String(\"\")");
    CHECK(set(node, "Cut off", 3) == NVA_OK);
    CHECK_PROPERTY(node, name, "String(\"Cut\")");
    CHECK(set(node, "", NVA_STRLEN) == NVA_OK);
    CHECK_PROPERTY(node, name, "String(\"\")");
    /* A length may count a NUL, which is a character like others. */
    CHECK(set(node, "a\0b", 3) == NVA_OK);
    CHECK_PROPERTY(node, name, "String(\"a\\0b\")");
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
#define ENUM(kind, property, Of) \
    enum_arrives(scene->nodes[KIND_##kind], #property, #Of, USE(nva_##kind##_set_##property));
    EVERY_PROPERTY(BOOL, F64, STRING, LENGTH, INSETS, ENUM)
#undef ARRIVES
#undef BOOL
#undef F64
#undef STRING
#undef LENGTH
#undef INSETS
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
EVERY_EVENT(PLAIN, STRING, BOOL)
#undef PLAIN
#undef STRING
#undef BOOL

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
    EVERY_EVENT(PLAIN, STRING, BOOL)
#undef PLAIN
#undef STRING
#undef BOOL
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
    if (strcmp(event->name, "change") == 0)
        return strcmp(event->type, "bool") == 0 ? "toggle" : "type W\303\266rter";
    if (strcmp(event->name, "closed") == 0)
        return NULL;
    fprintf(stderr, "say in action_for what causes the event %s\n", event->name);
    exit(1);
}

/* ---- The run, one step in each turn ---- */

struct run {
    struct scene scene;
    struct arrival arrivals[COUNT(events)];
    size_t step, next_event;
    int kind, errors, steps_released;
};

static void failed(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)status;
    (void)is_returned;
    fprintf(stderr, "%s: %s\n", nva_last_error_function(), nva_last_error_message());
    ((struct run *)user_data)->errors++;
}

/* Returns whether the step is done; otherwise it is repeated. */
static int cause_and_check_an_event(struct run *run)
{
    if (run->step % 2 == 0) {
        while (run->next_event < COUNT(events) && action_for(&events[run->next_event]) == NULL)
            run->next_event++;
        if (run->next_event == COUNT(events))
            return 1;
        const struct event *event = &events[run->next_event];
        CHECK(run->arrivals[run->next_event].calls == 0);
        CHECK(nva_test_perform(run->scene.nodes[event->kind], action_for(event)) == NVA_OK);
    } else {
        const struct event *event = &events[run->next_event];
        const struct arrival *arrival = &run->arrivals[run->next_event++];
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
    while (run->kind < KINDS && !kinds[run->kind].is_focusable)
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
    CHECK(nva_##kind##_set_##property(run->scene.nodes[KIND_##kind], #property, NVA_STRLEN) == NVA_OK);
    EVERY_PROPERTY(IGNORE, IGNORE, STRING, IGNORE, IGNORE, IGNORE)
#undef IGNORE
#undef STRING
    return 1;
}

static int close_the_window(struct run *run)
{
    CHECK(run->errors == 0);
    CHECK(USE(nva_node_close)(run->scene.nodes[KIND_window]) == NVA_OK);
    return 1;
}

static int (*const parts[])(struct run *) = {
    shows_every_property, has_normal_texts, cause_and_check_an_event, focus_every_kind,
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
        CHECK(events[i].handle(run.scene.nodes[events[i].kind], &run.arrivals[i]) == NVA_OK);

    CHECK(USE(nva_app_post)(run.scene.app, next_step, &run, step_released) == NVA_OK);
    CHECK(USE(nva_app_run)(run.scene.app) == NVA_OK);
    CHECK(part == COUNT(parts) && run.errors == 0);
    CHECK(run.steps_released > (int)COUNT(parts));
    for (size_t i = 0; i < COUNT(events); i++) {
        CHECK(run.arrivals[i].calls == 1);
        CHECK(run.arrivals[i].releases == 1);
    }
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

static void an_error_can_be_asked_for(void)
{
    CHECK(USE(nva_abi_version)() == NVA_ABI_VERSION);
    CHECK(nva_window_new(UINT64_MAX) == 0);
    CHECK(USE(nva_last_error)() == NVA_ERROR_HANDLE);
    CHECK_TEXT(USE(nva_last_error_message)(), "the number is not a handle");
    CHECK_TEXT(USE(nva_last_error_function)(), "nva_window_new");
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
    the_tree_takes_the_shape_that_is_asked_for();
    an_error_can_be_asked_for();
    nothing_was_left_out();
    return 0;
}
