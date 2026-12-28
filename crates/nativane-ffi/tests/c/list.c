/* A List, whose rows the program builds: what a row function may do, what follows its
   record, what is given back with a row, and who learns of a failure. */

#include "support.h"

enum { MOST = 1000 };

struct record {
    char key[16];
    char mark;
    nva_bool is_done;
};

struct records {
    struct counts counts;
    struct record all[MOST];
    size_t count;
    int built, looked_up, found;
    /* What the function that builds a row does besides, once. */
    void (*besides)(nva_signal record, nva_node parent);
    /* The rows with these keys are not built, or fail afterwards. */
    const char *is_empty, *fails;
};

/* What a row remembers: its key, as its place changes. */
struct row {
    struct records *records;
    char key[16];
};

static struct {
    nva_app app;
    nva_node window, column, list, focused;
    nva_signal source;
    struct records records, others;
    /* The memory of the rows that there is. */
    int rows;
    int errors, returned;
    nva_status status;
    char function[64], message[160];
} at;

static void on_error(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data;
    at.errors++;
    at.returned += is_returned;
    at.status = status;
    snprintf(at.function, sizeof at.function, "%s", nva_last_error_function());
    snprintf(at.message, sizeof at.message, "%s", nva_last_error_message());
}

#define CHECK_TOLD(count, expected_status, expected_function)          \
    do {                                                               \
        CHECK(at.errors == (count) && at.status == (expected_status)); \
        CHECK_TEXT(at.function, expected_function);                    \
        at.errors = 0;                                                 \
    } while (0)

static struct record *with_key(struct records *records, const char *key)
{
    for (size_t i = 0; i < records->count; i++)
        if (strcmp(records->all[i].key, key) == 0)
            return &records->all[i];
    return NULL;
}

/* ---- A row ---- */

static struct row *row_new(struct records *records, const char *key)
{
    struct row *row = malloc(sizeof *row);
    CHECK(row != NULL);
    row->records = records;
    strcpy(row->key, key);
    at.rows++;
    return row;
}

static void row_release(void *user_data)
{
    at.rows--;
    free(user_data);
}

static void text_of_row(void *user_data, nva_value out)
{
    struct row *row = user_data;
    struct record *record = with_key(row->records, row->key);
    char text[32];
    /* Never without a record: the row goes first. */
    CHECK(record != NULL);
    snprintf(text, sizeof text, "%s%c", record->key, record->mark);
    CHECK(nva_value_set_string(out, text, NVA_STRLEN) == NVA_OK);
}

static void row_toggled(void *user_data, nva_node node, nva_bool is_on)
{
    struct row *row = user_data;
    struct record *record = with_key(row->records, row->key);
    (void)node;
    CHECK(record != NULL);
    record->is_done = is_on;
    CHECK(nva_node_update_record(at.list, (size_t)(record - row->records->all)) == NVA_OK);
}

static void build(void *user_data, size_t index, nva_signal record, nva_node parent)
{
    struct records *records = user_data;
    CHECK(records->counts.releases == 0);
    CHECK(index < records->count && parent == at.list);
    records->built++;
    const char *key = records->all[index].key;
    if (records->besides != NULL) {
        void (*besides)(nva_signal, nva_node) = records->besides;
        records->besides = NULL;
        besides(record, parent);
    }
    if (records->is_empty != NULL && strcmp(records->is_empty, key) == 0)
        return;
    nva_node box = nva_checkbox_new(at.app);
    CHECK(nva_checkbox_bind_text(box, &record, 1, text_of_row, row_new(records, key), row_release)
          == NVA_OK);
    CHECK(nva_checkbox_on_change(box, row_toggled, row_new(records, key), row_release) == NVA_OK);
    CHECK(nva_node_append(parent, box) == NVA_OK);
    if (records->fails != NULL && strcmp(records->fails, key) == 0)
        nva_callback_fail("no row today", NVA_STRLEN);
}

