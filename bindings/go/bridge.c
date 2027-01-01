#include "bridge.h"

#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include <windows.h>
#else
#include <dlfcn.h>
#endif

/* Exported by callback.go. */
extern void nativaneGoRelease(uintptr_t callback);
extern void nativaneGoRun(uintptr_t callback);
extern void nativaneGoBoolEvent(uintptr_t callback, nva_bool value);
extern void nativaneGoF64Event(uintptr_t callback, double value);
extern void nativaneGoStringEvent(uintptr_t callback, char *value, size_t size);
extern void nativaneGoStringsEvent(uintptr_t callback, char **texts, size_t *lengths, size_t count);
extern void nativaneGoCells(uintptr_t callback, size_t first, size_t count, size_t columns,
        nva_value out);
extern void nativaneGoRow(uintptr_t callback, size_t index, nva_signal record, nva_node parent);
extern void nativaneGoParts(uintptr_t callback, nva_value out);
extern void nativaneGoKeys(uintptr_t callback, size_t first, size_t count, nva_value out);
extern void nativaneGoFind(uintptr_t callback, char **keys, size_t *lengths, size_t count,
        int64_t *places);
extern void nativaneGoValue(uintptr_t callback, nva_value out);
extern nva_bool nativaneGoRecompute(uintptr_t callback);
extern void nativaneGoError(uintptr_t callback, nva_status status, char *message);
extern void nativaneGoForeign(uintptr_t handle);
extern void nativaneGoForeignI32(uintptr_t handle, int32_t value);
extern void nativaneGoForeignF64(uintptr_t handle, double value);
extern void nativaneGoForeignString(uintptr_t handle, char *value, size_t size);
extern void nativaneGoForeignPart(uintptr_t handle, char *name, size_t name_size, char *text,
        size_t text_size, double x, double y, double width, double height);

uintptr_t nativane_go_thread(void) {
    static _Thread_local char of_thread;
    return (uintptr_t)&of_thread;
}

/* Whether the library has told of an error that the call which is under way
   returns. It does so on the thread of the application only. */
static _Thread_local int32_t is_told;
/* How many callbacks are running, one inside the other. */
static _Thread_local int32_t callbacks;
static _Thread_local uintptr_t current;
static _Thread_local int32_t is_main_thread;

static nativane_go_result result_of(nva_status status, uint64_t handle)
{
    nativane_go_result result = {handle, NULL, status, 0};
    if (status < 0) {
        result.message = strdup(nva_last_error_message());
        result.is_told = is_told;
    }
    is_told = 0;
    return result;
}

static nativane_go_result finish(nva_status status)
{
    return result_of(status, 0);
}

static nativane_go_result made(uint64_t handle)
{
    return result_of(handle == 0 ? nva_last_error() : NVA_OK, handle);
}

/* ---- Callbacks ------------------------------------------------------------ */

static void release(void *callback)
{
    nativaneGoRelease((uintptr_t)callback);
}

static void on_task(void *callback)
{
    ++callbacks;
    nativaneGoRun((uintptr_t)callback);
    --callbacks;
}

static void on_event(void *callback, nva_node node)
{
    (void)node;
    on_task(callback);
}

static void on_bool_event(void *callback, nva_node node, nva_bool value)
{
    (void)node;
    ++callbacks;
    nativaneGoBoolEvent((uintptr_t)callback, value);
    --callbacks;
}

static void on_f64_event(void *callback, nva_node node, double value)
{
    (void)node;
    ++callbacks;
    nativaneGoF64Event((uintptr_t)callback, value);
    --callbacks;
}

static void on_string_event(void *callback, nva_node node, const char *value, size_t size)
{
    (void)node;
    ++callbacks;
    nativaneGoStringEvent((uintptr_t)callback, (char *)value, size);
    --callbacks;
}

static void on_text(void *callback, const char *text, size_t size)
{
    ++callbacks;
    nativaneGoStringEvent((uintptr_t)callback, (char *)text, size);
    --callbacks;
}

static void on_strings_event(void *callback, nva_node node, const char *const *texts,
        const size_t *lengths, size_t count)
{
    (void)node;
    ++callbacks;
    nativaneGoStringsEvent((uintptr_t)callback, (char **)texts, (size_t *)lengths, count);
    --callbacks;
}

static void on_cells(void *callback, size_t first, size_t count, size_t columns, nva_value out)
{
    ++callbacks;
    nativaneGoCells((uintptr_t)callback, first, count, columns, out);
    --callbacks;
}

static void on_parts(void *callback, nva_value out)
{
    ++callbacks;
    nativaneGoParts((uintptr_t)callback, out);
    --callbacks;
}

static void on_row(void *callback, size_t index, nva_signal record, nva_node parent)
{
    ++callbacks;
    nativaneGoRow((uintptr_t)callback, index, record, parent);
    --callbacks;
}

