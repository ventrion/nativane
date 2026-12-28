/* Records that stay with the program, and the Table that shows them: what is asked
   for and when, what a callback may do, who learns of a wrong answer, and when the
   functions are released. */

#include "support.h"

/* The records are the texts r0, r1 and so on, some of them changed or gone. */
enum { MOST = 1000 };

struct records {
    struct counts counts;
    char keys[MOST][16];
    size_t count;
    char mark;
    int cells, looked_up, found;
    size_t first, asked, columns;
    /* What a callback does besides, once. */
    void (*besides)(nva_value out);
    /* It answers with one text less. */
    int is_short;
    int has_failed;
    /* The same for the keys and for the search. */
    int is_short_of_keys, has_failed_keys, has_failed_search;
};

static struct {
    nva_app app;
    nva_node window, column, table;
    nva_signal source;
    struct records records, others;
    int errors, returned;
    nva_status status;
    char function[64], message[160];
    /* The keys that the handlers got. */
    char chosen[64];
    size_t count;
    int submits;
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

static void do_besides(struct records *records, nva_value out)
{
    void (*besides)(nva_value) = records->besides;
    records->besides = NULL;
    if (besides != NULL)
        besides(out);
}

/* What the library must not read after the call is freed at once. */
static void cells(void *user_data, size_t first, size_t count, size_t columns, nva_value out)
{
    struct records *records = user_data;
    CHECK(records->counts.releases == 0);
    CHECK(count > 0 && first + count <= records->count);
    records->cells++;
    records->first = first;
    records->asked = count;
    records->columns = columns;
    char (*made)[32] = calloc(count * columns, sizeof *made);
    const char **texts = calloc(count * columns, sizeof *texts);
    CHECK(made != NULL && texts != NULL);
    for (size_t i = 0; i < count * columns; i++) {
        const char *key = records->keys[first + i / columns];
        if (i % columns == 0)
            snprintf(made[i], sizeof made[i], "%s%c", key, records->mark);
        else
            snprintf(made[i], sizeof made[i], "%d", (int)(i % columns));
        texts[i] = made[i];
    }
    do_besides(records, out);
    if (records->has_failed)
        nva_callback_fail("no texts today", NVA_STRLEN);
    nva_status status =
        nva_value_set_strings(out, texts, NULL, count * columns - (size_t)records->is_short);
    CHECK(status == (records->is_short ? NVA_ERROR_VALUE : NVA_OK));
    free(made);
    free(texts);
}

static void keys(void *user_data, size_t first, size_t count, nva_value out)
{
    struct records *records = user_data;
    CHECK(count > 0 && first + count <= records->count);
    records->looked_up += (int)count;
    const char **texts = calloc(count, sizeof *texts);
    CHECK(texts != NULL);
    for (size_t i = 0; i < count; i++)
        texts[i] = records->keys[first + i];
    if (records->has_failed_keys)
        nva_callback_fail("no keys today", NVA_STRLEN);
    nva_status status =
        nva_value_set_strings(out, texts, NULL, count - (size_t)records->is_short_of_keys);
    CHECK(status == (records->is_short_of_keys ? NVA_ERROR_VALUE : NVA_OK));
    free(texts);
}

static void find(void *user_data, const char *const *wanted, const size_t *lengths, size_t count,
                 int64_t *places)
{
    struct records *records = user_data;
    records->found++;
    /* What was written before counts for nothing. */
    if (records->has_failed_search)
        nva_callback_fail("no search today", NVA_STRLEN);
    for (size_t i = 0; i < count; i++) {
        CHECK(strlen(wanted[i]) == lengths[i] && places[i] == -1);
        for (size_t place = 0; place < records->count; place++)
            if (strcmp(records->keys[place], wanted[i]) == 0)
                places[i] = (int64_t)place;
    }
}

static void release(void *user_data)
{
    CHECK(++((struct records *)user_data)->counts.releases == 1);
}

static void fill(struct records *records, size_t count)
{
    memset(records, 0, sizeof *records);
    records->mark = '!';
    records->count = count;
    for (size_t i = 0; i < count; i++)
        snprintf(records->keys[i], sizeof records->keys[i], "r%d", (int)i);
}

static nva_status show(struct records *records)
{
    return nva_table_set_records(at.table, records->count, cells, keys, find, records, release);
}

static void changed(void *user_data, nva_node node, const char *const *texts,
                    const size_t *lengths, size_t count)
{
    (void)user_data;
    CHECK(node == at.table);
    at.count = count;
    at.chosen[0] = '\0';
    for (size_t i = 0; i < count && i < 3; i++) {
        CHECK(strlen(texts[i]) == lengths[i]);
        strcat(strcat(at.chosen, texts[i]), " ");
    }
}

static void submitted(void *user_data, nva_node node)
{
    (void)user_data;
    (void)node;
    at.submits++;
}

static void column(const char *title)
{
    nva_node column = nva_table_column_new(at.app);
    CHECK(nva_table_column_set_text(column, title, NVA_STRLEN) == NVA_OK);
    CHECK(nva_node_append(at.table, column) == NVA_OK);
}

/* Whether what is in view begins like this, without the number of rows in view,
   which each platform decides. */
static int shows(const char *rows, const char *first)
{
    const char *shown = nva_test_rows(at.table);
    const char *view = strstr(shown, "in view");
    int is_there = strncmp(shown, rows, strlen(rows)) == 0 && view != NULL
                   && strncmp(view, first, strlen(first)) == 0;
    if (!is_there)
        fprintf(stderr, "shown: %s\n", shown);
    return is_there;
}

/* ---- One step in each turn ---- */

/* The first step is still before the first batch. */
static void nothing(void)
{
    CHECK(at.records.cells == 0);
}

static void the_first_rows_have_come(void)
{
    /* The platform says which rows are in view when it has laid them out. */
    if (!shown_by_now(strstr(nva_test_rows(at.table), "r0=r0!|1") != NULL))
        return;
    CHECK(at.records.cells >= 1 && at.records.columns == 2);
    CHECK(shows("1000 rows, 0-", "in view, r0=r0!|1, r1=r1!|1"));
    at.records.cells = 0;
    /* One record costs one row, and nothing where it is not held. */
    at.records.mark = '?';
    CHECK(nva_node_update_record(at.table, 1) == NVA_OK);
    CHECK(nva_node_update_record(at.table, 999) == NVA_OK);
}

static void one_has_changed(void)
{
    CHECK(at.records.cells == 1 && at.records.first == 1 && at.records.asked == 1);
    CHECK(shows("1000 rows", "in view, r0=r0!|1, r1=r1?|1, r2=r2!|1"));
    CHECK(nva_test_perform(at.table, "select r1") == NVA_OK);
}

static void one_is_selected(void)
{
    CHECK(at.count == 1);
    CHECK_TEXT(at.chosen, "r1 ");
    CHECK(shows("1000 rows", "in view, r0=r0!|1, *r1=r1?|1"));
    CHECK(nva_test_perform(at.table, "submit") == NVA_OK);
    /* Another order. */
    strcpy(at.records.keys[0], "r1");
    strcpy(at.records.keys[1], "r0");
    at.records.found = 0;
    CHECK(nva_node_reset_records(at.table, 1000) == NVA_OK);
}

static void the_order_has_changed(void)
{
    CHECK(at.submits == 1 && at.records.found == 1);
    CHECK(shows("1000 rows", "in view, *r1=r1?|1, r0=r0?|1"));
    /* No keys but those of the rows are asked for. */
    CHECK(at.records.looked_up < 200);
    CHECK(nva_node_scroll_to(at.table, "r999", NVA_STRLEN) == NVA_OK);
}

static void the_last_is_in_view(void)
{
    if (!shown_by_now(strstr(nva_test_rows(at.table), ", r999=r999?|1") != NULL))
        return;
    /* Fewer records and another view in the same turn. */
    at.records.count = 2;
    CHECK(nva_node_reset_records(at.table, 2) == NVA_OK);
}

static void only_two_are_left(void)
{
    CHECK_TEXT(nva_test_rows(at.table), "2 rows, 0-2 in view, *r1=r1?|1, r0=r0?|1");

    CHECK(at.errors == 0);
    CHECK_REFUSED(nva_node_update_record(at.table, 2), NVA_ERROR_VALUE);
    CHECK_TOLD(1, NVA_ERROR_VALUE, "nva_node_update_record");
    CHECK_REFUSED(nva_node_reset_records(at.table, 100000001), NVA_ERROR_LIMIT);
    CHECK_TOLD(1, NVA_ERROR_LIMIT, "nva_node_reset_records");
    CHECK_REFUSED(nva_node_scroll_to(at.table, "\377", NVA_STRLEN), NVA_ERROR_VALUE);
    CHECK_TOLD(1, NVA_ERROR_VALUE, "nva_node_scroll_to");
    CHECK_REFUSED(nva_node_reset_records(at.window, 1), NVA_ERROR_KIND);
    CHECK_TOLD(1, NVA_ERROR_KIND, "nva_node_reset_records");

    /* What is refused is released, and the present ones stay. */
    fill(&at.others, 1);
    CHECK_REFUSED(nva_table_set_records(at.table, 1, NULL, keys, find, &at.others, release),
                  NVA_ERROR_VALUE);
    CHECK(at.others.counts.releases == 1);
    CHECK_TEXT(nva_last_error_message(), "`cells` is NULL");
    fill(&at.others, 1);
    CHECK_REFUSED(nva_table_set_records(at.table, 1, cells, NULL, find, &at.others, release),
                  NVA_ERROR_VALUE);
    CHECK_TEXT(nva_last_error_message(), "`keys` is NULL");
    fill(&at.others, 1);
    CHECK_REFUSED(
        nva_table_set_records(at.table, 100000001, cells, keys, find, &at.others, release),
        NVA_ERROR_LIMIT);
    CHECK(at.others.counts.releases == 1 && at.records.counts.releases == 0);
    at.errors = 0;

    at.records.has_failed = 1;
    CHECK(nva_node_update_record(at.table, 0) == NVA_OK);
}

static void a_failed_callback_leaves_the_row_empty(void)
{
    CHECK_TOLD(1, NVA_ERROR_CALLBACK, "nva_table_set_records");
    CHECK_TEXT(at.message, "no texts today");
    CHECK(strstr(nva_test_rows(at.table), "r0=r0?|1") != NULL);
    CHECK(strstr(nva_test_rows(at.table), "r1=r1?|1") == NULL);
    at.records.has_failed = 0;
    at.records.is_short = 1;
    CHECK(nva_node_update_record(at.table, 0) == NVA_OK);
}

/* Only reading is allowed in the functions, and a value of another type is refused. */
static void does_what_is_not_allowed(nva_value out)
{
    CHECK_REFUSED(nva_source_changed(at.source), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_node_reset_records(at.table, 1), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_node_update_record(at.table, 0), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_value_set_string(out, "text", NVA_STRLEN), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_value_set_enum(out, NVA_ALIGN_CENTER), NVA_ERROR_KIND);
}

static void too_few_texts_are_an_error(void)
{
    CHECK_TOLD(1, NVA_ERROR_VALUE, "nva_value_set_strings");
    CHECK_TEXT(at.message, "2 texts are asked for, not 1");
    at.records.is_short = 0;
    at.records.besides = does_what_is_not_allowed;
    CHECK(nva_node_update_record(at.table, 0) == NVA_OK);
}

/* The library still uses the ones that it replaces. */
static void replaces_the_records(nva_value out)
{
    (void)out;
    fill(&at.others, 3);
    CHECK(show(&at.others) == NVA_OK);
    CHECK(at.records.counts.releases == 0);
}

static void a_function_only_computes(void)
{
    CHECK_TOLD(5, NVA_ERROR_KIND, "nva_value_set_enum");
    CHECK(strstr(nva_test_rows(at.table), "*r1=r1?|1") != NULL);
    at.records.besides = replaces_the_records;
    CHECK(nva_node_reset_records(at.table, 2) == NVA_OK);
}

static void others_have_taken_their_place(void)
{
    /* One row more, which the platform sees when it lays out. */
    if (!shown_by_now(strstr(nva_test_rows(at.table), "3 rows, 0-3 in view") != NULL))
        return;
    CHECK(at.records.counts.releases == 1);
    CHECK_TEXT(nva_test_rows(at.table), "3 rows, 0-3 in view, r0=r0!|1, *r1=r1!|1, r2=r2!|1");
    /* Without a function that finds keys, the library looks through all. */
    fill(&at.records, 500);
    CHECK(nva_table_set_multiple(at.table, 1) == NVA_OK);
    CHECK(nva_table_set_records(at.table, 500, cells, keys, NULL, &at.records, release) == NVA_OK);
    CHECK(at.others.counts.releases == 1);
}

static void two_are_selected(void)
{
    CHECK(nva_test_perform(at.table, "select r400 r2") == NVA_OK);
}

static void the_library_finds_keys_itself(void)
{
    CHECK(at.records.found == 0 && at.records.looked_up >= 500);
    CHECK_TEXT(at.chosen, "r2 r400 ");
    CHECK(shows("500 rows", "in view, r0=r0!|1, r1=r1!|1, *r2=r2!|1"));
    CHECK(at.errors == 0);
    fill(&at.others, 3);
    at.others.has_failed_keys = 1;
    CHECK(show(&at.others) == NVA_OK);
}

static void failed_keys_leave_the_rows_without_them(void)
{
    CHECK_TOLD(1, NVA_ERROR_CALLBACK, "nva_table_set_records");
    CHECK_TEXT(at.message, "no keys today");
    CHECK_TEXT(nva_test_rows(at.table), "3 rows, 0-3 in view, =r0!|1, =r1!|1, *=r2!|1");
    at.others.has_failed_keys = 0;
    at.others.is_short_of_keys = 1;
    CHECK(nva_node_reset_records(at.table, 3) == NVA_OK);
}

static void too_few_keys_are_an_error(void)
{
    CHECK_TOLD(1, NVA_ERROR_VALUE, "nva_value_set_strings");
    CHECK_TEXT(at.message, "3 texts are asked for, not 2");
    CHECK_TEXT(nva_test_rows(at.table), "3 rows, 0-3 in view, =r0!|1, =r1!|1, *=r2!|1");
    at.others.is_short_of_keys = 0;
    at.others.has_failed_search = 1;
    CHECK(nva_node_reset_records(at.table, 3) == NVA_OK);
}

static void a_failed_search_selects_nothing(void)
{
    CHECK_TOLD(1, NVA_ERROR_CALLBACK, "nva_table_set_records");
    CHECK_TEXT(at.message, "no search today");
    CHECK_TEXT(nva_test_rows(at.table), "3 rows, 0-3 in view, r0=r0!|1, r1=r1!|1, r2=r2!|1");
    /* With the node its functions go. */
    CHECK(nva_node_destroy(at.table) == NVA_OK);
}

static void they_go_with_the_table(void)
{
    CHECK(at.records.counts.releases == 1 && at.others.counts.releases == 1);
    CHECK_REFUSED(nva_node_reset_records(at.table, 1), NVA_ERROR_HANDLE);
    CHECK(nva_node_close(at.window) == NVA_OK);
}

int main(void)
{
    at.app = test_app();
    CHECK(nva_app_on_error(at.app, on_error, NULL, NULL) == NVA_OK);
    at.window = nva_window_new(at.app);
    at.column = nva_column_new(at.app);
    at.table = nva_table_new(at.app);
    if (nva_test_is_unfinished(at.table)) {
        CHECK(nva_app_destroy(at.app) == NVA_OK);
        return 0;
    }
    at.source = nva_source_new(at.app);
    column("Name");
    column("Number");
    CHECK(nva_node_append(at.column, at.table) == NVA_OK);
    CHECK(nva_node_append(at.window, at.column) == NVA_OK);
    CHECK(nva_table_on_change(at.table, changed, NULL, NULL) == NVA_OK);
    CHECK(nva_table_on_submit(at.table, submitted, NULL, NULL) == NVA_OK);
    fill(&at.records, MOST);
    CHECK(show(&at.records) == NVA_OK);
    /* Nothing runs before the turn. */
    CHECK(at.records.cells == 0);
    RUN_STEPS(at.app, nothing, the_first_rows_have_come, one_has_changed, one_is_selected,
              the_order_has_changed, the_last_is_in_view, only_two_are_left,
              a_failed_callback_leaves_the_row_empty, too_few_texts_are_an_error,
              a_function_only_computes, others_have_taken_their_place,
              two_are_selected, the_library_finds_keys_itself,
              failed_keys_leave_the_rows_without_them, too_few_keys_are_an_error,
              a_failed_search_selects_nothing, they_go_with_the_table);
    return 0;
}
