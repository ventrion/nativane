/* The addon: one function of Node-API for each shape of a function of the library
   (see calls.h). Each converts its arguments, calls through the pointer of the
   entry that it was made for, and returns the status as a number or the handle as
   a BigInt. Handles have 62 bits, which a number does not hold.

   Nothing that JavaScript passes can end the process: a wrong number of arguments
   or a wrong type throws a TypeError, before the library is called. */
#define NAPI_VERSION 9
#include <node_api.h>

#include <math.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>

#include "calls.h"
#include "loop.h"

#ifdef _MSC_VER
#define NATIVANE_THREAD __declspec(thread)
#else
#define NATIVANE_THREAD _Thread_local
#endif

#define MOST_ARGUMENTS 5

/* The callbacks that the library has and has not released, for the tests. Every
   worker of Node has a thread of its own and loads the addon for itself. */
static NATIVANE_THREAD size_t living;

/* ---- What arrives from JavaScript ----

   Each of these returns false if it has thrown. */

/* Throws a TypeError, unless the call that has failed has thrown already. */
static bool refuse(napi_env env, const char *why)
{
    bool is_pending = false;
    napi_is_exception_pending(env, &is_pending);
    if (!is_pending)
        napi_throw_type_error(env, NULL, why);
    return false;
}

static bool no_memory(napi_env env)
{
    napi_throw_error(env, NULL, "out of memory");
    return false;
}

/* The arguments, of which there have to be `count`, and the entry. */
static bool take(napi_env env, napi_callback_info info, size_t count, napi_value *arguments,
        const nativane_entry **entry)
{
    size_t found = count;
    void *data = NULL;
    if (napi_get_cb_info(env, info, &found, arguments, NULL, &data) != napi_ok)
        return refuse(env, "the arguments cannot be read");
    if (found != count)
        return refuse(env, "wrong number of arguments");
    if (entry != NULL)
        *entry = data;
    return true;
}

static bool to_handle(napi_env env, napi_value value, uint64_t *handle)
{
    bool is_lossless = false;
    if (napi_get_value_bigint_uint64(env, value, handle, &is_lossless) != napi_ok || !is_lossless)
        return refuse(env, "a handle is a BigInt of 64 bits");
    return true;
}

static bool to_bool(napi_env env, napi_value value, bool *result)
{
    if (napi_get_value_bool(env, value, result) != napi_ok)
        return refuse(env, "a boolean is expected");
    return true;
}

static bool to_number(napi_env env, napi_value value, double *result)
{
    if (napi_get_value_double(env, value, result) != napi_ok)
        return refuse(env, "a number is expected");
    return true;
}

/* A whole number from `least` to `most`. */
static bool to_whole(napi_env env, napi_value value, double least, double most, double *result)
{
    if (!to_number(env, value, result))
        return false;
    if (!(*result >= least && *result <= most && floor(*result) == *result))
        return refuse(env, "a whole number in range is expected");
    return true;
}

/* The caller frees `*text`, which also ends with a NUL. */
static bool to_text(napi_env env, napi_value value, char **text, size_t *size)
{
    *text = NULL;
    if (napi_get_value_string_utf8(env, value, NULL, 0, size) != napi_ok)
        return refuse(env, "a string is expected");
    *text = malloc(*size + 1);
    if (*text == NULL)
        return no_memory(env);
    if (napi_get_value_string_utf8(env, value, *text, *size + 1, size) != napi_ok) {
        free(*text);
        *text = NULL;
        return refuse(env, "a string is expected");
    }
    return true;
}

/* The bytes stay where they are, so they are good until JavaScript runs again. */
static bool to_bytes(napi_env env, napi_value value, const void **data, size_t *size)
{
    bool is_array = false;
    napi_typedarray_type type;
    void *bytes = NULL;
    if (napi_is_typedarray(env, value, &is_array) != napi_ok || !is_array
            || napi_get_typedarray_info(env, value, &type, size, &bytes, NULL, NULL) != napi_ok
            || type != napi_uint8_array)
        return refuse(env, "a Uint8Array is expected");
    /* An empty one may have no address. */
    *data = bytes != NULL ? bytes : "";
    return true;
}

static bool to_array(napi_env env, napi_value value, uint32_t *count)
{
    bool is_array = false;
    if (napi_is_array(env, value, &is_array) != napi_ok || !is_array
            || napi_get_array_length(env, value, count) != napi_ok)
        return refuse(env, "an array is expected");
    return true;
}