static void on_keys(void *callback, size_t first, size_t count, nva_value out)
{
    ++callbacks;
    nativaneGoKeys((uintptr_t)callback, first, count, out);
    --callbacks;
}

static void on_find(void *callback, const char *const *keys, const size_t *lengths, size_t count,
        int64_t *places)
{
    ++callbacks;
    nativaneGoFind((uintptr_t)callback, (char **)keys, (size_t *)lengths, count, places);
    --callbacks;
}

static void on_value(void *callback, nva_value out)
{
    ++callbacks;
    nativaneGoValue((uintptr_t)callback, out);
    --callbacks;
}

static nva_bool on_recompute(void *callback)
{
    ++callbacks;
    const nva_bool has_changed = nativaneGoRecompute((uintptr_t)callback);
    --callbacks;
    return has_changed;
}

static void on_error(void *callback, nva_status status, nva_bool is_returned)
{
    if (is_returned) {
        /* The method that has made the call reports it, as it knows its place. */
        is_told = 1;
        return;
    }
    ++callbacks;
    nativaneGoError((uintptr_t)callback, status, (char *)nva_last_error_message());
    --callbacks;
}

uintptr_t nativane_go_current(void)
{
    return current;
}

uintptr_t nativane_go_set_current(uintptr_t app)
{
    const uintptr_t before = current;
    current = app;
    return before;
}

int32_t nativane_go_is_in_callback(void)
{
    return callbacks > 0;
}

void nativane_go_note_main_thread(void)
{
    is_main_thread = 1;
}

int32_t nativane_go_is_main_thread(void)
{
    return is_main_thread;
}

/* ---- Application ---------------------------------------------------------- */

nativane_go_result nativane_go_app_new(const char *id, size_t size)
{
    return made(nva_app_new(NVA_ABI_VERSION, id, size));
}

nativane_go_result nativane_go_app_new_within(const char *id, size_t size)
{
    return made(nva_app_new_within(NVA_ABI_VERSION, id, size));
}

nativane_go_result nativane_go_app_start(nva_app app)
{
    return finish(nva_app_start(app));
}

nativane_go_result nativane_go_app_quit_now(nva_app app)
{
    return finish(nva_app_quit_now(app));
}

#ifdef __APPLE__

extern void *objc_autoreleasePoolPush(void);
extern void objc_autoreleasePoolPop(void *pool);

void *nativane_go_pool_push(void)
{
    return objc_autoreleasePoolPush();
}

void nativane_go_pool_pop(void *pool)
{
    objc_autoreleasePoolPop(pool);
}

#else

void *nativane_go_pool_push(void)
{
    return NULL;
}

void nativane_go_pool_pop(void *pool)
{
    (void)pool;
}

#endif

nativane_go_result nativane_go_widget(nativane_go_widget_fn function, nva_node window,
        void **widget)
{
    void *const pool = nativane_go_pool_push();
    *widget = function(window);
    nativane_go_result result = finish(*widget == NULL ? nva_last_error() : NVA_OK);
    nativane_go_pool_pop(pool);
    return result;
}

nativane_go_result nativane_go_app_on_error(nva_app app, uintptr_t callback)
{
    return finish(nva_app_on_error(app, on_error, (void *)callback, release));
}

nativane_go_result nativane_go_app_run(nva_app app)
{
    return finish(nva_app_run(app));
}

nativane_go_result nativane_go_app_post(nva_app app, uintptr_t callback)
{
    return finish(nva_app_post(app, on_task, (void *)callback, release));
}

nativane_go_result nativane_go_app_copy_text(nva_app app, const char *text, size_t size)
{
    return finish(nva_app_copy_text(app, text, size));
}

nativane_go_result nativane_go_app_paste_text(nva_app app, uintptr_t callback)
{
    return finish(nva_app_paste_text(app, on_text, (void *)callback, release));
}

nativane_go_result nativane_go_app_check(nva_app app)
{
    return finish(nva_app_has(app, NVA_CAPABILITY_NATIVE_HOST));
}

/* ---- Nodes ---------------------------------------------------------------- */

nativane_go_result nativane_go_make(nativane_go_make_fn function, nva_app app)
{
    return made(function(app));
}

nativane_go_result nativane_go_node(nativane_go_node_fn function, nva_node node)
{
    return finish(function(node));
}

nativane_go_result nativane_go_append(nva_node parent, nva_node child)
{
    return finish(nva_node_append(parent, child));
}

nativane_go_result nativane_go_open(nva_node dialog, nva_node owner)
{
    return finish(nva_node_open(dialog, owner));
}

nativane_go_result nativane_go_set_context_menu(nva_node node, nva_node menu)
{
    return finish(nva_node_set_context_menu(node, menu));
}