static void keys(void *user_data, size_t first, size_t count, nva_value out)
{
    struct records *records = user_data;
    CHECK(count > 0 && first + count <= records->count);
    records->looked_up += (int)count;
    const char **texts = calloc(count, sizeof *texts);
    CHECK(texts != NULL);
    for (size_t i = 0; i < count; i++)
        texts[i] = records->all[first + i].key;
    CHECK(nva_value_set_strings(out, texts, NULL, count) == NVA_OK);
    free(texts);
}

static void find(void *user_data, const char *const *wanted, const size_t *lengths, size_t count,
                 int64_t *places)
{
    struct records *records = user_data;
    records->found++;
    for (size_t i = 0; i < count; i++) {
        CHECK(strlen(wanted[i]) == lengths[i] && places[i] == -1);
        struct record *record = with_key(records, wanted[i]);
        if (record != NULL)
            places[i] = record - records->all;
    }
}

static void release(void *user_data)
{
    CHECK(++((struct records *)user_data)->counts.releases == 1);
}

static void fill(struct records *records, size_t count)
{
    memset(records, 0, sizeof *records);
    records->count = count;
    for (size_t i = 0; i < count; i++) {
        snprintf(records->all[i].key, sizeof records->all[i].key, "r%d", (int)i);
        records->all[i].mark = '!';
    }
}

/* Whether what is in view begins like this, without the number of rows in view, which
   each platform decides. */
static int shows(const char *rows, const char *first)
{
    const char *shown = nva_test_rows(at.list);
    const char *view = strstr(shown, "in view");
    return strncmp(shown, rows, strlen(rows)) == 0 && view != NULL
           && strncmp(view, first, strlen(first)) == 0;
}

/* ---- One step in each turn ---- */

/* The first step is still before the first batch. */
static void nothing(void)
{
    CHECK(at.records.built == 0);
}

static void the_first_rows_have_come(void)
{
    if (!shown_by_now(shows("1000 rows, 0-", "in view, 0=r0!, 1=r1!, 2=r2!")))
        return;
    CHECK(at.records.built >= 3 && at.records.built <= 60);
    CHECK(at.rows == 2 * at.records.built);
    /* A record that has changed changes its row, which is not built again. */
    at.records.built = 0;
    at.records.all[1].mark = '?';
    CHECK(nva_node_update_record(at.list, 1) == NVA_OK);
    CHECK(nva_node_update_record(at.list, 999) == NVA_OK);
}

static void one_has_changed(void)
{
    CHECK(at.records.built == 0);
    CHECK(shows("1000 rows", "in view, 0=r0!, 1=r1?, 2=r2!"));
    at.focused = nva_test_child(at.list, 1);
    CHECK(nva_test_perform(at.focused, "toggle") == NVA_OK);
    CHECK(nva_test_perform(at.focused, "focus") == NVA_OK);
}

static void the_user_has_checked_it(void)
{
    if (!shown_by_now(nva_test_is_focused(at.focused)))
        return;
    CHECK(at.records.all[1].is_done);
    /* Another order: the row moves, with its control and the focus. */
    struct record first = at.records.all[0];
    at.records.all[0] = at.records.all[1];
    at.records.all[1] = first;
    at.records.built = at.records.found = 0;
    CHECK(nva_node_reset_records(at.list, 1000) == NVA_OK);
}

static void the_order_has_changed(void)
{
    CHECK(at.records.found == 1 && at.records.built == 0);
    CHECK(shows("1000 rows", "in view, 0=r1?, 1=r0!, 2=r2!"));
    CHECK(nva_test_child(at.list, 0) == at.focused && nva_test_is_focused(at.focused));
    CHECK(nva_node_scroll_to(at.list, "r999", NVA_STRLEN) == NVA_OK);
}

static void the_last_is_in_view(void)
{
    if (!shown_by_now(strstr(nva_test_rows(at.list), ", 999=r999!") != NULL))
        return;
    /* The one with the focus stays, and nothing else that is far away. */
    CHECK(nva_test_child(at.list, 0) == at.focused);
    CHECK(strcmp(nva_test_property(nva_test_child(at.list, 1), "text"), "String(\"r2!\")") != 0);
    CHECK(at.rows <= 2 * 200);
    /* Fewer records, and the row with the focus goes with its record. */
    at.records.all[0] = at.records.all[2];
    at.records.count = 2;
    CHECK(nva_node_reset_records(at.list, 2) == NVA_OK);
}

