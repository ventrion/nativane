/* What stands between Go and the C ABI.
 *
 * A goroutine may move to another thread between two calls, and the library
 * keeps the message of an error for each thread. So each call here also returns
 * what was wrong. */
#ifndef NATIVANE_GO_BRIDGE_H
#define NATIVANE_GO_BRIDGE_H

#include <stddef.h>
#include <stdint.h>

#include "nativane.h"

typedef struct {
    /* What the function has returned, if that is a handle. */
    uint64_t handle;
    /* NULL if the call has succeeded. Otherwise the caller frees it. */
    char *message;
    nva_status status;
    /* Whether the library has told the application, so that it is one of this
       thread and has not ended. */
    int32_t is_told;
} nativane_go_result;

/* The functions of the library, by what they take. */
typedef uint64_t (*nativane_go_make_fn)(nva_app);
typedef nva_status (*nativane_go_node_fn)(nva_node);
typedef nva_status (*nativane_go_bool_fn)(nva_node, nva_bool);
typedef nva_status (*nativane_go_number_fn)(nva_node, double);
typedef nva_status (*nativane_go_insets_fn)(nva_node, double, double, double, double);
typedef nva_status (*nativane_go_enum_fn)(nva_node, int32_t);
typedef nva_status (*nativane_go_string_fn)(nva_node, const char *, size_t);
typedef nva_status (*nativane_go_bytes_fn)(nva_node, const void *, size_t);
typedef nva_status (*nativane_go_node_value_fn)(nva_node, nva_node);
typedef nva_status (*nativane_go_strings_fn)(nva_node, const char *const *, const size_t *, size_t);
typedef nva_status (*nativane_go_bind_fn)(nva_node, const nva_signal *, size_t, nva_value_fn,
        void *, nva_release_fn);
typedef nva_status (*nativane_go_event_fn)(nva_node, nva_event_fn, void *, nva_release_fn);
typedef nva_status (*nativane_go_bool_event_fn)(nva_node, nva_bool_event_fn, void *,
        nva_release_fn);
typedef nva_status (*nativane_go_f64_event_fn)(nva_node, nva_f64_event_fn, void *,
        nva_release_fn);
typedef nva_status (*nativane_go_string_event_fn)(nva_node, nva_string_event_fn, void *,
        nva_release_fn);
typedef nva_status (*nativane_go_strings_event_fn)(nva_node, nva_strings_event_fn, void *,
        nva_release_fn);
typedef nva_status (*nativane_go_pointer_fn)(nva_node, void *);
/* nva_win32_control, which returns an HWND. */
typedef void *(*nativane_go_control_fn)(nva_app, const char *, size_t, const char *, size_t,
        uint32_t, double, double);

/* `callback` is a cgo.Handle. The library releases it exactly once. */

nativane_go_result nativane_go_app_new(const char *id, size_t size);
nativane_go_result nativane_go_app_on_error(nva_app app, uintptr_t callback);
nativane_go_result nativane_go_app_run(nva_app app);
/* For a program that has the loop. */
typedef void *(*nativane_go_widget_fn)(nva_node);
nativane_go_result nativane_go_app_new_within(const char *id, size_t size);
nativane_go_result nativane_go_app_start(nva_app app);
nativane_go_result nativane_go_app_quit_now(nva_app app);
nativane_go_result nativane_go_widget(nativane_go_widget_fn function, nva_node window,
        void **widget);
/* On macOS, an autorelease pool of its own, so that what goes into it goes at its end.
   Elsewhere there is none, and both do nothing. */
void *nativane_go_pool_push(void);
void nativane_go_pool_pop(void *pool);
nativane_go_result nativane_go_app_post(nva_app app, uintptr_t callback);
nativane_go_result nativane_go_app_copy_text(nva_app app, const char *text, size_t size);
nativane_go_result nativane_go_app_paste_text(nva_app app, uintptr_t callback);
/* Whether the application can be used here and now. */
nativane_go_result nativane_go_app_check(nva_app app);

nativane_go_result nativane_go_make(nativane_go_make_fn function, nva_app app);
nativane_go_result nativane_go_node(nativane_go_node_fn function, nva_node node);
nativane_go_result nativane_go_append(nva_node parent, nva_node child);
nativane_go_result nativane_go_open(nva_node dialog, nva_node owner);
nativane_go_result nativane_go_set_context_menu(nva_node node, nva_node menu);
nativane_go_result nativane_go_insert(nva_node parent, nva_node child, size_t index);
/* `argument` is the address of something that is not of Go. */
nativane_go_result nativane_go_pointer(nativane_go_pointer_fn function, nva_node node,
        uintptr_t argument);
nativane_go_result nativane_go_control(nativane_go_control_fn function, nva_app app,
        const char *class_name, size_t class_size, const char *text, size_t text_size,
        uint32_t style, double width, double height);