typedef struct {
    char **texts;
    size_t *sizes;
    uint32_t count;
} text_list;

static void free_texts(text_list *list)
{
    if (list->texts != NULL) {
        for (uint32_t i = 0; i < list->count; i++)
            free(list->texts[i]);
    }
    free(list->texts);
    free(list->sizes);
}

/* The caller calls free_texts if this returns true, and only then. */
static bool to_texts(napi_env env, napi_value value, text_list *list)
{
    *list = (text_list){NULL, NULL, 0};
    if (!to_array(env, value, &list->count))
        return false;
    size_t room = list->count > 0 ? list->count : 1;
    list->texts = calloc(room, sizeof *list->texts);
    list->sizes = calloc(room, sizeof *list->sizes);
    bool is_good = list->texts != NULL && list->sizes != NULL;
    if (!is_good)
        no_memory(env);
    for (uint32_t i = 0; is_good && i < list->count; i++) {
        napi_value element;
        is_good = napi_get_element(env, value, i, &element) == napi_ok
                ? to_text(env, element, &list->texts[i], &list->sizes[i])
                : refuse(env, "an element cannot be read");
    }
    if (!is_good)
        free_texts(list);
    return is_good;
}

/* The caller frees `*signals`. */
static bool to_signals(napi_env env, napi_value value, nva_signal **signals, uint32_t *count)
{
    *signals = NULL;
    if (!to_array(env, value, count))
        return false;
    *signals = calloc(*count > 0 ? *count : 1, sizeof **signals);
    if (*signals == NULL)
        return no_memory(env);
    bool is_good = true;
    for (uint32_t i = 0; is_good && i < *count; i++) {
        napi_value element;
        is_good = napi_get_element(env, value, i, &element) == napi_ok
                ? to_handle(env, element, &(*signals)[i])
                : refuse(env, "an element cannot be read");
    }
    if (!is_good) {
        free(*signals);
        *signals = NULL;
    }
    return is_good;
}

/* ---- What goes back ----

   These return NULL, which is `undefined`, if Node cannot make the value. */

static napi_value from_status(napi_env env, nva_status status)
{
    napi_value result = NULL;
    napi_create_int32(env, status, &result);
    return result;
}

static napi_value from_handle(napi_env env, uint64_t handle)
{
    napi_value result = NULL;
    napi_create_bigint_uint64(env, handle, &result);
    return result;
}

static napi_value from_text(napi_env env, const char *text, size_t size)
{
    napi_value result = NULL;
    napi_create_string_utf8(env, text, size, &result);
    return result;
}

/* ---- Callbacks ---- */

/* The user data of every callback: a function of JavaScript. */
typedef struct {
    napi_env env;
    napi_ref function;
} callback;

/* NULL if it has thrown. What this returns goes to the library, which releases it
   exactly once, also if it refuses the call. */
static callback *keep(napi_env env, napi_value function)
{
    napi_valuetype type;
    if (napi_typeof(env, function, &type) != napi_ok || type != napi_function) {
        refuse(env, "a function is expected");
        return NULL;
    }
    callback *kept = malloc(sizeof *kept);
    if (kept == NULL) {
        no_memory(env);
        return NULL;
    }
    kept->env = env;
    if (napi_create_reference(env, function, 1, &kept->function) != napi_ok) {
        free(kept);
        refuse(env, "the function cannot be kept");
        return NULL;
    }
    living++;
    return kept;
}

static void release(void *user_data)
{
    callback *kept = user_data;
    napi_delete_reference(kept->env, kept->function);
    free(kept);
    living--;
}

/* An exception must not stay pending while the library goes on: it is told that
   the callback has failed. */
static void report(napi_env env)
{
    napi_value exception, text;
    char message[1024] = "";
    size_t size = 0;
    if (napi_get_and_clear_last_exception(env, &exception) != napi_ok)
        return;
    if (napi_coerce_to_string(env, exception, &text) != napi_ok
            || napi_get_value_string_utf8(env, text, message, sizeof message, &size) != napi_ok) {
        /* Its conversion has thrown as well. */
        napi_get_and_clear_last_exception(env, &exception);
        size = 0;
    }
    nva_callback_fail(message, size);
}

/* What a callback has between `enter` and `leave`. The function may be released
   while it runs, so nothing is read from the user data after `call`. */