static void only_two_are_left(void)
{
    if (!shown_by_now(shows("2 rows, 0-2", "in view, 0=r2!, 1=r0!")))
        return;
    CHECK(at.rows == 2 * 2);
    CHECK_REFUSED(nva_node_focus(at.focused), NVA_ERROR_HANDLE);
    at.errors = 0;

    CHECK_REFUSED(nva_node_update_record(at.list, 2), NVA_ERROR_VALUE);
    CHECK_TOLD(1, NVA_ERROR_VALUE, "nva_node_update_record");
    CHECK_REFUSED(nva_node_reset_records(at.list, 100000001), NVA_ERROR_LIMIT);
    CHECK_TOLD(1, NVA_ERROR_LIMIT, "nva_node_reset_records");
    /* Only the library puts rows into a List. */
    nva_node label = nva_label_new(at.app);
    CHECK_REFUSED(nva_node_append(at.list, label), NVA_ERROR_TREE);
    CHECK(nva_node_destroy(label) == NVA_OK);

    /* What is refused is released, and the present ones stay. */
    fill(&at.others, 1);
    CHECK_REFUSED(nva_list_set_records(at.list, 1, NULL, keys, find, &at.others, release),
                  NVA_ERROR_VALUE);
    CHECK_TEXT(nva_last_error_message(), "`row` is NULL");
    CHECK(at.others.counts.releases == 1);
    fill(&at.others, 1);
    CHECK_REFUSED(nva_list_set_records(at.list, 1, build, NULL, find, &at.others, release),
                  NVA_ERROR_VALUE);
    CHECK_TEXT(nva_last_error_message(), "`keys` is NULL");
    fill(&at.others, 1);
    CHECK_REFUSED(nva_list_set_records(at.column, 1, build, keys, find, &at.others, release),
                  NVA_ERROR_KIND);
    fill(&at.others, 1);
    /* Rows of 20 pixels, together no higher than 33554432. */
    CHECK_REFUSED(nva_list_set_records(at.list, 1677722, build, keys, find, &at.others, release),
                  NVA_ERROR_LIMIT);
    CHECK_TEXT(nva_last_error_message(), "a List shows at most 1677721 rows of this height, not "
                                         "1677722");
    CHECK(at.others.counts.releases == 1 && at.records.counts.releases == 0);
    at.errors = 0;

    fill(&at.others, 3);
    at.others.fails = "r1";
    at.others.is_empty = "r2";
    CHECK(nva_list_set_records(at.list, 3, build, keys, NULL, &at.others, release) == NVA_OK);
    CHECK(at.records.counts.releases == 1);
}

static void a_failed_function_leaves_the_row_empty(void)
{
    if (!shown_by_now(shows("3 rows, 0-3", "in view, 0=r0!, 1=?, 2=?")))
        return;
    CHECK_TOLD(1, NVA_ERROR_CALLBACK, "nva_list_set_records");
    CHECK_TEXT(at.message, "no row today");
    /* All that it had made is gone. */
    CHECK(at.rows == 2 && nva_test_child(at.list, 1) == 0);
}

/* ---- An open Dialog that a row has made, whose record goes ---- */

static struct {
    nva_node dialog, label, input;
    int texts;
} asked;

static void text_in_dialog(void *user_data, nva_value out)
{
    asked.texts++;
    text_of_row(user_data, out);
}

static void delete_the_record(void *user_data, nva_node node)
{
    (void)user_data;
    (void)node;
    CHECK(strcmp(at.records.all[0].key, "r0") == 0);
    memmove(at.records.all, at.records.all + 1, --at.records.count * sizeof *at.records.all);
    CHECK(nva_node_reset_records(at.list, at.records.count) == NVA_OK);
}

