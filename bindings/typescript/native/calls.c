/* The addon: one function of Node-API for each shape of a function of the library
   (see calls.h). Each converts its arguments, calls through the pointer of the
   entry that it was made for, and returns the status as a number or the handle as
   a BigInt. Handles have 62 bits, which a number does not hold.

   Nothing that JavaScript passes can end the process: a wrong number of arguments
   or a wrong type throws a TypeError, before the library is called. */
#ifdef __linux__
/* For `dladdr` and `pthread_getattr_np`. */
#define _GNU_SOURCE
#endif
#define NAPI_VERSION 9
#include <node_api.h>

#include <math.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
/* Without it come the headers of RPC, which have a type `boolean`. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
/* For `_AddressOfReturnAddress`. */
#include <intrin.h>
#else
#include <dlfcn.h>
#include <pthread.h>
#endif

#include "calls.h"
#include "loop.h"

#define MOST_ARGUMENTS 7

/* ---- One environment of Node ----

   Every worker has an environment of its own, on a thread of its own, and loads the
   addon for itself. So there is no variable here that all of them would share. */

struct callback;

typedef struct {
    napi_env env;
    /* Node has taken the environment down, and its references with it. The library
       may still have callbacks then, which it gives up later. */
    bool is_gone;
    /* The callbacks that the library has and has not released. */
    size_t living;
    /* The stack of the thread, from its lowest address to the one behind it. Both are NULL if
       the system does not tell. */
    const char *low, *high;
    /* What waits until the library calls on that stack again, the oldest first. */
    struct callback *late;
#ifdef NATIVANE_TEST_SUPPORT
    /* Stands for a text that is too long for Node. */
    bool has_no_room;
    /* Of testDestroyAtEnd. */
    nva_app at_end;
#endif
} environment;

static environment *environment_of(napi_env env)
{
    void *data = NULL;
    napi_get_instance_data(env, &data);
    return data;
}

static void free_if_unused(environment *of)
{
    if (of->is_gone && of->living == 0)
        free(of);
}

static void find_stack(environment *of)
{
#ifdef _WIN32
    ULONG_PTR low, high;
    GetCurrentThreadStackLimits(&low, &high);
    of->low = (const char *)low;
    of->high = (const char *)high;
#elif defined(__APPLE__)
    pthread_t thread = pthread_self();
    of->high = pthread_get_stackaddr_np(thread);
    of->low = of->high - pthread_get_stacksize_np(thread);
#elif defined(__linux__)
    pthread_attr_t attributes;
    void *low = NULL;
    size_t size = 0;
    if (pthread_getattr_np(pthread_self(), &attributes) != 0)
        return;
    if (pthread_attr_getstack(&attributes, &low, &size) == 0) {
        of->low = low;
        of->high = of->low + size;
    }
    pthread_attr_destroy(&attributes);
#endif
}

/* Whether this runs on another stack than that of the thread. A package such as koffi gives C
   one of its own, and there V8 runs no JavaScript: it takes the stack for full. The library
   calls something there if C runs a loop of the platform, as a modal dialog does. */
static bool is_elsewhere(const environment *of)
{
#ifdef _MSC_VER
    const char *here = _AddressOfReturnAddress();
#else
    const char *here = __builtin_frame_address(0);
#endif
    return of->low != NULL && (here < of->low || here >= of->high);
}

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