typedef struct {
    napi_env env;
    napi_handle_scope scope;
    napi_value function;
} running;

static bool enter(void *user_data, running *now)
{
    callback *kept = user_data;
    now->env = kept->env;
    if (napi_open_handle_scope(now->env, &now->scope) != napi_ok)
        return false;
    if (napi_get_reference_value(now->env, kept->function, &now->function) != napi_ok) {
        napi_close_handle_scope(now->env, now->scope);
        return false;
    }
    return true;
}

static void call(running *now, size_t count, const napi_value *arguments)
{
    napi_value global, result;
    if (napi_get_global(now->env, &global) == napi_ok
            && napi_call_function(now->env, global, now->function, count, arguments, &result)
                    == napi_pending_exception)
        report(now->env);
}

static void leave(running *now)
{
    napi_close_handle_scope(now->env, now->scope);
}

static void react(running *now, size_t count, const napi_value *arguments)
{
    napi_value global, result;
    if (napi_get_global(now->env, &global) == napi_ok
            && napi_make_callback(now->env, NULL, global, now->function, count, arguments, &result)
                    == napi_pending_exception)
        report(now->env);
}

static void on_task(void *user_data)
{
    running now;
    if (!enter(user_data, &now))
        return;
    react(&now, 0, NULL);
    leave(&now);
}

static void on_value(void *user_data, nva_value out)
{
    running now;
    if (!enter(user_data, &now))
        return;
    napi_value argument = from_handle(now.env, out);
    call(&now, 1, &argument);
    leave(&now);
}

static void on_event(void *user_data, nva_node node)
{
    (void)node;
    on_task(user_data);
}

static void on_bool_event(void *user_data, nva_node node, nva_bool value)
{
    (void)node;
    running now;
    napi_value argument;
    if (!enter(user_data, &now))
        return;
    if (napi_get_boolean(now.env, value != 0, &argument) == napi_ok)
        call(&now, 1, &argument);
    leave(&now);
}

static void on_f64_event(void *user_data, nva_node node, double value)
{
    (void)node;
    running now;
    napi_value argument;
    if (!enter(user_data, &now))
        return;
    if (napi_create_double(now.env, value, &argument) == napi_ok)
        call(&now, 1, &argument);
    leave(&now);
}

static void on_string_event(void *user_data, nva_node node, const char *text, size_t size)
{
    (void)node;
    running now;
    if (!enter(user_data, &now))
        return;
    napi_value argument = from_text(now.env, text, size);
    if (argument != NULL)
        call(&now, 1, &argument);
    leave(&now);
}

static void on_strings_event(void *user_data, nva_node node, const char *const *texts,
        const size_t *sizes, size_t count)
{
    (void)node;
    running now;
    napi_value array;
    if (!enter(user_data, &now))
        return;
    bool is_good = napi_create_array_with_length(now.env, count, &array) == napi_ok;
    for (size_t i = 0; is_good && i < count; i++) {
        napi_value element = from_text(now.env, texts[i], sizes[i]);
        is_good = napi_set_element(now.env, array, (uint32_t)i, element) == napi_ok;
    }
    if (is_good)
        call(&now, 1, &array);
    leave(&now);
}

/* ---- One function for each shape ---- */

#define SHAPE(name) static napi_value name(napi_env env, napi_callback_info info)

/* Declares `arguments` and `entry`, and `handle`, which is the first argument. */
#define TAKE(count)                                                            \
    napi_value arguments[MOST_ARGUMENTS];                                      \
    const nativane_entry *entry = NULL;                                        \
    uint64_t handle = 0;                                                       \
    if (!take(env, info, count, arguments, &entry)                             \
            || !to_handle(env, arguments[0], &handle))                         \
        return NULL

SHAPE(make)
{
    TAKE(1);
    return from_handle(env, entry->function.make_(handle));
}

SHAPE(node)
{
    TAKE(1);
    return from_status(env, entry->function.node_(handle));
}

SHAPE(boolean)
{
    TAKE(2);
    bool value = false;
    if (!to_bool(env, arguments[1], &value))
        return NULL;
    return from_status(env, entry->function.bool_(handle, value));
}

SHAPE(number)
{
    TAKE(2);
    double value = 0;
    if (!to_number(env, arguments[1], &value))
        return NULL;
    return from_status(env, entry->function.number_(handle, value));
}

