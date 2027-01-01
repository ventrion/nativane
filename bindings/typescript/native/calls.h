/* What the table of the addon in generated.c is made of: each function of the
   library that the binding calls, by its name in JavaScript and what it takes.
   calls.c has one function for each shape, which converts the arguments and
   calls through the pointer. */
#ifndef NATIVANE_TYPESCRIPT_CALLS_H
#define NATIVANE_TYPESCRIPT_CALLS_H

#include <stddef.h>
#include <stdint.h>

#include "nativane.h"

/* What a function takes. Every handle is a uint64_t, so the first parameter may
   be an application, a node, a signal or a value. */
typedef enum {
    NATIVANE_MAKE,
    NATIVANE_DERIVED,
    NATIVANE_NODE,
    NATIVANE_BOOL,
    NATIVANE_NUMBER,
    NATIVANE_INSETS,
    NATIVANE_ENUM,
    NATIVANE_TEXT,
    NATIVANE_BYTES,
    NATIVANE_OTHER,
    NATIVANE_INSERT,
    NATIVANE_COUNT,
    NATIVANE_STRINGS,
    NATIVANE_BIND,
    NATIVANE_EVENT,
    NATIVANE_BOOL_EVENT,
    NATIVANE_F64_EVENT,
    NATIVANE_STRING_EVENT,
    NATIVANE_STRINGS_EVENT,
    NATIVANE_TASK,
    NATIVANE_PASTE,
    NATIVANE_EFFECT,
    NATIVANE_CELLS,
    NATIVANE_ROWS,
    NATIVANE_PARTS,
    NATIVANE_PART,
    NATIVANE_SHAPE_COUNT
} nativane_shape;

typedef union {
    uint64_t (*make_)(nva_app);
    nva_signal (*derived_)(nva_app, const nva_signal *, size_t, nva_recompute_fn, void *,
            nva_release_fn);
    nva_status (*node_)(nva_node);
    nva_status (*bool_)(nva_node, nva_bool);
    nva_status (*number_)(nva_node, double);
    nva_status (*insets_)(nva_node, double, double, double, double);
    nva_status (*enum_)(nva_node, int32_t);
    nva_status (*text_)(nva_node, const char *, size_t);
    nva_status (*bytes_)(nva_node, const void *, size_t);
    nva_status (*other_)(nva_node, nva_node);
    nva_status (*insert_)(nva_node, nva_node, size_t);
    nva_status (*count_)(nva_node, size_t);
    nva_status (*strings_)(nva_node, const char *const *, const size_t *, size_t);
    nva_status (*bind_)(nva_node, const nva_signal *, size_t, nva_value_fn, void *, nva_release_fn);
    nva_status (*event_)(nva_node, nva_event_fn, void *, nva_release_fn);
    nva_status (*bool_event_)(nva_node, nva_bool_event_fn, void *, nva_release_fn);
    nva_status (*f64_event_)(nva_node, nva_f64_event_fn, void *, nva_release_fn);
    nva_status (*string_event_)(nva_node, nva_string_event_fn, void *, nva_release_fn);
    nva_status (*strings_event_)(nva_node, nva_strings_event_fn, void *, nva_release_fn);
    nva_status (*task_)(nva_app, nva_task_fn, void *, nva_release_fn);
    nva_status (*paste_)(nva_app, nva_text_fn, void *, nva_release_fn);
    nva_effect (*effect_)(nva_node, const nva_signal *, size_t, nva_task_fn, void *,
            nva_release_fn);
    nva_status (*cells_)(nva_node, size_t, nva_cells_fn, nva_keys_fn, nva_find_fn, void *,
            nva_release_fn);
    nva_status (*rows_)(nva_node, size_t, nva_list_row_fn, nva_keys_fn, nva_find_fn, void *,
            nva_release_fn);
    nva_status (*parts_)(nva_node, nva_parts_fn, void *, nva_release_fn);
    nva_status (*part_)(nva_value, const char *, size_t, const char *, size_t, double, double,
            double, double);
} nativane_function;

typedef struct {
    /* The name in JavaScript. */
    const char *name;
    nativane_shape shape;
    nativane_function function;
} nativane_entry;

extern const nativane_entry nativane_entries[];
extern const size_t nativane_entry_count;

#endif