/* A number of things, or the place of one. */
static bool to_size(napi_env env, napi_value value, size_t *result)
{
    /* The largest whole number that a number of JavaScript tells from the next. */
    double number = 0;
    if (!to_whole(env, value, 0, 9007199254740991.0, &number))
        return false;
    *result = number < (double)SIZE_MAX ? (size_t)number : SIZE_MAX;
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

static bool is_function(napi_env env, napi_value value)
{
    napi_valuetype type;
    if (napi_typeof(env, value, &type) != napi_ok || type != napi_function)
        return refuse(env, "a function is expected");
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

static napi_value from_number(napi_env env, double number)
{
    napi_value result = NULL;
    napi_create_double(env, number, &result);
    return result;
}

/* A text for people, which is short. */
static napi_value from_message(napi_env env, const char *message)
{
    napi_value result = NULL;
    napi_create_string_utf8(env, message, NAPI_AUTO_LENGTH, &result);
    return result;
}

/* There is a limit to the length of a text in JavaScript, which is half a gigabyte. */
static napi_value from_text(napi_env env, const char *text, size_t size)
{
    napi_value result = NULL;
#ifdef NATIVANE_TEST_SUPPORT
    if (environment_of(env)->has_no_room)
        return NULL;
#endif
    if (napi_create_string_utf8(env, text, size, &result) != napi_ok) {
        /* V8 throws for one that is too long, and nobody here is to get that. */
        napi_value exception;
        napi_get_and_clear_last_exception(env, &exception);
        return NULL;
    }
    return result;
}

static napi_value from_texts(napi_env env, const char *const *texts, const size_t *sizes,
        size_t count)
{
    napi_value array = NULL;
    if (count > UINT32_MAX || napi_create_array_with_length(env, count, &array) != napi_ok)
        return NULL;
    for (size_t i = 0; i < count; i++) {
        /* There may be as many as a Table has records. */
        napi_handle_scope scope;
        if (napi_open_handle_scope(env, &scope) != napi_ok)
            return NULL;
        napi_value element = from_text(env, texts[i], sizes[i]);
        bool is_good = element != NULL
                && napi_set_element(env, array, (uint32_t)i, element) == napi_ok;
        napi_close_handle_scope(env, scope);
        if (!is_good)
            return NULL;
    }
    return array;
}

/* ---- Callbacks ---- */

#define MOST_FUNCTIONS 4
/* Of the callback for errors: what is told after the library has called on another stack. */
#define LOST 2

/* The user data of every callback: a function of JavaScript, or those for the
   records of a Table or a List. */
typedef struct callback {
    environment *of;
    napi_ref functions[MOST_FUNCTIONS];
    /* Which of them is told that the library has released this, or -1. */
    int released;
    /* Whether it is in the list of what waits, and why: the library has released it, or, if it
       is that for errors, has told of one. */
    bool is_late, is_released, has_lost;
    struct callback *next;
} callback;

/* Runs before Node deletes the references. */
static void take_down(void *data)
{
    environment *of = data;
    of->is_gone = true;
    while (of->late != NULL) {
        callback *kept = of->late;
        of->late = kept->next;
        kept->is_late = false;
        if (kept->is_released) {
            of->living--;
            free(kept);
        }
    }
    free_if_unused(of);
}

static void put_off(callback *kept)
{
    if (kept->is_late)
        return;
    callback **place = &kept->of->late;
    while (*place != NULL)
        place = &(*place)->next;
    kept->is_late = true;
    kept->next = NULL;
    *place = kept;
}

static void forget(callback *kept)
{
    for (int i = 0; i < MOST_FUNCTIONS; i++) {
        if (kept->functions[i] != NULL)
            napi_delete_reference(kept->of->env, kept->functions[i]);
    }
    free(kept);
}

/* NULL if it has thrown. What this returns goes to the library, which releases it
   exactly once, also if it refuses the call. */
static callback *keep(napi_env env, size_t count, const napi_value *functions)
{
    callback *kept = calloc(1, sizeof *kept);
    if (kept == NULL) {
        no_memory(env);
        return NULL;
    }
    kept->of = environment_of(env);
    kept->released = -1;
    for (size_t i = 0; i < count; i++) {
        if (!is_function(env, functions[i])) {
            forget(kept);
            return NULL;
        }
        if (napi_create_reference(env, functions[i], 1, &kept->functions[i]) != napi_ok) {
            refuse(env, "the function cannot be kept");
            forget(kept);
            return NULL;
        }
    }
    kept->of->living++;
    return kept;
}

/* The callback that runs has failed, and the library tells the application. */
static void fail(const char *why)
{
    nva_callback_fail(why, NVA_STRLEN);
}

/* An exception must not stay pending while the library goes on: it is told that
   the callback has failed. What the library calls are functions of the binding, which
   throw nothing but an Error. Without one Node is about to end this thread, and runs no
   JavaScript any more that could be told of something. */
static void report(napi_env env)
{
    napi_value exception, text;
    char message[1024] = "";
    size_t size = 0;
    bool is_error = false;
    if (napi_get_and_clear_last_exception(env, &exception) != napi_ok
            || napi_is_error(env, exception, &is_error) != napi_ok || !is_error)
        return;
    if (napi_coerce_to_string(env, exception, &text) != napi_ok
            || napi_get_value_string_utf8(env, text, message, sizeof message, &size) != napi_ok) {
        /* Its conversion has thrown as well. */
        napi_get_and_clear_last_exception(env, &exception);
        size = 0;
    }
    nva_callback_fail(message, size);
}

/* What a callback has between `enter` and `leave`. The user data may be released
   while the function runs, so nothing is read from it after that has begun. */
typedef struct {
    napi_env env;
    napi_handle_scope scope;
    napi_value function;
} running;

/* `which` of the functions is to be called. */
static bool enter(void *user_data, int which, running *now)
{
    callback *kept = user_data;
    if (kept->of->is_gone)
        return false;
    if (is_elsewhere(kept->of)) {
        /* Seen only if the interface has not been shown yet. Else see `lost`. */
        fail("JavaScript cannot run, as a function that was called with a package such as koffi "
             "runs a loop of the platform");
        return false;
    }
    now->env = kept->of->env;
    if (napi_open_handle_scope(now->env, &now->scope) != napi_ok)
        return false;
    if (napi_get_reference_value(now->env, kept->functions[which], &now->function) != napi_ok
            || now->function == NULL) {
        napi_close_handle_scope(now->env, now->scope);
        return false;
    }
    return true;
}

static void leave(running *now)
{
    napi_close_handle_scope(now->env, now->scope);
}

/* Calls a function that computes. Nothing else of the application runs before this
   returns. NULL if the function has failed. */
static napi_value compute(running *now, size_t count, const napi_value *arguments)
{
    napi_value global, result = NULL;
    if (napi_get_global(now->env, &global) != napi_ok)
        return NULL;
    napi_status status =
            napi_call_function(now->env, global, now->function, count, arguments, &result);
    if (status == napi_pending_exception)
        report(now->env);
    return status == napi_ok ? result : NULL;
}

/* Calls a function with which the application reacts to something. If nothing of
   JavaScript is under way, Node then goes on with what was waiting for a promise. */
static void react(running *now, size_t count, const napi_value *arguments)
{
    napi_value global, result;
    if (napi_get_global(now->env, &global) == napi_ok
            && napi_make_callback(now->env, NULL, global, now->function, count, arguments, &result)
                    == napi_pending_exception)
        report(now->env);
    nativane_has_reacted();
}

/* The same for a handler that gets one value, which is NULL if Node cannot make it. */
static void react_to(running *now, napi_value argument)
{
    if (argument != NULL)
        react(now, 1, &argument);
    else
        fail("Node cannot hold the value of the event, as it is too long");
}

/* Exactly once, at the latest when the application ends, or after that with the thread. */
static void release(void *user_data)
{
    callback *kept = user_data;
    environment *of = kept->of;
    running now;
    if (!of->is_gone && is_elsewhere(of)) {
        kept->is_released = true;
        put_off(kept);
        return;
    }
    if (kept->is_late) {
        callback **place = &of->late;
        while (*place != kept)
            place = &(*place)->next;
        *place = kept->next;
    }
    if (kept->released >= 0 && enter(kept, kept->released, &now)) {
        /* It only takes note, and fails if Node is about to end a worker. */
        napi_value global, result, exception;
        if (napi_get_global(now.env, &global) == napi_ok
                && napi_call_function(now.env, global, now.function, 0, NULL, &result) != napi_ok)
            napi_get_and_clear_last_exception(now.env, &exception);
        leave(&now);
    }
    of->living--;
    if (of->is_gone) {
        free(kept);
        free_if_unused(of);
    } else {
        forget(kept);
    }
}

/* See loop.h. */
void nativane_catch_up(napi_env env)
{
    environment *of = environment_of(env);
    while (of != NULL && of->late != NULL && !is_elsewhere(of)) {
        callback *kept = of->late;
        /* Read before, as the function may end what this belongs to. */
        bool is_released = kept->is_released, has_lost = kept->has_lost;
        of->late = kept->next;
        kept->is_late = kept->is_released = kept->has_lost = false;
        running now;
        if (has_lost && enter(kept, LOST, &now)) {
            react(&now, 0, NULL);
            leave(&now);
        }
        if (is_released)
            release(kept);
    }
}

static void on_task(void *user_data)
{
    running now;
    if (!enter(user_data, 0, &now))
        return;
    react(&now, 0, NULL);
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
    napi_value argument = NULL;
    if (!enter(user_data, 0, &now))
        return;
    napi_get_boolean(now.env, value != 0, &argument);
    react_to(&now, argument);
    leave(&now);
}

static void on_f64_event(void *user_data, nva_node node, double value)
{
    (void)node;
    running now;
    if (!enter(user_data, 0, &now))
        return;
    react_to(&now, from_number(now.env, value));
    leave(&now);
}

static void on_text(void *user_data, const char *text, size_t size)
{
    running now;
    if (!enter(user_data, 0, &now))
        return;
    react_to(&now, from_text(now.env, text, size));
    leave(&now);
}

static void on_string_event(void *user_data, nva_node node, const char *text, size_t size)
{
    (void)node;
    on_text(user_data, text, size);
}

static void on_strings_event(void *user_data, nva_node node, const char *const *texts,
        const size_t *sizes, size_t count)
{
    (void)node;
    running now;
    if (!enter(user_data, 0, &now))
        return;
    react_to(&now, from_texts(now.env, texts, sizes, count));
    leave(&now);
}

/* Passes the value of a bound property, or the parts of a widget. */
static void on_value(void *user_data, nva_value out)
{
    running now;
    if (!enter(user_data, 0, &now))
        return;
    napi_value argument = from_handle(now.env, out);
    compute(&now, 1, &argument);
    leave(&now);
}

static nva_bool on_recompute(void *user_data)
{
    running now;
    bool has_changed = false;
    if (!enter(user_data, 0, &now))
        return 0;
    napi_value result = compute(&now, 0, NULL);
    if (result != NULL)
        napi_get_value_bool(now.env, result, &has_changed);
    leave(&now);
    return has_changed;
}

/* The functions for records: what makes the rows, the keys, and where some keys are. */
enum { ROWS, KEYS, FIND, RELEASED };

static void on_cells(void *user_data, size_t first, size_t count, size_t columns, nva_value out)
{
    running now;
    if (!enter(user_data, ROWS, &now))
        return;
    napi_value arguments[] = {from_number(now.env, (double)first),
            from_number(now.env, (double)count), from_number(now.env, (double)columns),
            from_handle(now.env, out)};
    compute(&now, 4, arguments);
    leave(&now);
}

static void on_row(void *user_data, size_t index, nva_signal record, nva_node parent)
{
    running now;
    if (!enter(user_data, ROWS, &now))
        return;
    napi_value arguments[] = {from_number(now.env, (double)index), from_handle(now.env, record),
            from_handle(now.env, parent)};
    compute(&now, 3, arguments);
    leave(&now);
}

static void on_keys(void *user_data, size_t first, size_t count, nva_value out)
{
    running now;
    if (!enter(user_data, KEYS, &now))
        return;
    napi_value arguments[] = {from_number(now.env, (double)first),
            from_number(now.env, (double)count), from_handle(now.env, out)};
    compute(&now, 3, arguments);
    leave(&now);
}

/* The function returns the places, with -1 for a key that no record has. */
static void on_find(void *user_data, const char *const *keys, const size_t *sizes, size_t count,
        int64_t *places)
{
    running now;
    if (!enter(user_data, FIND, &now))
        return;
    napi_value array = from_texts(now.env, keys, sizes, count);
    if (array == NULL) {
        fail("Node cannot hold the keys, as they are too long");
    } else {
        napi_value found = compute(&now, 1, &array);
        for (size_t i = 0; found != NULL && i < count; i++) {
            napi_handle_scope scope;
            if (napi_open_handle_scope(now.env, &scope) != napi_ok)
                break;
            napi_value place;
            int64_t number;
            if (napi_get_element(now.env, found, (uint32_t)i, &place) == napi_ok
                    && napi_get_value_int64(now.env, place, &number) == napi_ok)
                places[i] = number;
            napi_close_handle_scope(now.env, scope);
        }
    }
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
    size_t place = 0;
    if (!to_handle(env, arguments[1], &child) || !to_size(env, arguments[2], &place))
        return NULL;
    return from_status(env, entry->function.insert_(handle, child, place));
}

SHAPE(count)
{
    TAKE(2);
    size_t number = 0;
    if (!to_size(env, arguments[1], &number))
        return NULL;
    return from_status(env, entry->function.count_(handle, number));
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

/* What follows signals: a derived signal, an effect or a bound property. */
static napi_value follow(napi_env env, const nativane_entry *entry, const napi_value *arguments,
        uint64_t handle)
{
    nva_signal *signals;
    uint32_t count = 0;
    if (!to_signals(env, arguments[1], &signals, &count))
        return NULL;
    callback *kept = keep(env, 1, &arguments[2]);
    if (kept == NULL) {
        free(signals);
        return NULL;
    }
    napi_value result = NULL;
    switch (entry->shape) {
    case NATIVANE_DERIVED:
        result = from_handle(env, entry->function.derived_(handle, signals, count, on_recompute,
                                          kept, release));
        break;
    case NATIVANE_EFFECT:
        result = from_handle(env,
                entry->function.effect_(handle, signals, count, on_task, kept, release));
        break;
    default:
        result = from_status(env,
                entry->function.bind_(handle, signals, count, on_value, kept, release));
        break;
    }
    free(signals);
    return result;
}

SHAPE(signals)
{
    TAKE(3);
    return follow(env, entry, arguments, handle);
}

/* The shapes of the events differ in the function that the library calls. */
#define EVENT_SHAPE(name, member, trampoline)                                  \
    SHAPE(name)                                                                \
    {                                                                          \
        TAKE(2);                                                               \
        callback *kept = keep(env, 1, &arguments[1]);                          \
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
EVENT_SHAPE(task, task_, on_task)
EVENT_SHAPE(paste, paste_, on_text)
EVENT_SHAPE(parts, parts_, on_value)

/* The records of a Table and of a List differ in the function that makes the rows. */
#define RECORDS_SHAPE(name, member, trampoline)                                \
    SHAPE(name)                                                                \
    {                                                                          \
        TAKE(6);                                                               \
        size_t count = 0;                                                      \
        if (!to_size(env, arguments[1], &count))                               \
            return NULL;                                                       \
        callback *kept = keep(env, 4, &arguments[2]);                          \
        if (kept == NULL)                                                      \
            return NULL;                                                       \
        kept->released = RELEASED;                                             \
        return from_status(env,                                                \
                entry->function.member(                                        \
                        handle, count, trampoline, on_keys, on_find, kept, release)); \
    }

RECORDS_SHAPE(cells, cells_, on_cells)
RECORDS_SHAPE(rows, rows_, on_row)

SHAPE(part)
{
    TAKE(7);
    char *name = NULL, *shown = NULL;
    size_t name_size = 0, shown_size = 0;
    double frame[4] = {0};
    for (int i = 0; i < 4; i++) {
        if (!to_number(env, arguments[i + 3], &frame[i]))
            return NULL;
    }
    napi_value result = NULL;
    if (to_text(env, arguments[1], &name, &name_size)
            && to_text(env, arguments[2], &shown, &shown_size))
        result = from_status(env,
                entry->function.part_(handle, name, name_size, shown, shown_size, frame[0],
                        frame[1], frame[2], frame[3]));
    free(name);
    free(shown);
    return result;
}

static const napi_callback shapes[NATIVANE_SHAPE_COUNT] = {
    [NATIVANE_MAKE] = make,
    [NATIVANE_DERIVED] = signals,
    [NATIVANE_NODE] = node,
    [NATIVANE_BOOL] = boolean,
    [NATIVANE_NUMBER] = number,
    [NATIVANE_INSETS] = insets,
    [NATIVANE_ENUM] = enumeration,
    [NATIVANE_TEXT] = text,
    [NATIVANE_BYTES] = bytes,
    [NATIVANE_OTHER] = other,
    [NATIVANE_INSERT] = insert,
    [NATIVANE_COUNT] = count,
    [NATIVANE_STRINGS] = strings,
    [NATIVANE_BIND] = signals,
    [NATIVANE_EVENT] = event,
    [NATIVANE_BOOL_EVENT] = bool_event,
    [NATIVANE_F64_EVENT] = f64_event,
    [NATIVANE_STRING_EVENT] = string_event,
    [NATIVANE_STRINGS_EVENT] = strings_event,
    [NATIVANE_TASK] = task,
    [NATIVANE_PASTE] = paste,
    [NATIVANE_EFFECT] = signals,
    [NATIVANE_CELLS] = cells,
    [NATIVANE_ROWS] = rows,
    [NATIVANE_PARTS] = parts,
    [NATIVANE_PART] = part,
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

/* appOnError(app, handler, ended, lost): the handler gets the status of each error and
   whether the call that has failed returns it as well. It runs while the library is at
   work, so it only takes note. `ended` runs when the library has released all else of
   the application, and `lost` once after the library has called where no JavaScript can
   run. */
static void on_error(void *user_data, nva_status status, nva_bool is_returned)
{
    callback *kept = user_data;
    running now;
    napi_value returned = NULL;
    if (!kept->of->is_gone && is_elsewhere(kept->of)) {
        kept->has_lost = true;
        put_off(kept);
        return;
    }
    if (!enter(user_data, 0, &now))
        return;
    if (napi_get_boolean(now.env, is_returned != 0, &returned) == napi_ok) {
        napi_value arguments[] = {from_status(now.env, status), returned};
        compute(&now, 2, arguments);
    }
    leave(&now);
}

static napi_value app_on_error(napi_env env, napi_callback_info info)
{
    napi_value arguments[4];
    uint64_t app = 0;
    if (!take(env, info, 4, arguments, NULL) || !to_handle(env, arguments[0], &app))
        return NULL;
    callback *kept = keep(env, 3, &arguments[1]);
    if (kept == NULL)
        return NULL;
    kept->released = 1;
    return from_status(env, nva_app_on_error(app, on_error, kept, release));
}

/* What an effect that only stands for the life of a node runs. */
static void on_nothing(void *user_data)
{
    (void)user_data;
}

/* nodeOnEnd(node, ended): `ended` runs once the node is gone, which the library tells by
   releasing what an effect of it was given. 0 if the library refuses the effect, and has
   run it then. */
static napi_value node_on_end(napi_env env, napi_callback_info info)
{
    napi_value arguments[2];
    uint64_t node = 0;
    if (!take(env, info, 2, arguments, NULL) || !to_handle(env, arguments[0], &node))
        return NULL;
    callback *kept = keep(env, 1, &arguments[1]);
    if (kept == NULL)
        return NULL;
    kept->released = 0;
    return from_handle(env, nva_effect_new(node, NULL, 0, on_nothing, kept, release));
}

/* nodeComputedSize(node): the width and the height that the layout has given the node, or
   undefined if it is gone. */
static napi_value node_computed_size(napi_env env, napi_callback_info info)
{
    napi_value argument, size, width, height;
    uint64_t node = 0;
    if (!take(env, info, 1, &argument, NULL) || !to_handle(env, argument, &node))
        return NULL;
    double sides[2] = {0, 0};
    if (nva_node_computed_size(node, &sides[0], &sides[1]) != NVA_OK)
        return NULL;
    if (napi_create_array_with_length(env, 2, &size) != napi_ok
            || napi_create_double(env, sides[0], &width) != napi_ok
            || napi_create_double(env, sides[1], &height) != napi_ok
            || napi_set_element(env, size, 0, width) != napi_ok
            || napi_set_element(env, size, 1, height) != napi_ok)
        return NULL;
    return size;
}

/* react(function): calls a function of the application that reacts to something, such
   as its handler for errors, as the library calls its other handlers. */
static napi_value call_to_react(napi_env env, napi_callback_info info)
{
    napi_value function, global, result = NULL;
    if (!take(env, info, 1, &function, NULL) || !is_function(env, function)
            || napi_get_global(env, &global) != napi_ok)
        return NULL;
    /* An exception goes on to the caller. */
    napi_make_callback(env, NULL, global, function, 0, NULL, &result);
    nativane_has_reacted();
    return result;
}

/* lastStatus(), lastError() and lastFunction() tell of the last call that has failed:
   its status, what was wrong, and its name in the library. */
static napi_value last_status(napi_env env, napi_callback_info info)
{
    (void)info;
    return from_status(env, nva_last_error());
}

static napi_value last_error(napi_env env, napi_callback_info info)
{
    (void)info;
    return from_message(env, nva_last_error_message());
}

static napi_value last_function(napi_env env, napi_callback_info info)
{
    (void)info;
    return from_message(env, nva_last_error_function());
}

/* callbacks(): how many functions the library holds. */
static napi_value callbacks(napi_env env, napi_callback_info info)
{
    (void)info;
    return from_number(env, (double)environment_of(env)->living);
}

/* ---- The libraries of extensions ---- */

/* keepLibrary(path): has a library that is loaded stay until the process ends. What has loaded
   it closes it at the end of its environment, also that of the program, before the process is
   over. Threads that the library has begun, as those of WebKit, would go on without their code,
   and the platform keeps the types and the windows that it has registered. So it is opened once
   more here, and never closed. */
static napi_value keep_library(napi_env env, napi_callback_info info)
{
    napi_value argument;
    size_t size = 0;
    if (!take(env, info, 1, &argument, NULL))
        return NULL;
#ifdef _WIN32
    if (napi_get_value_string_utf16(env, argument, NULL, 0, &size) != napi_ok) {
        refuse(env, "a string is expected");
        return NULL;
    }
    WCHAR *wide = calloc(size + 1, sizeof *wide);
    if (wide == NULL) {
        no_memory(env);
        return NULL;
    }
    napi_get_value_string_utf16(env, argument, (char16_t *)wide, size + 1, &size);
    bool is_kept = LoadLibraryW(wide) != NULL;
    free(wide);
    if (!is_kept)
        napi_throw_error(env, NULL, "Windows does not find it once more");
#else
    char *path;
    if (!to_text(env, argument, &path, &size))
        return NULL;
    if (dlopen(path, RTLD_LAZY | RTLD_LOCAL) == NULL)
        napi_throw_error(env, NULL, dlerror());
    free(path);
#endif
    return NULL;
}

/* ---- Widgets of the platform ----

   Only the library with the backend of the platform has these functions, and not the one
   without a screen. So they are looked up when they are called, and the same addon goes
   with each library. */

#if defined(_WIN32)
#define OF_PLATFORM(name) "nva_win32_" name
#elif defined(__APPLE__)
#define OF_PLATFORM(name) "nva_appkit_" name
#else
#define OF_PLATFORM(name) "nva_gtk_" name
#endif

typedef void (*any_function)(void);

/* A function of the library by its name, or NULL. */
static any_function look_up(const char *name)
{
    any_function found = NULL;
#ifdef _WIN32
    /* As the import library of the addon names it. */
    HMODULE library = GetModuleHandleW(L"nativane_ffi.dll");
    if (library != NULL)
        found = (any_function)GetProcAddress(library, name);
#else
    /* The library is where any other function of it is. */
    any_function known = (any_function)nva_app_new;
    void *address = NULL, *library = NULL;
    Dl_info place;
    memcpy(&address, &known, sizeof address);
    if (dladdr(address, &place) != 0 && place.dli_fname != NULL)
        library = dlopen(place.dli_fname, RTLD_LAZY | RTLD_NOLOAD);
    if (library != NULL) {
        address = dlsym(library, name);
        memcpy(&found, &address, sizeof found);
        /* The addon keeps it loaded. */
        dlclose(library);
    }
#endif
    return found;
}

/* nativeHostSetContent(host, widget): the widget is given by its address. Returns the
   status, or undefined if the library has no widgets of the platform. */
static napi_value native_host_set_content(napi_env env, napi_callback_info info)
{
    napi_value arguments[2];
    uint64_t host = 0, widget = 0;
    if (!take(env, info, 2, arguments, NULL) || !to_handle(env, arguments[0], &host)
            || !to_handle(env, arguments[1], &widget))
        return NULL;
    nva_status (*set)(nva_node, void *) =
            (nva_status (*)(nva_node, void *))look_up(OF_PLATFORM("native_host_set_content"));
    return set == NULL ? NULL : from_status(env, set(host, (void *)(uintptr_t)widget));
}

/* nativeHostRemoveContent(host): the same. */
static napi_value native_host_remove_content(napi_env env, napi_callback_info info)
{
    napi_value argument;
    uint64_t host = 0;
    if (!take(env, info, 1, &argument, NULL) || !to_handle(env, argument, &host))
        return NULL;
    nva_status (*remove)(nva_node) =
            (nva_status (*)(nva_node))look_up(OF_PLATFORM("native_host_remove_content"));
    return remove == NULL ? NULL : from_status(env, remove(host));
}

/* win32Control(app, className, text, style, width, height): the address of the window, 0
   after an error, or undefined as above. */
static napi_value win32_control(napi_env env, napi_callback_info info)
{
    napi_value arguments[6], result = NULL;
    uint64_t app = 0;
    uint32_t style = 0;
    double width = 0, height = 0;
    char *name, *text;
    size_t name_size = 0, text_size = 0;
    if (!take(env, info, 6, arguments, NULL) || !to_handle(env, arguments[0], &app)
            || !to_number(env, arguments[4], &width) || !to_number(env, arguments[5], &height))
        return NULL;
    if (napi_get_value_uint32(env, arguments[3], &style) != napi_ok) {
        refuse(env, "a number is expected");
        return NULL;
    }
    void *(*make)(nva_app, const char *, size_t, const char *, size_t, uint32_t, double, double) =
            (void *(*)(nva_app, const char *, size_t, const char *, size_t, uint32_t, double,
                    double))look_up("nva_win32_control");
    if (make == NULL || !to_text(env, arguments[1], &name, &name_size))
        return NULL;
    if (to_text(env, arguments[2], &text, &text_size)) {
        void *made = make(app, name, name_size, text, text_size, style, width, height);
        result = from_handle(env, (uint64_t)(uintptr_t)made);
        free(text);
    }
    free(name);
    return result;
}

#ifdef NATIVANE_TEST_SUPPORT
/* For the tests of the binding, against a library with the feature `test-support`:
   crates/nativane-ffi/tests/c/support.h. */

nva_status nva_test_perform(nva_node node, const char *action);
const char *nva_test_property(nva_node node, const char *name);
const char *nva_test_describe(nva_node node);
const char *nva_test_rows(nva_node table);
const char *nva_test_parts(nva_node host);
nva_node nva_test_child(nva_node node, size_t index);
#ifdef NATIVANE_TEST_HEADLESS
/* On a platform the clipboard is that of the user. */
nva_status nva_test_set_clipboard(nva_app app, const char *text, const char *refusal);
const char *nva_test_clipboard(nva_app app);
#endif

/* testStep(app): one step of the application, which waits for nothing. */
static napi_value test_step(napi_env env, napi_callback_info info)
{
    napi_value argument;
    uint64_t app = 0;
    if (!take(env, info, 1, &argument, NULL) || !to_handle(env, argument, &app))
        return NULL;
    nativane_catch_up(env);
    return from_status(env, nva_app_step(app, 0));
}

/* testRun(app): the whole run, which blocks the thread of Node. */
static napi_value test_run(napi_env env, napi_callback_info info)
{
    napi_value argument;
    uint64_t app = 0;
    if (!take(env, info, 1, &argument, NULL) || !to_handle(env, argument, &app))
        return NULL;
    return from_status(env, nva_app_run(app));
}

/* testDestroyAtEnd(app): Node ends the environments in the order opposite to that in
   which they were made. So if an application of a second addon is given to the first one,
   its callbacks are released when their environment is gone. */
static void destroy_at_end(void *data)
{
    const environment *of = data;
    if (of->at_end != 0)
        nva_app_destroy(of->at_end);
}

static napi_value test_destroy_at_end(napi_env env, napi_callback_info info)
{
    napi_value argument;
    if (take(env, info, 1, &argument, NULL))
        to_handle(env, argument, &environment_of(env)->at_end);
    return NULL;
}

/* testNoRoom(is_so): from now on no text fits into a string of JavaScript. */
static napi_value test_no_room(napi_env env, napi_callback_info info)
{
    napi_value argument;
    if (take(env, info, 1, &argument, NULL))
        to_bool(env, argument, &environment_of(env)->has_no_room);
    return NULL;
}

/* A handle and a text. The caller frees that, unless this has thrown. */
static bool take_text(napi_env env, napi_callback_info info, uint64_t *handle, char **text)
{
    napi_value arguments[2];
    size_t size = 0;
    return take(env, info, 2, arguments, NULL) && to_handle(env, arguments[0], handle)
            && to_text(env, arguments[1], text, &size);
}

static napi_value test_perform(napi_env env, napi_callback_info info)
{
    uint64_t target = 0;
    char *action;
    if (!take_text(env, info, &target, &action))
        return NULL;
    nva_status status = nva_test_perform(target, action);
    free(action);
    return from_status(env, status);
}

static napi_value test_property(napi_env env, napi_callback_info info)
{
    uint64_t target = 0;
    char *name;
    if (!take_text(env, info, &target, &name))
        return NULL;
    const char *value = nva_test_property(target, name);
    free(name);
    return from_message(env, value);
}

#ifdef NATIVANE_TEST_HEADLESS
/* testSetClipboard(app, text, refusal): as another program does it. The platform refuses
   the clipboard from then on if `refusal` is not empty. */
static napi_value test_set_clipboard(napi_env env, napi_callback_info info)
{
    napi_value arguments[3];
    uint64_t app = 0;
    char *text, *refusal;
    size_t size = 0;
    if (!take(env, info, 3, arguments, NULL) || !to_handle(env, arguments[0], &app)
            || !to_text(env, arguments[1], &text, &size))
        return NULL;
    napi_value result = NULL;
    if (to_text(env, arguments[2], &refusal, &size)) {
        result = from_status(env, nva_test_set_clipboard(app, text, size > 0 ? refusal : NULL));
        free(refusal);
    }
    free(text);
    return result;
}
#endif

static napi_value test_child(napi_env env, napi_callback_info info)
{
    napi_value arguments[2];
    uint64_t parent = 0;
    size_t index = 0;
    if (!take(env, info, 2, arguments, NULL) || !to_handle(env, arguments[0], &parent)
            || !to_size(env, arguments[1], &index))
        return NULL;
    return from_handle(env, nva_test_child(parent, index));
}

/* What only takes a handle and tells something in a text: the data of the function. */
typedef struct {
    const char *(*function)(uint64_t);
} told;

static const told test_describe = {nva_test_describe};
static const told test_rows = {nva_test_rows};
static const told test_parts = {nva_test_parts};
#ifdef NATIVANE_TEST_HEADLESS
static const told test_clipboard = {nva_test_clipboard};
#endif

static napi_value test_tell(napi_env env, napi_callback_info info)
{
    napi_value argument;
    uint64_t handle = 0;
    void *data = NULL;
    size_t count = 1;
    if (!take(env, info, 1, &argument, NULL) || !to_handle(env, argument, &handle)
            || napi_get_cb_info(env, info, &count, &argument, NULL, &data) != napi_ok)
        return NULL;
    return from_message(env, ((const told *)data)->function(handle));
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
    environment *of = calloc(1, sizeof *of);
    if (of == NULL) {
        no_memory(env);
        return exports;
    }
    of->env = env;
    find_stack(of);
    if (napi_add_env_cleanup_hook(env, take_down, of) != napi_ok) {
        free(of);
        refuse(env, "the addon of Nativane cannot be loaded");
        return exports;
    }
    bool is_good = napi_set_instance_data(env, of, NULL, NULL) == napi_ok
            && add(env, exports, "appNew", app_new, NULL)
            && add(env, exports, "appOnError", app_on_error, NULL)
            && add(env, exports, "react", call_to_react, NULL)
            && add(env, exports, "nodeOnEnd", node_on_end, NULL)
            && add(env, exports, "nodeComputedSize", node_computed_size, NULL)
            && add(env, exports, "lastStatus", last_status, NULL)
            && add(env, exports, "lastError", last_error, NULL)
            && add(env, exports, "lastFunction", last_function, NULL)
            && add(env, exports, "callbacks", callbacks, NULL)
            && add(env, exports, "keepLibrary", keep_library, NULL)
            && add(env, exports, "nativeHostSetContent", native_host_set_content, NULL)
            && add(env, exports, "nativeHostRemoveContent", native_host_remove_content, NULL)
            && add(env, exports, "win32Control", win32_control, NULL)
            && nativane_add_loop(env, exports);
#ifdef NATIVANE_TEST_SUPPORT
    is_good = is_good && napi_add_env_cleanup_hook(env, destroy_at_end, of) == napi_ok
            && add(env, exports, "testDestroyAtEnd", test_destroy_at_end, NULL)
            && add(env, exports, "testStep", test_step, NULL)
            && add(env, exports, "testRun", test_run, NULL)
            && add(env, exports, "testNoRoom", test_no_room, NULL)
            && add(env, exports, "testPerform", test_perform, NULL)
            && add(env, exports, "testProperty", test_property, NULL)
            && add(env, exports, "testChild", test_child, NULL)
            && add(env, exports, "testDescribe", test_tell, &test_describe)
            && add(env, exports, "testRows", test_tell, &test_rows)
            && add(env, exports, "testParts", test_tell, &test_parts);
#endif
#ifdef NATIVANE_TEST_HEADLESS
    is_good = is_good && add(env, exports, "testSetClipboard", test_set_clipboard, NULL)
            && add(env, exports, "testClipboard", test_tell, &test_clipboard);
#endif
    for (size_t i = 0; is_good && i < nativane_entry_count; i++) {
        const nativane_entry *entry = &nativane_entries[i];
        is_good = add(env, exports, entry->name, shapes[entry->shape], entry);
    }
    if (!is_good)
        refuse(env, "the addon of Nativane cannot be loaded");
    return exports;
}