SHAPE(insets)
{
    TAKE(5);
    double sides[4] = {0};
    for (int i = 0; i < 4; i++) {
        if (!to_number(env, arguments[i + 1], &sides[i]))
            return NULL;
    }
    return from_status(env,
            entry->function.insets_(handle, sides[0], sides[1], sides[2], sides[3]));
}

SHAPE(enumeration)
{
    TAKE(2);
    double code = 0;
    if (!to_whole(env, arguments[1], INT32_MIN, INT32_MAX, &code))
        return NULL;
    return from_status(env, entry->function.enum_(handle, (int32_t)code));
}

SHAPE(text)
{
    TAKE(2);
    char *value;
    size_t size = 0;
    if (!to_text(env, arguments[1], &value, &size))
        return NULL;
    nva_status status = entry->function.text_(handle, value, size);
    free(value);
    return from_status(env, status);
}

SHAPE(bytes)
{
    TAKE(2);
    const void *data = NULL;
    size_t size = 0;
    if (!to_bytes(env, arguments[1], &data, &size))
        return NULL;
    return from_status(env, entry->function.bytes_(handle, data, size));
}

SHAPE(other)
{
    TAKE(2);
    uint64_t second = 0;
    if (!to_handle(env, arguments[1], &second))
        return NULL;
    return from_status(env, entry->function.other_(handle, second));
}

SHAPE(insert)
{
    TAKE(3);
    uint64_t child = 0;
    double index = 0;
    /* The largest whole number that a number of JavaScript tells from the next. */
    if (!to_handle(env, arguments[1], &child)
            || !to_whole(env, arguments[2], 0, 9007199254740991.0, &index))
        return NULL;
    size_t place = index < (double)SIZE_MAX ? (size_t)index : SIZE_MAX;
    return from_status(env, entry->function.insert_(handle, child, place));
}

SHAPE(strings)
{
    TAKE(2);
    text_list list;
    if (!to_texts(env, arguments[1], &list))
        return NULL;
    nva_status status = entry->function.strings_(handle, (const char *const *)list.texts,
            list.sizes, list.count);
    free_texts(&list);
    return from_status(env, status);
}

SHAPE(bind)
{
    TAKE(3);
    nva_signal *signals;
    uint32_t count = 0;
    if (!to_signals(env, arguments[1], &signals, &count))
        return NULL;
    callback *kept = keep(env, arguments[2]);
    if (kept == NULL) {
        free(signals);
        return NULL;
    }
    nva_status status = entry->function.bind_(handle, signals, count, on_value, kept, release);
    free(signals);
    return from_status(env, status);
}

/* The shapes of the events differ in the function that the library calls. */
#define EVENT_SHAPE(name, member, trampoline)                                  \
    SHAPE(name)                                                                \
    {                                                                          \
        TAKE(2);                                                               \
        callback *kept = keep(env, arguments[1]);                              \
        if (kept == NULL)                                                      \
            return NULL;                                                       \
        return from_status(env,                                                \
                entry->function.member(handle, trampoline, kept, release));    \
    }

EVENT_SHAPE(event, event_, on_event)
EVENT_SHAPE(bool_event, bool_event_, on_bool_event)
EVENT_SHAPE(f64_event, f64_event_, on_f64_event)
EVENT_SHAPE(string_event, string_event_, on_string_event)
EVENT_SHAPE(strings_event, strings_event_, on_strings_event)

static const napi_callback shapes[NATIVANE_SHAPE_COUNT] = {
    [NATIVANE_MAKE] = make,
    [NATIVANE_NODE] = node,
    [NATIVANE_BOOL] = boolean,
    [NATIVANE_NUMBER] = number,
    [NATIVANE_INSETS] = insets,
    [NATIVANE_ENUM] = enumeration,
    [NATIVANE_TEXT] = text,
    [NATIVANE_BYTES] = bytes,
    [NATIVANE_OTHER] = other,
    [NATIVANE_INSERT] = insert,
    [NATIVANE_STRINGS] = strings,
    [NATIVANE_BIND] = bind,
    [NATIVANE_EVENT] = event,
    [NATIVANE_BOOL_EVENT] = bool_event,
    [NATIVANE_F64_EVENT] = f64_event,
    [NATIVANE_STRING_EVENT] = string_event,
    [NATIVANE_STRINGS_EVENT] = strings_event,
};

/* ---- What is no function of the table ---- */

