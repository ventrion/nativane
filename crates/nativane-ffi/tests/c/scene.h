/* An application with one node of each kind of the spec, in a window. */
#ifndef NATIVANE_TEST_SCENE_H
#define NATIVANE_TEST_SCENE_H

#include "every.h"
#include "support.h"

/* KIND_window and so on, the index of the kind in `kinds`. */
enum {
#define KIND(kind, Name, children, focusable) KIND_##kind,
    EVERY_KIND(KIND)
#undef KIND
        KINDS
};

struct kind {
    const char *name;
    size_t children;
    int is_focusable;
    nva_node (*make)(nva_app app);
};

static const struct kind kinds[KINDS] = {
#define KIND(kind, Name, children, focusable) {#Name, children, focusable, nva_##kind##_new},
    EVERY_KIND(KIND)
#undef KIND
};

/* The values of the enums, and the capabilities. */
struct code {
    const char *of, *name;
    int32_t code;
};

static const struct code codes[] = {
#define CODE(Of, Name, constant) {#Of, #Name, constant},
    EVERY_CODE(CODE)
#undef CODE
};

#define COUNT(array) (sizeof(array) / sizeof(array)[0])

struct scene {
    nva_app app;
    /* The Column and the Menu are in the Window, the MenuItem in the Menu, the
       TableColumn in the Table, and the others are in the Column. Those that are shown by
       opening them are not open, as nothing of the Window could be operated then. */
    nva_node nodes[KINDS];
};

static inline struct scene scene_new(void)
{
    struct scene scene;
    scene.app = test_app();
    for (int kind = 0; kind < KINDS; kind++) {
        scene.nodes[kind] = kinds[kind].make(scene.app);
        CHECK(scene.nodes[kind] != 0);
        CHECK_TEXT(nva_test_describe(scene.nodes[kind]), kinds[kind].name);
    }
    CHECK(nva_node_append(scene.nodes[KIND_window], scene.nodes[KIND_column]) == NVA_OK);
    for (int kind = 0; kind < KINDS; kind++)
        if (kind != KIND_window && kind != KIND_dialog && kind != KIND_message
            && kind != KIND_open_dialog && kind != KIND_save_dialog
            && kind != KIND_column && kind != KIND_table_column && kind != KIND_menu
            && kind != KIND_menu_item && kind != KIND_tab)
            CHECK(nva_node_append(scene.nodes[KIND_column], scene.nodes[kind]) == NVA_OK);
    CHECK(nva_node_append(scene.nodes[KIND_table], scene.nodes[KIND_table_column]) == NVA_OK);
    /* The first page is shown, and the second is there to be chosen. */
    nva_node page = nva_tab_new(scene.app);
    CHECK(nva_tab_set_key(page, "W\303\266rter", NVA_STRLEN) == NVA_OK);
    CHECK(nva_node_append(scene.nodes[KIND_tabs], scene.nodes[KIND_tab]) == NVA_OK);
    CHECK(nva_node_append(scene.nodes[KIND_tabs], page) == NVA_OK);
    CHECK(nva_node_append(scene.nodes[KIND_window], scene.nodes[KIND_menu]) == NVA_OK);
    CHECK(nva_node_append(scene.nodes[KIND_menu], scene.nodes[KIND_menu_item]) == NVA_OK);
    return scene;
}

#endif
