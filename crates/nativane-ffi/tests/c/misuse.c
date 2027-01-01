/* Every function of the ABI with every wrong handle, and every property with
   every wrong value. Each such call returns the status that section 8 names,
   changes nothing, releases its callback once without calling it, and is told to
   the error handler exactly if the section says so. */

#include <pthread.h>

#include "scene.h"

/* ---- Every function with a handle ---- */

struct target {
    const char *name;
    /* What the handle stands for. A child and a signal in a list come with another
       handle, which is valid, and whose application is told. */
    enum of { OF_APP, OF_NODE, OF_CHILD, OF_SIGNAL, OF_LISTED, OF_EFFECT, OF_VALUE } of;
    /* The only kind that the function takes, or KINDS. */
    int kind;
    int has_callback;
    /* Calls it with this handle and otherwise valid arguments. */
    nva_status (*call)(uint64_t handle, struct data *data);
};

/* A valid parent for the functions that also take a child, and valid nodes for
   those that take signals. */
static nva_node parent;
static const struct scene *of;
static nva_signal valid_signal;

static void not_called(void *user_data)
{
    ((struct data *)user_data)->counts->calls++;
}

static nva_bool recompute_not_called(void *user_data)
{
    not_called(user_data);
    return 0;
}

static void value_not_called(void *user_data, nva_value out)
{
    (void)out;
    not_called(user_data);
}

static void plain_not_called(void *user_data, nva_node node)
{
    (void)node;
    not_called(user_data);
}

static void string_not_called(void *user_data, nva_node node, const char *value, size_t len)
{
    (void)node;
    (void)value;
    (void)len;
    not_called(user_data);
}

static void bool_not_called(void *user_data, nva_node node, nva_bool value)
{
    (void)node;
    (void)value;
    not_called(user_data);
}

static void f64_not_called(void *user_data, nva_node node, double value)
{
    (void)node;
    (void)value;
    not_called(user_data);
}

static void strings_not_called(void *user_data, nva_node node, const char *const *texts,
                               const size_t *lengths, size_t count)
{
    (void)node;
    (void)texts;
    (void)lengths;
    (void)count;
    not_called(user_data);
}

static void cells_not_called(void *user_data, size_t first, size_t count, size_t columns,
                             nva_value out)
{
    (void)first;
    (void)count;
    (void)columns;
    (void)out;
    not_called(user_data);
}

static void keys_not_called(void *user_data, size_t first, size_t count, nva_value out)
{
    cells_not_called(user_data, first, count, 0, out);
}

static void row_not_called(void *user_data, size_t index, nva_signal record, nva_node list)
{
    (void)index;
    (void)record;
    (void)list;
    not_called(user_data);
}

static void find_not_called(void *user_data, const char *const *keys, const size_t *lengths,
                            size_t count, int64_t *places)
{
    (void)places;
    strings_not_called(user_data, 0, keys, lengths, count);
}

static void text_not_called(void *user_data, const char *text, size_t length)
{
    (void)text;
    (void)length;
    not_called(user_data);
}

static void parts_not_called(void *user_data, nva_value out)
{
    (void)out;
    not_called(user_data);
}

static void error_not_called(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)status;
    (void)is_returned;
    not_called(user_data);
}

#define TARGET(name, ...)                                      \
    static nva_status call_##name(uint64_t handle, struct data *data) \
    {                                                          \
        (void)data;                                            \
        return name(handle, __VA_ARGS__);                      \
    }
#define SET(kind, property, ...) TARGET(nva_##kind##_set_##property, __VA_ARGS__)
#define BOOL(kind, property) SET(kind, property, 1)
#define F64(kind, property, min) SET(kind, property, 7)
#define STRING(kind, property) SET(kind, property, "changed", NVA_STRLEN)
#define LENGTH(kind, property) SET(kind, property, 7)
#define INSETS(kind, property, min) SET(kind, property, 7, 7, 7, 7)
static const char *const some_texts[] = {"changed"};
#define STRINGS(kind, property) SET(kind, property, some_texts, NULL, 1)
#define BYTES(kind, property) SET(kind, property, "changed", 7)
#define NODE(kind, property, other) SET(kind, property, of->nodes[KIND_##other])
#define ENUM(kind, property, Of) SET(kind, property, first_code(#Of))
static int32_t first_code(const char *name)
{
    for (size_t i = 0; i < COUNT(codes); i++)
        if (strcmp(codes[i].of, name) == 0)
            return codes[i].code;
    return 0;
}
EVERY_PROPERTY(BOOL, F64, STRING, LENGTH, INSETS, STRINGS, BYTES, NODE, ENUM)
#undef BOOL
#undef F64
#undef STRING
#undef LENGTH
#undef INSETS
#undef STRINGS
#undef BYTES
#undef NODE
#undef ENUM
#undef SET

/* Once with this node, and once with this signal after a valid one. */
#define BIND(kind, property)                                                          \
    TARGET(nva_##kind##_bind_##property, &valid_signal, 1, value_not_called, data,    \
           data_release)                                                              \
    static nva_status list_nva_##kind##_bind_##property(uint64_t handle, struct data *data) \
    {                                                                                 \
        const nva_signal signals[] = {valid_signal, handle};                          \
        return nva_##kind##_bind_##property(of->nodes[KIND_##kind], signals, 2,       \
                                            value_not_called, data, data_release);    \
    }
#define BIND_3(kind, property, third) BIND(kind, property)
#define NO_BIND(kind, property, other)
EVERY_PROPERTY(BIND, BIND_3, BIND, BIND, BIND_3, BIND, BIND, NO_BIND, BIND_3)
#undef BIND
#undef BIND_3