/* All in it depends on the record, and some of it on another signal as well. */
static void makes_a_dialog(nva_signal record, nva_node parent)
{
    nva_signal both[2];
    (void)parent;
    both[0] = record;
    both[1] = at.source;
    asked.dialog = nva_dialog_new(at.app);
    asked.label = nva_label_new(at.app);
    asked.input = nva_text_input_new(at.app);
    nva_node button = nva_button_new(at.app);
    nva_node column = nva_column_new(at.app);
    CHECK(nva_label_bind_text(asked.label, both, 2, text_in_dialog, row_new(&at.records, "r0"),
                              row_release)
          == NVA_OK);
    CHECK(nva_text_input_bind_value(asked.input, &record, 1, text_in_dialog,
                                    row_new(&at.records, "r0"), row_release)
          == NVA_OK);
    CHECK(nva_button_set_text(button, "Delete", NVA_STRLEN) == NVA_OK);
    CHECK(nva_button_on_click(button, delete_the_record, NULL, NULL) == NVA_OK);
    CHECK(nva_node_append(column, asked.label) == NVA_OK);
    CHECK(nva_node_append(column, asked.input) == NVA_OK);
    CHECK(nva_node_append(column, button) == NVA_OK);
    CHECK(nva_node_append(asked.dialog, column) == NVA_OK);
}

static void a_row_makes_a_dialog(void)
{
    fill(&at.records, 10);
    at.records.besides = makes_a_dialog;
    CHECK(nva_list_set_records(at.list, 10, build, keys, find, &at.records, release) == NVA_OK);
}

static void it_opens(void)
{
    if (!shown_by_now(shows("10 rows, 0-", "in view, 0=r0!")))
        return;
    CHECK(nva_node_open(asked.dialog, at.window) == NVA_OK);
}

static void its_button_deletes_the_record(void)
{
    CHECK_TEXT(nva_test_property(asked.label, "text"), "String(\"r0!\")");
    asked.texts = 0;
    nva_node column = nva_test_child(asked.dialog, 0);
    CHECK(nva_test_perform(nva_test_child(column, 2), "click") == NVA_OK);
}

/* What it shows stays, whatever would have it computed again. */
static void nothing_is_computed_without_a_record(void)
{
    CHECK(at.records.count == 9);
    CHECK_TEXT(nva_test_property(asked.label, "text"), "String(\"r0!\")");
    CHECK(nva_source_changed(at.source) == NVA_OK);
    CHECK(nva_test_perform(asked.input, "type mine") == NVA_OK);
}

static void the_dialog_can_be_closed(void)
{
    CHECK(asked.texts == 0);
    CHECK_TEXT(nva_test_property(asked.label, "text"), "String(\"r0!\")");
    CHECK(nva_node_close(asked.dialog) == NVA_OK);
}

/* A row is one node. */
static void puts_in_two(nva_signal record, nva_node parent)
{
    nva_node first = nva_label_new(at.app), second = nva_label_new(at.app);
    (void)record;
    CHECK(nva_node_append(parent, first) == NVA_OK);
    CHECK_REFUSED(nva_node_append(parent, second), NVA_ERROR_TREE);
}

static void all_of_it_has_gone(void)
{
    if (!shown_by_now(shows("9 rows, 0-9", "in view, 0=r1!")))
        return;
    CHECK(at.rows == 2 * 9 && at.errors == 0);
    fill(&at.others, 3);
    at.others.besides = puts_in_two;
    at.others.is_empty = "r0";
    CHECK(nva_list_set_records(at.list, 3, build, keys, find, &at.others, release) == NVA_OK);
    CHECK(at.records.counts.releases == 1);
}

static void the_first_of_two_is_the_row(void)
{
    if (!shown_by_now(strstr(nva_test_rows(at.list), ", 1=r1!, 2=r2!") != NULL))
        return;
    CHECK_TOLD(1, NVA_ERROR_TREE, "nva_node_append");
    CHECK_TEXT(nva_test_describe(nva_test_child(at.list, 0)), "Label");
    CHECK(nva_test_child(at.list, 3) == 0);
}