/* appNew(id): the handle, which is 0 if it fails. */
static napi_value app_new(napi_env env, napi_callback_info info)
{
    napi_value argument;
    char *id;
    size_t size = 0;
    if (!take(env, info, 1, &argument, NULL) || !to_text(env, argument, &id, &size))
        return NULL;
    nva_app app = nva_app_new(NVA_ABI_VERSION, id, size);
    free(id);
    return from_handle(env, app);
}

/* lastError(): what was wrong with the last call that has failed. */
static napi_value last_error(napi_env env, napi_callback_info info)
{
    (void)info;
    return from_text(env, nva_last_error_message(), NAPI_AUTO_LENGTH);
}

/* callbacks(): how many functions the library holds. */
static napi_value callbacks(napi_env env, napi_callback_info info)
{
    (void)info;
    napi_value result = NULL;
    napi_create_double(env, (double)living, &result);
    return result;
}

#ifdef NATIVANE_TEST_SUPPORT
/* For the tests of the binding, against a library with the feature `test-support`.
   The run blocks the thread of Node, and what is posted runs within it. */

nva_status nva_test_perform(nva_node node, const char *action);
const char *nva_test_property(nva_node node, const char *name);

static napi_value test_run(napi_env env, napi_callback_info info)
{
    napi_value argument;
    uint64_t app = 0;
    if (!take(env, info, 1, &argument, NULL) || !to_handle(env, argument, &app))
        return NULL;
    return from_status(env, nva_app_run(app));
}

static napi_value test_post(napi_env env, napi_callback_info info)
{
    napi_value arguments[2];
    uint64_t app = 0;
    if (!take(env, info, 2, arguments, NULL) || !to_handle(env, arguments[0], &app))
        return NULL;
    callback *kept = keep(env, arguments[1]);
    if (kept == NULL)
        return NULL;
    return from_status(env, nva_app_post(app, on_task, kept, release));
}

static napi_value test_quit(napi_env env, napi_callback_info info)
{
    napi_value argument;
    uint64_t app = 0;
    if (!take(env, info, 1, &argument, NULL) || !to_handle(env, argument, &app))
        return NULL;
    return from_status(env, nva_app_quit(app));
}

static napi_value test_perform(napi_env env, napi_callback_info info)
{
    napi_value arguments[2];
    uint64_t target = 0;
    char *action;
    size_t size = 0;
    if (!take(env, info, 2, arguments, NULL) || !to_handle(env, arguments[0], &target)
            || !to_text(env, arguments[1], &action, &size))
        return NULL;
    nva_status status = nva_test_perform(target, action);
    free(action);
    return from_status(env, status);
}

static napi_value test_property(napi_env env, napi_callback_info info)
{
    napi_value arguments[2];
    uint64_t target = 0;
    char *name;
    size_t size = 0;
    if (!take(env, info, 2, arguments, NULL) || !to_handle(env, arguments[0], &target)
            || !to_text(env, arguments[1], &name, &size))
        return NULL;
    const char *value = nva_test_property(target, name);
    free(name);
    return from_text(env, value != NULL ? value : "", NAPI_AUTO_LENGTH);
}
#endif

static bool add(napi_env env, napi_value exports, const char *name, napi_callback function,
        const void *data)
{
    napi_value value;
    return napi_create_function(env, name, NAPI_AUTO_LENGTH, function, (void *)data, &value)
            == napi_ok
            && napi_set_named_property(env, exports, name, value) == napi_ok;
}

NAPI_MODULE_INIT()
{
    bool is_good = add(env, exports, "appNew", app_new, NULL)
            && add(env, exports, "lastError", last_error, NULL)
            && add(env, exports, "callbacks", callbacks, NULL)
            && nativane_add_loop(env, exports);
#ifdef NATIVANE_TEST_SUPPORT
    is_good = is_good && add(env, exports, "testRun", test_run, NULL)
            && add(env, exports, "testPost", test_post, NULL)
            && add(env, exports, "testQuit", test_quit, NULL)
            && add(env, exports, "testPerform", test_perform, NULL)
            && add(env, exports, "testProperty", test_property, NULL);
#endif
    for (size_t i = 0; is_good && i < nativane_entry_count; i++) {
        const nativane_entry *entry = &nativane_entries[i];
        is_good = add(env, exports, entry->name, shapes[entry->shape], entry);
    }
    if (!is_good)
        refuse(env, "the addon of Nativane cannot be loaded");
    return exports;
}