nativane_go_result nativane_go_insert(nva_node parent, nva_node child, size_t index)
{
    return finish(nva_node_insert(parent, child, index));
}

nativane_go_result nativane_go_pointer(nativane_go_pointer_fn function, nva_node node,
        uintptr_t argument)
{
    return finish(function(node, (void *)argument));
}

nativane_go_result nativane_go_control(nativane_go_control_fn function, nva_app app,
        const char *class_name, size_t class_size, const char *text, size_t text_size,
        uint32_t style, double width, double height)
{
    return made((uintptr_t)function(app, class_name, class_size, text, text_size, style, width,
            height));
}

nativane_go_result nativane_go_set_bool(nativane_go_bool_fn function, nva_node node, nva_bool value)
{
    return finish(function(node, value));
}

nativane_go_result nativane_go_set_number(nativane_go_number_fn function, nva_node node,
        double value)
{
    return finish(function(node, value));
}

nativane_go_result nativane_go_set_insets(nativane_go_insets_fn function, nva_node node, double top,
        double right, double bottom, double left)
{
    return finish(function(node, top, right, bottom, left));
}

nativane_go_result nativane_go_set_enum(nativane_go_enum_fn function, nva_node node, int32_t value)
{
    return finish(function(node, value));
}

nativane_go_result nativane_go_set_string(nativane_go_string_fn function, nva_node node,
        const char *value, size_t size)
{
    return finish(function(node, value, size));
}

nativane_go_result nativane_go_set_node(nativane_go_node_value_fn function, nva_node node,
        nva_node other)
{
    return finish(function(node, other));
}

nativane_go_result nativane_go_set_bytes(nativane_go_bytes_fn function, nva_node node,
        const void *data, size_t size)
{
    return finish(function(node, data, size));
}

/* Where each text begins; free() takes it. NULL if there is no memory, which the
   library then refuses. */
static const char **starts(const char *texts, const size_t *lengths, size_t count)
{
    const char **list = count == 0 ? NULL : calloc(count, sizeof *list);
    if (list == NULL)
        return NULL;
    for (size_t index = 0; index < count; index++) {
        list[index] = texts;
        texts += lengths[index];
    }
    return list;
}

nativane_go_result nativane_go_set_strings(nativane_go_strings_fn function, nva_node node,
        const char *texts, const size_t *lengths, size_t count)
{
    const char **list = starts(texts, lengths, count);
    const nativane_go_result result = finish(function(node, list, lengths, count));
    free(list);
    return result;
}

nativane_go_result nativane_go_bind(nativane_go_bind_fn function, nva_node node, nva_signal signal,
        uintptr_t callback)
{
    return finish(function(node, &signal, signal != 0, on_value, (void *)callback, release));
}

nativane_go_result nativane_go_on_event(nativane_go_event_fn function, nva_node node,
        uintptr_t callback)
{
    return finish(function(node, on_event, (void *)callback, release));
}

nativane_go_result nativane_go_on_bool_event(nativane_go_bool_event_fn function, nva_node node,
        uintptr_t callback)
{
    return finish(function(node, on_bool_event, (void *)callback, release));
}

nativane_go_result nativane_go_on_f64_event(nativane_go_f64_event_fn function, nva_node node,
        uintptr_t callback)
{
    return finish(function(node, on_f64_event, (void *)callback, release));
}

nativane_go_result nativane_go_on_string_event(nativane_go_string_event_fn function, nva_node node,
        uintptr_t callback)
{
    return finish(function(node, on_string_event, (void *)callback, release));
}

nativane_go_result nativane_go_on_strings_event(nativane_go_strings_event_fn function,
        nva_node node, uintptr_t callback)
{
    return finish(function(node, on_strings_event, (void *)callback, release));
}

/* ---- Records -------------------------------------------------------------- */

nativane_go_result nativane_go_set_records(nva_node table, size_t count, uintptr_t callback)
{
    return finish(nva_table_set_records(table, count, on_cells, on_keys, on_find, (void *)callback,
            release));
}

nativane_go_result nativane_go_set_list_records(nva_node list, size_t count, uintptr_t callback)
{
    return finish(nva_list_set_records(list, count, on_row, on_keys, on_find, (void *)callback,
            release));
}

nativane_go_result nativane_go_reset_records(nva_node table, size_t count)
{
    return finish(nva_node_reset_records(table, count));
}

nativane_go_result nativane_go_update_record(nva_node table, size_t index)
{
    return finish(nva_node_update_record(table, index));
}

/* ---- Parts of a widget ---------------------------------------------------- */

nativane_go_result nativane_go_set_parts(nva_node host, uintptr_t callback)
{
    return finish(nva_native_host_set_parts(host, on_parts, (void *)callback, release));
}