#define PLAIN(kind, event, property) \
    TARGET(nva_##kind##_on_##event, plain_not_called, data, data_release)
#define STRING(kind, event, property) \
    TARGET(nva_##kind##_on_##event, string_not_called, data, data_release)
#define BOOL(kind, event, property) \
    TARGET(nva_##kind##_on_##event, bool_not_called, data, data_release)
#define NUMBER(kind, event, property) \
    TARGET(nva_##kind##_on_##event, f64_not_called, data, data_release)
#define STRINGS(kind, event, property) \
    TARGET(nva_##kind##_on_##event, strings_not_called, data, data_release)
EVERY_EVENT(PLAIN, STRING, BOOL, NUMBER, STRINGS)
#undef PLAIN
#undef STRING
#undef BOOL
#undef NUMBER
#undef STRINGS

#define KIND(kind, Name, children, focusable)                              \
    static nva_status call_nva_##kind##_new(uint64_t app, struct data *data) \
    {                                                                      \
        (void)data;                                                        \
        return nva_##kind##_new(app) == 0 ? NVA_ERROR_HANDLE : NVA_OK;     \
    }
EVERY_KIND(KIND)
#undef KIND

TARGET(nva_app_post, not_called, data, data_release)
TARGET(nva_app_copy_text, "changed", NVA_STRLEN)
TARGET(nva_app_paste_text, text_not_called, data, data_release)
TARGET(nva_app_on_error, error_not_called, data, data_release)
TARGET(nva_app_has, NVA_CAPABILITY_SCREENSHOT)
TARGET(nva_table_set_records, 1, cells_not_called, keys_not_called, find_not_called, data,
       data_release)
TARGET(nva_list_set_records, 1, row_not_called, keys_not_called, find_not_called, data,
       data_release)
TARGET(nva_native_host_set_parts, parts_not_called, data, data_release)
TARGET(nva_value_add_part, "a", 1, "a", 1, 0, 0, 1, 1)
TARGET(nva_node_reset_records, 1)
TARGET(nva_node_update_record, 0)
TARGET(nva_node_scroll_to, "key", NVA_STRLEN)
TARGET(nva_value_set_bool, 1)
TARGET(nva_value_set_f64, 7)
TARGET(nva_value_set_string, "changed", NVA_STRLEN)
TARGET(nva_value_set_length, 7)
TARGET(nva_value_set_insets, 7, 7, 7, 7)
TARGET(nva_value_set_strings, some_texts, NULL, 1)
TARGET(nva_value_set_bytes, "changed", 7)
TARGET(nva_value_set_enum, NVA_ALIGN_CENTER)

/* The status of a function that makes something, for a wrong handle. */
static nva_status made(uint64_t handle)
{
    return handle == 0 ? NVA_ERROR_HANDLE : NVA_OK;
}

static nva_status call_nva_source_new(uint64_t handle, struct data *data)
{
    (void)data;
    return made(nva_source_new(handle));
}

static nva_status call_nva_derived_new(uint64_t handle, struct data *data)
{
    return made(nva_derived_new(handle, NULL, 0, recompute_not_called, data, data_release));
}

static nva_status list_nva_derived_new(uint64_t handle, struct data *data)
{
    const nva_signal signals[] = {valid_signal, handle};
    return made(
        nva_derived_new(of->app, signals, 2, recompute_not_called, data, data_release));
}

static nva_status call_nva_effect_new(uint64_t handle, struct data *data)
{
    return made(nva_effect_new(handle, NULL, 0, not_called, data, data_release));
}

static nva_status list_nva_effect_new(uint64_t handle, struct data *data)
{
    const nva_signal signals[] = {valid_signal, handle};
    return made(
        nva_effect_new(of->nodes[KIND_label], signals, 2, not_called, data, data_release));
}

static const struct {
    int kind;
    nva_status (*bind)(nva_node, const nva_signal *, size_t, nva_value_fn, void *, nva_release_fn);
} binds[] = {
#define BIND(kind, property) {KIND_##kind, nva_##kind##_bind_##property},
#define BIND_3(kind, property, third) BIND(kind, property)
    EVERY_PROPERTY(BIND, BIND_3, BIND, BIND, BIND_3, BIND, BIND, NO_BIND, BIND_3)
#undef BIND
#undef BIND_3
};

#define ONLY_HANDLE(name)                                             \
    static nva_status call_##name(uint64_t handle, struct data *data) \
    {                                                                 \
        (void)data;                                                   \
        return name(handle);                                          \
    }
ONLY_HANDLE(nva_app_run)
ONLY_HANDLE(nva_app_destroy)
ONLY_HANDLE(nva_app_quit)
ONLY_HANDLE(nva_app_start)

static nva_status call_nva_app_step(uint64_t handle, struct data *data)
{
    (void)data;
    return nva_app_step(handle, 0);
}

ONLY_HANDLE(nva_app_quit_now)
ONLY_HANDLE(nva_source_changed)
ONLY_HANDLE(nva_signal_refresh)
ONLY_HANDLE(nva_signal_release)
ONLY_HANDLE(nva_effect_release)
ONLY_HANDLE(nva_node_detach)
ONLY_HANDLE(nva_node_destroy)
ONLY_HANDLE(nva_node_clear)
ONLY_HANDLE(nva_node_focus)
ONLY_HANDLE(nva_node_scroll_into_view)
static nva_status call_nva_node_computed_size(uint64_t handle, struct data *data)
{
    (void)data;
    return nva_node_computed_size(handle, NULL, NULL);
}
ONLY_HANDLE(nva_node_remove_context_menu)
ONLY_HANDLE(nva_node_close)

/* A window over which a Dialog can be opened. */
static nva_node below;

static nva_status open_it(uint64_t handle, struct data *data)
{
    (void)data;
    return nva_node_open(handle, below);
}

/* A child that is valid if the parent is. */
static nva_node child;

static nva_status append_to(uint64_t handle, struct data *data)
{
    (void)data;
    return nva_node_append(handle, child);
}

static nva_status append_child(uint64_t handle, struct data *data)
{
    (void)data;
    return nva_node_append(parent, handle);
}

static nva_status insert_into(uint64_t handle, struct data *data)
{
    (void)data;
    return nva_node_insert(handle, child, 0);
}

static nva_status insert_child(uint64_t handle, struct data *data)
{
    (void)data;
    return nva_node_insert(parent, handle, 0);
}

static nva_status menu_at(uint64_t handle, struct data *data)
{
    (void)data;
    return nva_node_set_context_menu(handle, child);
}

static nva_status menu_of(uint64_t handle, struct data *data)
{
    (void)data;
    return nva_node_set_context_menu(parent, handle);
}

static const struct target targets[] = {
#define KIND(kind, Name, children, focusable) \
    {"nva_" #kind "_new", OF_APP, KINDS, 0, call_nva_##kind##_new},
    EVERY_KIND(KIND)
#undef KIND
/* Some entries have a third argument. */
#define SET(kind, property) \
    {"nva_" #kind "_set_" #property, OF_NODE, KIND_##kind, 0, call_nva_##kind##_set_##property},
#define SET_3(kind, property, third) SET(kind, property)
    EVERY_PROPERTY(SET, SET_3, SET, SET, SET_3, SET, SET, SET_3, SET_3)
#undef SET
#undef SET_3
#define BIND(kind, property)                                                             \
    {"nva_" #kind "_bind_" #property, OF_NODE, KIND_##kind, 1,                           \
     call_nva_##kind##_bind_##property},                                                 \
        {"nva_" #kind "_bind_" #property, OF_LISTED, KINDS, 1,                           \
         list_nva_##kind##_bind_##property},
#define BIND_3(kind, property, third) BIND(kind, property)
    EVERY_PROPERTY(BIND, BIND_3, BIND, BIND, BIND_3, BIND, BIND, NO_BIND, BIND_3)
#undef BIND
#undef BIND_3
#define ON(kind, event, property) \
    {"nva_" #kind "_on_" #event, OF_NODE, KIND_##kind, 1, call_nva_##kind##_on_##event},
    EVERY_EVENT(ON, ON, ON, ON, ON)
#undef ON
    {"nva_app_run", OF_APP, KINDS, 0, call_nva_app_run},
    {"nva_app_step", OF_APP, KINDS, 0, call_nva_app_step},
    {"nva_app_destroy", OF_APP, KINDS, 0, call_nva_app_destroy},
    {"nva_app_post", OF_APP, KINDS, 1, call_nva_app_post},
    {"nva_app_copy_text", OF_APP, KINDS, 0, call_nva_app_copy_text},
    {"nva_app_paste_text", OF_APP, KINDS, 1, call_nva_app_paste_text},
    {"nva_app_on_error", OF_APP, KINDS, 1, call_nva_app_on_error},
    {"nva_app_has", OF_APP, KINDS, 0, call_nva_app_has},
    {"nva_app_quit", OF_APP, KINDS, 0, call_nva_app_quit},
    {"nva_app_start", OF_APP, KINDS, 0, call_nva_app_start},
    {"nva_app_quit_now", OF_APP, KINDS, 0, call_nva_app_quit_now},
    {"nva_source_new", OF_APP, KINDS, 0, call_nva_source_new},
    {"nva_source_changed", OF_SIGNAL, KINDS, 0, call_nva_source_changed},
    {"nva_derived_new", OF_APP, KINDS, 1, call_nva_derived_new},
    {"nva_derived_new", OF_LISTED, KINDS, 1, list_nva_derived_new},
    {"nva_signal_refresh", OF_SIGNAL, KINDS, 0, call_nva_signal_refresh},
    {"nva_signal_release", OF_SIGNAL, KINDS, 0, call_nva_signal_release},
    {"nva_effect_new", OF_NODE, KINDS, 1, call_nva_effect_new},
    {"nva_effect_new", OF_LISTED, KINDS, 1, list_nva_effect_new},
    {"nva_effect_release", OF_EFFECT, KINDS, 0, call_nva_effect_release},
    {"nva_value_set_bool", OF_VALUE, KINDS, 0, call_nva_value_set_bool},
    {"nva_value_set_f64", OF_VALUE, KINDS, 0, call_nva_value_set_f64},
    {"nva_value_set_string", OF_VALUE, KINDS, 0, call_nva_value_set_string},
    {"nva_value_set_length", OF_VALUE, KINDS, 0, call_nva_value_set_length},
    {"nva_value_set_insets", OF_VALUE, KINDS, 0, call_nva_value_set_insets},
    {"nva_value_set_strings", OF_VALUE, KINDS, 0, call_nva_value_set_strings},
    {"nva_value_set_bytes", OF_VALUE, KINDS, 0, call_nva_value_set_bytes},
    {"nva_value_set_enum", OF_VALUE, KINDS, 0, call_nva_value_set_enum},
    {"nva_node_append", OF_NODE, KINDS, 0, append_to},
    {"nva_node_append", OF_CHILD, KINDS, 0, append_child},
    {"nva_node_open", OF_NODE, KIND_dialog, 0, open_it},
    {"nva_node_insert", OF_NODE, KINDS, 0, insert_into},
    {"nva_node_insert", OF_CHILD, KINDS, 0, insert_child},
    {"nva_node_set_context_menu", OF_NODE, KINDS, 0, menu_at},
    {"nva_node_set_context_menu", OF_CHILD, KINDS, 0, menu_of},
    {"nva_node_remove_context_menu", OF_NODE, KINDS, 0, call_nva_node_remove_context_menu},
    {"nva_node_detach", OF_NODE, KINDS, 0, call_nva_node_detach},
    {"nva_node_destroy", OF_NODE, KINDS, 0, call_nva_node_destroy},
    {"nva_node_clear", OF_NODE, KINDS, 0, call_nva_node_clear},
    {"nva_node_focus", OF_NODE, KINDS, 0, call_nva_node_focus},
    {"nva_node_computed_size", OF_NODE, KINDS, 0, call_nva_node_computed_size},
    {"nva_node_scroll_into_view", OF_NODE, KINDS, 0, call_nva_node_scroll_into_view},
    {"nva_node_close", OF_NODE, KIND_window, 0, call_nva_node_close},
    {"nva_table_set_records", OF_NODE, KIND_table, 1, call_nva_table_set_records},
    {"nva_list_set_records", OF_NODE, KIND_list, 1, call_nva_list_set_records},
    {"nva_native_host_set_parts", OF_NODE, KIND_native_host, 1, call_nva_native_host_set_parts},
    {"nva_value_add_part", OF_VALUE, KINDS, 0, call_nva_value_add_part},
    {"nva_node_reset_records", OF_NODE, KIND_table, 0, call_nva_node_reset_records},
    {"nva_node_update_record", OF_NODE, KIND_table, 0, call_nva_node_update_record},
    {"nva_node_scroll_to", OF_NODE, KIND_table, 0, call_nva_node_scroll_to},
};

/* Those without a handle. nva_app_new and nva_callback_fail have tests of their
   own below, and nva_app_new_within in embedded.h. */
static const char *const without_handle[] = {
    "nva_last_error",  "nva_last_error_message", "nva_last_error_function",
    "nva_abi_version", "nva_app_new",            "nva_callback_fail",
    "nva_app_new_within",
};

static void no_function_is_left_out(void)
{
    static const char *const names[] = {
#define FUNCTION(name) #name,
        EVERY_FUNCTION(FUNCTION)
#undef FUNCTION
    };
    for (size_t i = 0; i < COUNT(names); i++) {
        int found = 0;
        for (size_t j = 0; j < COUNT(targets); j++)
            found |= strcmp(targets[j].name, names[i]) == 0;
        for (size_t j = 0; j < COUNT(without_handle); j++)
            found |= strcmp(without_handle[j], names[i]) == 0;
        if (!found)
            fprintf(stderr, "add %s to the targets\n", names[i]);
        CHECK(found);
    }
}

/* ---- One wrong call ---- */

static struct told {
    int calls, returned;
    nva_status status;
} told;

static void count_error(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data;
    told.calls++;
    told.returned += is_returned;
    told.status = status;
}

/* All that can be seen of the application. */
static char *state(const struct scene *scene)
{
    const char *text = nva_test_describe(scene->nodes[KIND_window]);
    char *copy = malloc(strlen(text) + 1);
    CHECK(copy != NULL);
    return strcpy(copy, text);
}

enum tells { TELLS_NOBODY, TELLS_THE_HANDLER };

static void explain(const char *function, const char *wrong)
{
    fprintf(stderr, "in %s with %s:\n", function, wrong);
}

#define CHECK_CALL(condition)             \
    do {                                  \
        if (!(condition))                 \
            explain(target->name, wrong); \
        CHECK(condition);                 \
    } while (0)

/* Whether it also takes another kind than its own: a Dialog closes as well, all that is
   opened is, and the functions for records that are not those of a kind are for a List. */
static int takes_too(const struct target *target, int kind)
{
    if (strcmp(target->name, "nva_node_close") == 0)
        return kind == KIND_dialog;
    if (strcmp(target->name, "nva_node_open") == 0)
        return kind == KIND_message || kind == KIND_open_dialog || kind == KIND_save_dialog;
    return target->kind == KIND_table && strncmp(target->name, "nva_node", 8) == 0
        && kind == KIND_list;
}

static void refuse(const struct target *target, const char *wrong, uint64_t handle,
                   nva_status expected, enum tells tells)
{
    struct counts counts = {0, 0};
    struct data *data = target->has_callback ? data_new(&counts) : NULL;
    told = (struct told){0, 0, 0};

    /* Another error than the expected one, to see which one is left. */
    CHECK(nva_app_new(NVA_ABI_VERSION, "", 0) == 0);
    nva_status before = nva_last_error();
    CHECK(before == NVA_ERROR_VALUE);

    nva_status status = target->call(handle, data);
    /* That of a function that makes something. */
    if (strstr(target->name, "_new") != NULL && handle != 0) {
        CHECK_CALL(status != NVA_OK);
        status = nva_last_error();
    }
    if (status != expected)
        fprintf(stderr, "returned %d instead of %d\n", (int)status, (int)expected);
    CHECK_CALL(status == expected);
    if (handle == 0) {
        CHECK_CALL(nva_last_error() == before);
    } else {
        CHECK_CALL(nva_last_error() == expected);
        CHECK_CALL(strcmp(nva_last_error_function(), target->name) == 0);
        CHECK_CALL(nva_last_error_message()[0] != '\0');
    }
    CHECK_CALL(counts.calls == 0);
    CHECK_CALL(counts.releases == target->has_callback);
    CHECK_CALL(told.calls == (tells == TELLS_THE_HANDLER));
    if (told.calls != 0)
        CHECK_CALL(told.returned == 1 && told.status == expected);
}

/* ---- Handles ---- */

/* What belongs to an application besides its nodes. */
struct others {
    nva_signal source, derived, released;
    nva_effect effect, ended;
    /* Of a callback that has returned: there is no other outside of one. */
    nva_value value;
};

static nva_bool unchanged(void *user_data)
{
    (void)user_data;
    return 0;
}

static void ignore(void *user_data)
{
    (void)user_data;
}

static void keep_value(void *user_data, nva_value out)
{
    *(nva_value *)user_data = out;
}

static struct others others_new(const struct scene *scene)
{
    struct others others = {0};
    nva_node label = scene->nodes[KIND_label];
    others.released = nva_source_new(scene->app);
    CHECK(nva_signal_release(others.released) == NVA_OK);
    others.source = nva_source_new(scene->app);
    CHECK(others.source != 0 && others.source != others.released);
    others.derived = nva_derived_new(scene->app, &others.source, 1, unchanged, NULL, NULL);
    CHECK(others.derived != 0);
    others.ended = nva_effect_new(label, NULL, 0, ignore, NULL, NULL);
    CHECK(others.ended != 0 && nva_effect_release(others.ended) == NVA_OK);
    others.effect = nva_effect_new(label, &others.source, 1, ignore, NULL, NULL);
    CHECK(others.effect != 0);
    CHECK(nva_label_bind_text(label, NULL, 0, keep_value, &others.value, NULL) == NVA_OK);
    CHECK(others.value != 0);
    /* It holds a pointer to a variable here. */
    CHECK(nva_label_set_text(label, "", 0) == NVA_OK);
    return others;
}

static void every_wrong_handle_is_refused(void)
{
    struct scene scene = scene_new(), other = scene_new(), ended = scene_new();
    CHECK(nva_app_destroy(ended.app) == NVA_OK);
    CHECK(nva_app_on_error(scene.app, count_error, NULL, NULL) == NVA_OK);
    CHECK(nva_app_on_error(other.app, count_error, NULL, NULL) == NVA_OK);
    nva_node stale = nva_label_new(scene.app);
    CHECK(nva_node_destroy(stale) == NVA_OK);
    /* This may take the place of the other one, but not its handle. */
    child = nva_label_new(scene.app);
    below = scene.nodes[KIND_window];
    CHECK(child != 0 && child != stale);
    parent = scene.nodes[KIND_column];
    of = &scene;
    const struct others own = others_new(&scene), foreign = others_new(&other);
    valid_signal = own.source;
    char *before = state(&scene), *other_before = state(&other);

    const uint64_t never_made[] = {
        1, 2, 1ull << 44, 1ull << 45, 3ull << 44, 1ull << 46 | 1ull << 44, UINT64_MAX,
        /* As those of an application that does not exist yet. */
        scene.app + (1000ull << 46), scene.nodes[KIND_label] + (1000ull << 46),
    };
    for (size_t i = 0; i < COUNT(targets); i++) {
        const struct target *target = &targets[i];
        refuse(target, "0", 0, NVA_ERROR_HANDLE, TELLS_NOBODY);
        /* A child that is wrong is told to the application of the parent. */
        int is_second = target->of == OF_CHILD || target->of == OF_LISTED;
        enum tells elsewhere = is_second ? TELLS_THE_HANDLER : TELLS_NOBODY;
        for (size_t j = 0; j < COUNT(never_made); j++)
            refuse(target, "a random number", never_made[j], NVA_ERROR_HANDLE, elsewhere);
        /* What stands for something else, or did for the right thing. */
        const struct {
            const char *name;
            uint64_t handle;
            enum of is;
        } wrong_ones[] = {
            {"an application", scene.app, OF_APP},
            {"a node", scene.nodes[KIND_label], OF_NODE},
            {"a signal", own.source, OF_SIGNAL},
            {"an effect", own.effect, OF_EFFECT},
            {"a destroyed node", stale, OF_VALUE},
            {"a released signal", own.released, OF_VALUE},
            {"a released effect", own.ended, OF_VALUE},
            {"a value from before", own.value, OF_APP},
        };
        enum of expected = target->of == OF_CHILD ? OF_NODE
                           : target->of == OF_LISTED ? OF_SIGNAL
                                                     : target->of;
        /* What nva_app_run, nva_app_step and nva_app_start return is for their caller alone. */
        int is_start = strcmp(target->name, "nva_app_run") == 0 ||
                       strcmp(target->name, "nva_app_step") == 0 ||
                       strcmp(target->name, "nva_app_start") == 0;
        enum tells tells = is_start ? TELLS_NOBODY : TELLS_THE_HANDLER;
        for (size_t j = 0; j < COUNT(wrong_ones); j++)
            /* The last ones are wrong for every function. */
            if (j >= 4 || wrong_ones[j].is != expected)
                refuse(target, wrong_ones[j].name, wrong_ones[j].handle, NVA_ERROR_HANDLE, tells);
        if (target->of == OF_APP) {
            refuse(target, "an application that has ended", ended.app, NVA_ERROR_ENDED,
                   TELLS_NOBODY);
            continue;
        }
        if (strcmp(target->name, "nva_source_changed") == 0)
            refuse(target, "a derived signal", own.derived, NVA_ERROR_KIND, TELLS_THE_HANDLER);
        if (target->of == OF_LISTED)
            refuse(target, "a signal of another application", foreign.source,
                   NVA_ERROR_OTHER_APPLICATION, TELLS_THE_HANDLER);
        if (expected != OF_NODE)
            continue;
        int kind = target->kind == KINDS ? KIND_button : target->kind;
        refuse(target, "a node of an application that has ended", ended.nodes[kind],
               NVA_ERROR_ENDED, elsewhere);
        if (target->of == OF_CHILD)
            refuse(target, "a node of another application", other.nodes[KIND_label],
                   NVA_ERROR_OTHER_APPLICATION, TELLS_THE_HANDLER);
        for (int wrong = 0; target->kind != KINDS && wrong < KINDS; wrong++)
            if (wrong != target->kind && !takes_too(target, wrong))
                refuse(target, kinds[wrong].name, scene.nodes[wrong], NVA_ERROR_KIND,
                       TELLS_THE_HANDLER);
        if (strcmp(target->name, "nva_node_focus") == 0)
            for (int wrong = 0; wrong < KINDS; wrong++)
                if (!kinds[wrong].is_focusable)
                    refuse(target, kinds[wrong].name, scene.nodes[wrong], NVA_ERROR_KIND,
                           TELLS_THE_HANDLER);
    }
    CHECK_TEXT(nva_test_describe(scene.nodes[KIND_window]), before);
    CHECK_TEXT(nva_test_describe(other.nodes[KIND_window]), other_before);
    CHECK_TEXT(nva_test_describe(child), "Label");
    free(before);
    free(other_before);

    /* All that has prevented the start of both. */
    CHECK_REFUSED(nva_app_run(scene.app), NVA_ERROR_INTERFACE);
    CHECK(nva_app_destroy(other.app) == NVA_OK);
}

static void no_node_takes_what_makes_no_tree(void)
{
    struct scene scene = scene_new();
    CHECK(nva_app_on_error(scene.app, count_error, NULL, NULL) == NVA_OK);
    nva_node extra = nva_label_new(scene.app), window = nva_window_new(scene.app);
    /* Those that take one child are full. The window of the scene is. */
    for (int kind = 0; kind < KINDS; kind++)
        if (kinds[kind].children == 1 && kind != KIND_window)
            CHECK(nva_node_append(scene.nodes[kind], nva_label_new(scene.app)) == NVA_OK);
    char *before = state(&scene);
    for (int kind = 0; kind < KINDS; kind++) {
        /* None takes a Window or itself, and a full one takes nothing. */
        nva_node node = scene.nodes[kind];
        CHECK_REFUSED(nva_node_append(node, window), NVA_ERROR_TREE);
        CHECK_REFUSED(nva_node_append(node, node), NVA_ERROR_TREE);
        CHECK_REFUSED(nva_node_insert(node, extra, 1000), NVA_ERROR_TREE);
        if (kinds[kind].children != SIZE_MAX)
            CHECK_REFUSED(nva_node_append(node, extra), NVA_ERROR_TREE);
    }
    CHECK_REFUSED(nva_node_append(scene.nodes[KIND_row], scene.nodes[KIND_column]),
                  NVA_ERROR_TREE);
    CHECK_REFUSED(nva_node_detach(window), NVA_ERROR_TREE);
    nva_node dialog = nva_dialog_new(scene.app);
    nva_node message = nva_message_new(scene.app);
    CHECK_REFUSED(nva_node_open(dialog, extra), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_node_open(dialog, dialog), NVA_ERROR_TREE);
    CHECK_REFUSED(nva_node_open(message, dialog), NVA_ERROR_TREE);
    CHECK_REFUSED(nva_node_open(dialog, message), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_node_close(message), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_node_detach(message), NVA_ERROR_TREE);
    CHECK(nva_node_destroy(message) == NVA_OK);
    CHECK(nva_node_open(dialog, window) == NVA_OK);
    CHECK_REFUSED(nva_node_open(dialog, window), NVA_ERROR_TREE);
    CHECK_REFUSED(nva_node_scroll_into_view(window), NVA_ERROR_TREE);
    nva_node menu = nva_menu_new(scene.app), label = nva_label_new(scene.app);
    const int without_menu[] = {KIND_window, KIND_table_column, KIND_menu, KIND_menu_item};
    for (size_t i = 0; i < COUNT(without_menu); i++) {
        nva_node node = scene.nodes[without_menu[i]];
        CHECK_REFUSED(nva_node_set_context_menu(node, menu), NVA_ERROR_KIND);
        CHECK_REFUSED(nva_node_remove_context_menu(node), NVA_ERROR_KIND);
    }
    CHECK_REFUSED(nva_node_set_context_menu(dialog, menu), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_node_set_context_menu(label, extra), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_node_set_context_menu(label, scene.nodes[KIND_menu]), NVA_ERROR_TREE);
    CHECK(nva_node_set_context_menu(label, menu) == NVA_OK);
    CHECK_REFUSED(nva_node_set_context_menu(extra, menu), NVA_ERROR_TREE);
    CHECK_REFUSED(nva_node_append(window, menu), NVA_ERROR_TREE);
    CHECK_TEXT(nva_test_describe(scene.nodes[KIND_window]), before);
    free(before);
    CHECK(nva_app_destroy(scene.app) == NVA_OK);
}

/* A program may forget a handle without any error before. This runs first, as
   the last error of the thread is there to stay. */
static void the_handle_0_is_never_told_to_the_application(void)
{
    nva_app app = test_app();
    nva_node window = nva_window_new(app);
    CHECK(nva_last_error() == NVA_OK);
    CHECK(nva_app_on_error(app, count_error, NULL, NULL) == NVA_OK);
    CHECK_REFUSED(nva_node_append(window, 0), NVA_ERROR_HANDLE);
    CHECK_TEXT(nva_last_error_message(), "the handle is 0");
    CHECK(told.calls == 0);
    CHECK(nva_node_close(window) == NVA_OK);
    CHECK(nva_app_run(app) == NVA_OK);
}

/* ---- Values ---- */

/* Checks one wrong value: the call is written out for the message. */
#define REFUSE_VALUE(node, name, call)                                   \
    do {                                                                 \
        char *before_ = malloc(strlen(nva_test_property(node, name)) + 1); \
        CHECK(before_ != NULL);                                          \
        strcpy(before_, nva_test_property(node, name));                  \
        told = (struct told){0, 0, 0};                                   \
        CHECK_REFUSED(call, NVA_ERROR_VALUE);                            \
        CHECK(told.calls == 1 && told.returned == 1);                    \
        CHECK(told.status == NVA_ERROR_VALUE);                           \
        CHECK_TEXT(nva_test_property(node, name), before_);              \
        free(before_);                                                   \
    } while (0)

static void refuse_f64(nva_node node, const char *name, nva_status (*set)(nva_node, double),
                       double min)
{
    const double wrong[] = {NAN, -NAN, INFINITY, -INFINITY, min - 1};
    CHECK(set(node, 3) == NVA_OK);
    for (size_t i = 0; i < COUNT(wrong); i++)
        REFUSE_VALUE(node, name, set(node, wrong[i]));
}

static void refuse_length(nva_node node, const char *name, nva_status (*set)(nva_node, double))
{
    /* NVA_AUTO is this very number, and no other below 0: not -1, which a wrong
       subtraction can give. */
    const double wrong[] = {
        NAN,  INFINITY, -INFINITY, -2,
        -1,   -0.5,     nextafter(NVA_AUTO, 0), nextafter(NVA_AUTO, -INFINITY),
    };
    CHECK(set(node, 3) == NVA_OK);
    for (size_t i = 0; i < COUNT(wrong); i++)
        REFUSE_VALUE(node, name, set(node, wrong[i]));
}

static void refuse_insets(nva_node node, const char *name,
                          nva_status (*set)(nva_node, double, double, double, double), double min)
{
    const double wrong[] = {NAN, INFINITY, -INFINITY, min - 1};
    CHECK(set(node, 1, 2, 3, 4) == NVA_OK);
    for (size_t i = 0; i < COUNT(wrong); i++)
        for (int side = 0; side < 4; side++) {
            double sides[4] = {5, 5, 5, 5};
            sides[side] = wrong[i];
            REFUSE_VALUE(node, name, set(node, sides[0], sides[1], sides[2], sides[3]));
        }
}

/* Not UTF-8: a lone start and a lone end of a character, one that is too long,
   half of a pair of UTF-16, and one above the last. */
static const char *const not_utf8[] = {
    "a\303", "\251a", "\300\200", "\355\240\200", "\364\220\200\200", "\377",
};

static void refuse_string(nva_node node, const char *name,
                          nva_status (*set)(nva_node, const char *, size_t))
{
    /* What was there before. A shortcut does not take any text. */
    CHECK(set(node, "F5", NVA_STRLEN) == NVA_OK);
    if (strcmp(name, "shortcut") == 0)
        REFUSE_VALUE(node, name, set(node, "Ctrl+C", NVA_STRLEN));
    REFUSE_VALUE(node, name, set(node, NULL, 1));
    REFUSE_VALUE(node, name, set(node, NULL, NVA_STRLEN));
    /* As a negative length turns out. */
    REFUSE_VALUE(node, name, set(node, "text", (size_t)-2));
    for (size_t i = 0; i < COUNT(not_utf8); i++) {
        REFUSE_VALUE(node, name, set(node, not_utf8[i], NVA_STRLEN));
        REFUSE_VALUE(node, name, set(node, not_utf8[i], strlen(not_utf8[i])));
    }
    /* A length that cuts a character in two. */
    REFUSE_VALUE(node, name, set(node, "\303\274", 1));
}

/* Of any list; that the texts are different is a rule of the options alone. */
static void refuse_strings(nva_node node, const char *name,
                           nva_status (*set)(nva_node, const char *const *, const size_t *, size_t))
{
    const char *const before[] = {"before"};
    CHECK(set(node, before, NULL, 1) == NVA_OK);
    REFUSE_VALUE(node, name, set(node, NULL, NULL, 1));
    /* As a negative number turns out. */
    REFUSE_VALUE(node, name, set(node, before, NULL, (size_t)-1));
    const char *const with_null[] = {"first", NULL};
    const size_t one_each[] = {1, 1}, none[] = {1, 0};
    REFUSE_VALUE(node, name, set(node, with_null, NULL, 2));
    CHECK_TEXT(nva_last_error_message(), "text number 1, counted from 0: the string is NULL");
    REFUSE_VALUE(node, name, set(node, with_null, one_each, 2));
    const char *const cut[] = {"first", "\303\274"};
    REFUSE_VALUE(node, name, set(node, cut, one_each, 2));
    for (size_t i = 0; i < COUNT(not_utf8); i++) {
        const char *const texts[] = {"first", not_utf8[i]};
        REFUSE_VALUE(node, name, set(node, texts, NULL, 2));
    }
    if (strcmp(name, "options") == 0) {
        const char *const equal[] = {"A4", "A5", "A4"}, *const empty[] = {"A4", ""};
        REFUSE_VALUE(node, name, set(node, equal, NULL, 3));
        REFUSE_VALUE(node, name, set(node, empty, NULL, 2));
        REFUSE_VALUE(node, name, set(node, with_null, none, 2));
    }
}

static void refuse_bytes(nva_node node, const char *name,
                         nva_status (*set)(nva_node, const void *, size_t))
{
    CHECK(set(node, "before", 6) == NVA_OK);
    REFUSE_VALUE(node, name, set(node, NULL, 1));
    /* As a negative number turns out. */
    REFUSE_VALUE(node, name, set(node, "before", (size_t)-1));
}

static const int32_t no_codes[] = {0, 1000, -1, INT32_MIN, INT32_MAX};

static void refuse_enum(nva_node node, const char *name, const char *enumeration,
                        nva_status (*set)(nva_node, int32_t))
{
    for (size_t i = 0; i < COUNT(no_codes); i++)
        REFUSE_VALUE(node, name, set(node, no_codes[i]));
    /* Nor one of another enum. */
    for (size_t i = 0; i < COUNT(codes); i++)
        if (strcmp(codes[i].of, enumeration) != 0)
            REFUSE_VALUE(node, name, set(node, codes[i].code));
}

/* The value is another node: one that is there, of this application and of a kind that the
   property takes, which a Window is not of any so far. No second node can have the same. */
static void refuse_node(nva_node node, const char *name, nva_status (*set)(nva_node, nva_node),
                        nva_node other, nva_node (*make)(nva_app))
{
    CHECK(set(node, other) == NVA_OK);
    char before[128];
    snprintf(before, sizeof before, "%s", nva_test_property(node, name));
    nva_node gone = nva_button_new(of->app);
    CHECK(gone != 0 && nva_node_destroy(gone) == NVA_OK);
    /* What could not be made was an error before. */
    CHECK(set(node, 0) == NVA_ERROR_HANDLE);
    CHECK_REFUSED(set(node, gone), NVA_ERROR_HANDLE);
    CHECK_REFUSED(set(node, of->app), NVA_ERROR_HANDLE);
    CHECK_REFUSED(set(node, node), NVA_ERROR_KIND);
    CHECK_REFUSED(set(node, of->nodes[KIND_window]), NVA_ERROR_KIND);
    struct scene foreign = scene_new();
    CHECK_REFUSED(set(node, foreign.nodes[KIND_button]), NVA_ERROR_OTHER_APPLICATION);
    CHECK(nva_app_destroy(foreign.app) == NVA_OK);
    nva_node second = make(of->app);
    CHECK(second != 0);
    char without[128];
    snprintf(without, sizeof without, "%s", nva_test_property(second, name));
    CHECK_REFUSED(set(second, other), NVA_ERROR_TREE);
    CHECK_TEXT(nva_test_property(second, name), without);
    CHECK(nva_node_destroy(second) == NVA_OK);
    CHECK_TEXT(nva_test_property(node, name), before);
}

/* The same for each function that takes signals and a callback. */
#define REFUSE_LIST(call_with)                                                             \
    do {                                                                                   \
        struct counts counts_ = {0, 0};                                                    \
        told = (struct told){0, 0, 0};                                                     \
        nva_signal source_ = valid_signal;                                                 \
        CHECK((call_with(NULL, 1, not_null, data_new(&counts_))) == 0);                    \
        CHECK((call_with(&source_, SIZE_MAX, not_null, data_new(&counts_))) == 0);         \
        CHECK((call_with(&source_, SIZE_MAX / 8, not_null, data_new(&counts_))) == 0);     \
        CHECK((call_with(&source_, 1, NULL, data_new(&counts_))) == 0);                    \
        CHECK(nva_last_error() == NVA_ERROR_VALUE && counts_.calls == 0);                  \
        CHECK(counts_.releases == 4 && told.calls == 4 && told.status == NVA_ERROR_VALUE); \
    } while (0)

static void wrong_lists_and_callbacks_are_refused(const struct scene *scene)
{
    valid_signal = nva_source_new(scene->app);
    CHECK(valid_signal != 0);
#define DERIVED(signals, count, callback, data) \
    nva_derived_new(scene->app, signals, count, callback, data, data_release)
#define EFFECT(signals, count, callback, data) \
    nva_effect_new(scene->nodes[KIND_label], signals, count, callback, data, data_release)
    {
        nva_recompute_fn not_null = recompute_not_called;
        REFUSE_LIST(DERIVED);
    }
    {
        nva_task_fn not_null = not_called;
        REFUSE_LIST(EFFECT);
    }
#undef DERIVED
#undef EFFECT
    nva_value_fn not_null = value_not_called;
    char *before = state(scene);
    for (size_t i = 0; i < COUNT(binds); i++) {
        nva_node node = scene->nodes[binds[i].kind];
#define BIND(signals, count, callback, data) \
    binds[i].bind(node, signals, count, callback, data, data_release) - NVA_ERROR_VALUE
        REFUSE_LIST(BIND);
#undef BIND
    }
    CHECK_TEXT(nva_test_describe(scene->nodes[KIND_window]), before);
    free(before);
}

static void every_wrong_value_is_refused(void)
{
    struct scene scene = scene_new();
    of = &scene;
    CHECK(nva_app_on_error(scene.app, count_error, NULL, NULL) == NVA_OK);
#define TO(kind, property) of->nodes[KIND_##kind], #property
/* There is no wrong one. */
#define BOOL(kind, property)
#define F64(kind, property, min) refuse_f64(TO(kind, property), nva_##kind##_set_##property, min);
#define STRING(kind, property) refuse_string(TO(kind, property), nva_##kind##_set_##property);
#define LENGTH(kind, property) refuse_length(TO(kind, property), nva_##kind##_set_##property);
#define STRINGS(kind, property) refuse_strings(TO(kind, property), nva_##kind##_set_##property);
#define BYTES(kind, property) refuse_bytes(TO(kind, property), nva_##kind##_set_##property);
#define INSETS(kind, property, min) \
    refuse_insets(TO(kind, property), nva_##kind##_set_##property, min);
#define NODE(kind, property, other) \
    refuse_node(TO(kind, property), nva_##kind##_set_##property, of->nodes[KIND_##other], \
                nva_##kind##_new);
#define ENUM(kind, property, Of) \
    refuse_enum(TO(kind, property), #Of, nva_##kind##_set_##property);
    EVERY_PROPERTY(BOOL, F64, STRING, LENGTH, INSETS, STRINGS, BYTES, NODE, ENUM)
    for (size_t i = 0; i < COUNT(no_codes); i++)
        CHECK_REFUSED(nva_app_has(scene.app, no_codes[i]), NVA_ERROR_VALUE);
    for (size_t i = 0; i < COUNT(codes); i++)
        if (strcmp(codes[i].of, "Capability") != 0)
            CHECK_REFUSED(nva_app_has(scene.app, codes[i].code), NVA_ERROR_VALUE);

    wrong_lists_and_callbacks_are_refused(&scene);
    struct counts counts = {0, 0};
    told = (struct told){0, 0, 0};
    CHECK_REFUSED(nva_app_post(scene.app, NULL, data_new(&counts), data_release),
                  NVA_ERROR_VALUE);
    CHECK(counts.releases == 1 && told.calls == 1);
    CHECK_REFUSED(nva_app_paste_text(scene.app, NULL, data_new(&counts), data_release),
                  NVA_ERROR_VALUE);
    CHECK(counts.releases == 2 && told.calls == 2);
    for (size_t i = 0; i < COUNT(not_utf8); i++)
        CHECK_REFUSED(nva_app_copy_text(scene.app, not_utf8[i], NVA_STRLEN), NVA_ERROR_VALUE);
    CHECK_REFUSED(nva_app_copy_text(scene.app, NULL, 1), NVA_ERROR_VALUE);
    CHECK(nva_app_destroy(scene.app) == NVA_OK);
}

static void no_application_without_a_proper_start(void)
{
    static const char *const no_ids[] = {
        "", "org", "org.", ".org", "org..example", "org.example.1st", "org.example.a b",
        "org.b\303\274cher",
    };
    for (size_t i = 0; i < COUNT(no_ids); i++) {
        CHECK(nva_app_new(NVA_ABI_VERSION, no_ids[i], NVA_STRLEN) == 0);
        CHECK(nva_last_error() == NVA_ERROR_VALUE);
        CHECK_TEXT(nva_last_error_function(), "nva_app_new");
    }
    for (size_t i = 0; i < COUNT(not_utf8); i++)
        CHECK(nva_app_new(NVA_ABI_VERSION, not_utf8[i], NVA_STRLEN) == 0);
    CHECK(nva_app_new(NVA_ABI_VERSION, NULL, NVA_STRLEN) == 0);
    CHECK(nva_app_new(NVA_ABI_VERSION, "org.example\0.Test", 17) == 0);
    CHECK(nva_last_error() == NVA_ERROR_VALUE);

    const uint32_t versions[] = {0, NVA_ABI_VERSION + 1, NVA_ABI_VERSION + (1u << 16), UINT32_MAX};
    for (size_t i = 0; i < COUNT(versions); i++) {
        /* Before anything else is looked at. */
        CHECK(nva_app_new(versions[i], NULL, 1) == 0);
        CHECK(nva_last_error() == NVA_ERROR_VERSION);
    }
}

/* ---- The wrong moment ---- */

struct thread_test {
    const struct scene *scene;
    struct others others;
};

static uint64_t right_handle(const struct thread_test *test, const struct target *target)
{
    const struct scene *scene = test->scene;
    if (target->of == OF_APP)
        return scene->app;
    if (target->of == OF_SIGNAL || target->of == OF_LISTED)
        return test->others.source;
    if (target->of == OF_EFFECT)
        return test->others.effect;
    if (target->of == OF_VALUE)
        return test->others.value;
    if (strcmp(target->name, "nva_node_focus") == 0)
        return scene->nodes[KIND_button];
    return scene->nodes[target->kind == KINDS ? KIND_column : target->kind];
}

static void *call_everything(void *user_data)
{
    const struct thread_test *test = user_data;
    for (size_t i = 0; i < COUNT(targets); i++)
        if (strcmp(targets[i].name, "nva_app_post") != 0 &&
            strcmp(targets[i].name, "nva_app_quit") != 0)
            refuse(&targets[i], "a handle of another thread", right_handle(test, &targets[i]),
                   NVA_ERROR_THREAD, TELLS_NOBODY);
    return NULL;
}

static void another_thread_is_refused(void)
{
    struct scene scene = scene_new();
    CHECK(nva_app_on_error(scene.app, count_error, NULL, NULL) == NVA_OK);
    parent = scene.nodes[KIND_column];
    child = nva_label_new(scene.app);
    below = scene.nodes[KIND_window];
    struct thread_test test = {&scene, others_new(&scene)};
    of = &scene;
    valid_signal = test.others.source;
    char *before = state(&scene);
    pthread_t thread;
    CHECK(pthread_create(&thread, NULL, call_everything, &test) == 0);
    CHECK(pthread_join(thread, NULL) == 0);
    CHECK_TEXT(nva_test_describe(scene.nodes[KIND_window]), before);
    free(before);
    /* None of it has prevented the start. */
    CHECK(nva_node_close(scene.nodes[KIND_window]) == NVA_OK);
    CHECK(nva_app_run(scene.app) == NVA_OK);
}

static void everything_is_refused_after_the_end(void)
{
    struct scene scene = scene_new();
    CHECK(nva_app_on_error(scene.app, count_error, NULL, NULL) == NVA_OK);
    parent = scene.nodes[KIND_column];
    child = nva_label_new(scene.app);
    below = scene.nodes[KIND_window];
    struct thread_test test = {&scene, others_new(&scene)};
    of = &scene;
    valid_signal = test.others.source;
    CHECK(nva_node_close(scene.nodes[KIND_window]) == NVA_OK);
    CHECK(nva_app_run(scene.app) == NVA_OK);
    for (size_t i = 0; i < COUNT(targets); i++)
        refuse(&targets[i], "a handle from before the end", right_handle(&test, &targets[i]),
               NVA_ERROR_ENDED, TELLS_NOBODY);
}

int main(void)
{
    the_handle_0_is_never_told_to_the_application();
    no_function_is_left_out();
    every_wrong_handle_is_refused();
    no_node_takes_what_makes_no_tree();
    every_wrong_value_is_refused();
    no_application_without_a_proper_start();
    another_thread_is_refused();
    everything_is_refused_after_the_end();
    return 0;
}