nativane_go_result nativane_go_set_bool(nativane_go_bool_fn function, nva_node node, nva_bool value);
nativane_go_result nativane_go_set_number(nativane_go_number_fn function, nva_node node,
        double value);
nativane_go_result nativane_go_set_insets(nativane_go_insets_fn function, nva_node node, double top,
        double right, double bottom, double left);
nativane_go_result nativane_go_set_enum(nativane_go_enum_fn function, nva_node node, int32_t value);
nativane_go_result nativane_go_set_string(nativane_go_string_fn function, nva_node node,
        const char *value, size_t size);
/* The texts are one after the other at `texts`, as Go may hand over no pointers to
   pointers of its own. */
nativane_go_result nativane_go_set_node(nativane_go_node_value_fn function, nva_node node,
        nva_node other);
nativane_go_result nativane_go_set_bytes(nativane_go_bytes_fn function, nva_node node,
        const void *data, size_t size);
nativane_go_result nativane_go_set_strings(nativane_go_strings_fn function, nva_node node,
        const char *texts, const size_t *lengths, size_t count);
/* A signal that is 0 never changes. */
nativane_go_result nativane_go_bind(nativane_go_bind_fn function, nva_node node, nva_signal signal,
        uintptr_t callback);

nativane_go_result nativane_go_on_event(nativane_go_event_fn function, nva_node node,
        uintptr_t callback);
nativane_go_result nativane_go_on_bool_event(nativane_go_bool_event_fn function, nva_node node,
        uintptr_t callback);
nativane_go_result nativane_go_on_f64_event(nativane_go_f64_event_fn function, nva_node node,
        uintptr_t callback);
nativane_go_result nativane_go_on_string_event(nativane_go_string_event_fn function, nva_node node,
        uintptr_t callback);
nativane_go_result nativane_go_on_strings_event(nativane_go_strings_event_fn function,
        nva_node node, uintptr_t callback);

nativane_go_result nativane_go_set_records(nva_node table, size_t count, uintptr_t callback);
nativane_go_result nativane_go_set_list_records(nva_node list, size_t count, uintptr_t callback);
nativane_go_result nativane_go_reset_records(nva_node table, size_t count);
nativane_go_result nativane_go_set_parts(nva_node host, uintptr_t callback);
nativane_go_result nativane_go_add_part(nva_value out, const char *name, size_t name_size,
        const char *text, size_t text_size, double x, double y, double width, double height);
nativane_go_result nativane_go_update_record(nva_node table, size_t index);

nativane_go_result nativane_go_source_changed(nva_signal source);
nativane_go_result nativane_go_refresh(nva_signal signal);
/* Inputs that are 0 are left out. */
nativane_go_result nativane_go_derived_new(nva_app app, nva_signal first, nva_signal second,
        uintptr_t callback);
/* A signal that is 0 never changes. */
nativane_go_result nativane_go_effect_new(nva_node node, nva_signal signal, uintptr_t callback);
nativane_go_result nativane_go_effect_release(nva_effect effect);

/* What the library of an extension calls, whose user data is a cgo.Handle. */
void nativane_go_foreign(void *user_data);
void nativane_go_foreign_i32(void *user_data, int32_t value);
void nativane_go_foreign_f64(void *user_data, double value);
void nativane_go_foreign_string(void *user_data, const char *text, size_t size);
void nativane_go_foreign_part(void *user_data, const char *name, size_t name_size,
        const char *text, size_t text_size, double x, double y, double width, double height);
/* A cgo.Handle as the user data of such a function. */
void *nativane_go_user_data(uintptr_t handle);

nativane_go_result nativane_go_pass_bool(nva_value out, nva_bool value);
nativane_go_result nativane_go_pass_f64(nva_value out, double value);
nativane_go_result nativane_go_pass_length(nva_value out, double value);
nativane_go_result nativane_go_pass_insets(nva_value out, double top, double right, double bottom,
        double left);
nativane_go_result nativane_go_pass_enum(nva_value out, int32_t value);
nativane_go_result nativane_go_pass_string(nva_value out, const char *value, size_t size);
nativane_go_result nativane_go_pass_bytes(nva_value out, const void *data, size_t size);
nativane_go_result nativane_go_pass_strings(nva_value out, const char *texts, const size_t *lengths,
        size_t count);

/* The application that runs on this thread, as a cgo.Handle, or 0. Setting it
   returns the one before. */
uintptr_t nativane_go_current(void);
uintptr_t nativane_go_set_current(uintptr_t app);
/* Whether a callback runs on this thread. */
int32_t nativane_go_is_in_callback(void);
// A number of the calling thread, which no other one has while it lives.
uintptr_t nativane_go_thread(void);
/* Notes that this is the thread of the function main, and tells it later. */
void nativane_go_note_main_thread(void);
int32_t nativane_go_is_main_thread(void);

/* The function of the library that shows a widget of the platform in a host, or NULL if it
   was built without one, for tests. */
void *nativane_go_set_content(void);

#endif