/* It builds and reads, and changes nothing. */
static void does_what_is_not_allowed(nva_signal record, nva_node parent)
{
    CHECK_REFUSED(nva_signal_release(record), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_source_changed(record), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_source_changed(at.source), NVA_ERROR_STATE);
    CHECK(nva_source_new(at.app) == 0 && nva_last_error() == NVA_ERROR_STATE);
    CHECK_REFUSED(nva_node_reset_records(parent, 1), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_node_update_record(parent, 0), NVA_ERROR_STATE);
    nva_node inner = nva_list_new(at.app);
    CHECK_REFUSED(nva_node_append(parent, inner), NVA_ERROR_TREE);
    CHECK_TEXT(nva_last_error_message(), "a List cannot be in a row of another List");
}

static void refuses_what_a_row_function_must_not_do(void)
{
    fill(&at.records, MOST);
    at.records.besides = does_what_is_not_allowed;
    CHECK(nva_list_set_records(at.list, MOST, build, keys, NULL, &at.records, release) == NVA_OK);
    CHECK(at.others.counts.releases == 1);
}

static void the_library_finds_keys_itself(void)
{
    if (!shown_by_now(shows("1000 rows, 0-", "in view, 0=r0!, 1=r1!")))
        return;
    CHECK_TOLD(7, NVA_ERROR_TREE, "nva_node_append");
    CHECK(at.records.looked_up < MOST);
    /* Without a function that finds keys, the library looks through all. */
    CHECK(nva_node_scroll_to(at.list, "r500", NVA_STRLEN) == NVA_OK);
}

static void the_one_in_the_middle_is_in_view(void)
{
    if (!shown_by_now(strstr(nva_test_rows(at.list), ", 500=r500!") != NULL))
        return;
    CHECK(at.records.looked_up >= MOST);
    CHECK(at.errors == 0 && at.rows > 0);
    /* With the node all rows go, and what belongs to them. */
    CHECK(nva_node_destroy(at.list) == NVA_OK);
    CHECK(at.rows == 0 && at.records.counts.releases == 1);
    CHECK_REFUSED(nva_node_reset_records(at.list, 1), NVA_ERROR_HANDLE);
    CHECK(nva_node_close(at.window) == NVA_OK);
}

int main(void)
{
    at.app = test_app();
    CHECK(nva_app_on_error(at.app, on_error, NULL, NULL) == NVA_OK);
    at.window = nva_window_new(at.app);
    at.column = nva_column_new(at.app);
    at.list = nva_list_new(at.app);
    if (nva_test_is_unfinished(at.list)) {
        CHECK(nva_app_destroy(at.app) == NVA_OK);
        return 0;
    }
    at.source = nva_source_new(at.app);
    CHECK(nva_window_set_width(at.window, 300) == NVA_OK);
    CHECK(nva_window_set_height(at.window, 200) == NVA_OK);
    CHECK(nva_list_set_row_height(at.list, 20) == NVA_OK);
    CHECK(nva_list_set_grow(at.list, 1) == NVA_OK);
    CHECK(nva_node_append(at.column, at.list) == NVA_OK);
    CHECK(nva_node_append(at.window, at.column) == NVA_OK);
    fill(&at.records, MOST);
    CHECK(nva_list_set_records(at.list, MOST, build, keys, find, &at.records, release) == NVA_OK);
    /* Nothing runs before the turn. */
    CHECK(at.records.built == 0);
    RUN_STEPS(at.app, nothing, the_first_rows_have_come, one_has_changed,
              the_user_has_checked_it, the_order_has_changed, the_last_is_in_view,
              only_two_are_left, a_failed_function_leaves_the_row_empty, a_row_makes_a_dialog,
              it_opens, its_button_deletes_the_record, nothing_is_computed_without_a_record,
              the_dialog_can_be_closed, all_of_it_has_gone, the_first_of_two_is_the_row,
              refuses_what_a_row_function_must_not_do, the_library_finds_keys_itself,
              the_one_in_the_middle_is_in_view);
    return 0;
}