nativane_go_result nativane_go_add_part(nva_value out, const char *name, size_t name_size,
        const char *text, size_t text_size, double x, double y, double width, double height)
{
    return finish(nva_value_add_part(out, name, name_size, text, text_size, x, y, width, height));
}

/* ---- Signals -------------------------------------------------------------- */

nativane_go_result nativane_go_source_changed(nva_signal source)
{
    return finish(nva_source_changed(source));
}

nativane_go_result nativane_go_refresh(nva_signal signal)
{
    return finish(nva_signal_refresh(signal));
}

nativane_go_result nativane_go_derived_new(nva_app app, nva_signal first, nva_signal second,
        uintptr_t callback)
{
    nva_signal inputs[2];
    size_t count = 0;
    if (first != 0)
        inputs[count++] = first;
    if (second != 0)
        inputs[count++] = second;
    return made(nva_derived_new(app, inputs, count, on_recompute, (void *)callback, release));
}

nativane_go_result nativane_go_effect_new(nva_node node, nva_signal signal, uintptr_t callback)
{
    return made(nva_effect_new(node, &signal, signal != 0, on_task, (void *)callback, release));
}

nativane_go_result nativane_go_pass_bool(nva_value out, nva_bool value)
{
    return finish(nva_value_set_bool(out, value));
}

nativane_go_result nativane_go_pass_f64(nva_value out, double value)
{
    return finish(nva_value_set_f64(out, value));
}

nativane_go_result nativane_go_pass_length(nva_value out, double value)
{
    return finish(nva_value_set_length(out, value));
}

nativane_go_result nativane_go_pass_insets(nva_value out, double top, double right, double bottom,
        double left)
{
    return finish(nva_value_set_insets(out, top, right, bottom, left));
}

nativane_go_result nativane_go_pass_enum(nva_value out, int32_t value)
{
    return finish(nva_value_set_enum(out, value));
}

nativane_go_result nativane_go_pass_string(nva_value out, const char *value, size_t size)
{
    return finish(nva_value_set_string(out, value, size));
}

nativane_go_result nativane_go_pass_bytes(nva_value out, const void *data, size_t size)
{
    return finish(nva_value_set_bytes(out, data, size));
}

nativane_go_result nativane_go_pass_strings(nva_value out, const char *texts, const size_t *lengths,
        size_t count)
{
    const char **list = starts(texts, lengths, count);
    const nativane_go_result result = finish(nva_value_set_strings(out, list, lengths, count));
    free(list);
    return result;
}

nativane_go_result nativane_go_effect_release(nva_effect effect)
{
    return finish(nva_effect_release(effect));
}

/* ---- Extensions ----------------------------------------------------------- */

void nativane_go_foreign(void *user_data)
{
    nativaneGoForeign((uintptr_t)user_data);
}

void nativane_go_foreign_i32(void *user_data, int32_t value)
{
    nativaneGoForeignI32((uintptr_t)user_data, value);
}

void nativane_go_foreign_f64(void *user_data, double value)
{
    nativaneGoForeignF64((uintptr_t)user_data, value);
}

void nativane_go_foreign_string(void *user_data, const char *text, size_t size)
{
    nativaneGoForeignString((uintptr_t)user_data, (char *)text, size);
}

void nativane_go_foreign_part(void *user_data, const char *name, size_t name_size,
        const char *text, size_t text_size, double x, double y, double width, double height)
{
    nativaneGoForeignPart((uintptr_t)user_data, (char *)name, name_size, (char *)text,
            text_size, x, y, width, height);
}

void *nativane_go_user_data(uintptr_t handle)
{
    return (void *)handle;
}

#if !defined(_WIN32) && !defined(__APPLE__)
// Weak, as a library without GTK does not have it. A program with the static library
// does not export its functions, so dlsym finds nothing there, but the linker resolves
// this: the function is in the same object of the library as others that are used.
extern nva_status nva_gtk_native_host_set_content(nva_node, void *) __attribute__((weak));
#endif

void *nativane_go_set_content(void)
{
#ifdef _WIN32
    const HMODULE library = GetModuleHandleA("nativane_ffi.dll");
    if (library == NULL)
        return NULL;
    return (void *)(uintptr_t)GetProcAddress(library, "nva_win32_native_host_set_content");
#elif defined(__APPLE__)
    return dlsym(RTLD_DEFAULT, "nva_appkit_native_host_set_content");
#else
    if (nva_gtk_native_host_set_content != NULL)
        return (void *)(uintptr_t)nva_gtk_native_host_set_content;
    void *const program = dlopen(NULL, RTLD_LAZY);
    return program == NULL ? NULL : dlsym(program, "nva_gtk_native_host_set_content");
#endif
}
