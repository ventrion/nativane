/* The clipboard: what an application gives to it and gets, and when. Without a screen it is
   one that belongs to the application, so no other program sees it. */
#include "../support.h"

static struct {
    nva_app app;
    nva_node window;
    struct counts first, second;
    char found[100];
    int errors;
    nva_status status;
    char message[200];
} at;

static void note(void *user_data, const char *text, size_t length)
{
    struct data *data = user_data;
    CHECK(strlen(text) == length);
    snprintf(at.found, sizeof at.found, "%s", text);
    data->counts->calls++;
}

static void on_error(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data;
    (void)is_returned;
    at.errors++;
    at.status = status;
    snprintf(at.message, sizeof at.message, "%s", nva_last_error_message());
}

static void start(void)
{
    memset(&at, 0, sizeof at);
    at.app = test_app();
    at.window = nva_window_new(at.app);
    CHECK(nva_app_on_error(at.app, on_error, NULL, NULL) == NVA_OK);
}

static nva_status paste(struct counts *counts)
{
    return nva_app_paste_text(at.app, note, data_new(counts), data_release);
}

static void copy_and_ask(void)
{
    CHECK(nva_test_set_clipboard(at.app, "of another", NULL) == NVA_OK);
    CHECK(paste(&at.first) == NVA_OK);
    CHECK(nva_app_copy_text(at.app, "not all of this", 7) == NVA_OK);
    /* Neither inside the call nor in this turn. */
    CHECK(at.first.calls == 0);
    CHECK_TEXT(nva_test_clipboard(at.app), "of another");
}

static void the_answer_is_there(void)
{
    if (!shown_by_now(at.first.calls == 1))
        return;
    CHECK(at.first.releases == 1);
    CHECK_TEXT(at.found, "of another");
    CHECK_TEXT(nva_test_clipboard(at.app), "not all");
    CHECK(nva_test_set_clipboard(at.app, "a\r\nb\rc", NULL) == NVA_OK);
    CHECK(paste(&at.second) == NVA_OK);
}

static void it_has_line_breaks_as_the_library_does(void)
{
    if (!shown_by_now(at.second.calls == 1))
        return;
    CHECK(at.second.releases == 1);
    CHECK_TEXT(at.found, "a\nb\nc");
    CHECK(nva_app_quit(at.app) == NVA_OK);
}

static void a_text_is_copied_and_pasted(void)
{
    start();
    RUN_STEPS(at.app, copy_and_ask, the_answer_is_there, it_has_line_breaks_as_the_library_does);
    CHECK(at.errors == 0);
}

static void ask_the_refused(void)
{
    CHECK(nva_test_set_clipboard(at.app, "secret", "it is in use") == NVA_OK);
    CHECK(paste(&at.first) == NVA_OK);
}

static void it_is_empty_and_an_error(void)
{
    if (!shown_by_now(at.errors == 1))
        return;
    CHECK(at.first.calls == 1);
    CHECK_TEXT(at.found, "");
    CHECK(at.status == NVA_ERROR_TURN);
    CHECK_TEXT(at.message, "no text was read from the clipboard: it is in use");
    CHECK(nva_app_copy_text(at.app, "mine", NVA_STRLEN) == NVA_OK);
}

static void so_is_a_copy(void)
{
    if (!shown_by_now(at.errors == 2))
        return;
    CHECK_TEXT(at.message, "the text was not copied to the clipboard: it is in use");
    CHECK_TEXT(nva_test_clipboard(at.app), "secret");
    CHECK(nva_app_quit(at.app) == NVA_OK);
}

static void a_refusal_is_told(void)
{
    start();
    static void (*const steps[])(void) = {ask_the_refused, it_is_empty_and_an_error,
                                          so_is_a_copy};
    struct steps run = {at.app, steps, 3, 0};
    CHECK(nva_app_post(at.app, run_next_step, &run, NULL) == NVA_OK);
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_TURN);
    CHECK(run.next == 3);
}

static void fails(void *user_data, const char *text, size_t length)
{
    note(user_data, text, length);
    CHECK(nva_callback_fail("not that text", NVA_STRLEN) == NVA_OK);
    CHECK(nva_app_quit(at.app) == NVA_OK);
}

static void a_handler_can_fail(void)
{
    start();
    CHECK(nva_app_paste_text(at.app, fails, data_new(&at.first), data_release) == NVA_OK);
    CHECK(nva_app_run(at.app) == NVA_OK);
    CHECK(at.errors == 1 && at.status == NVA_ERROR_CALLBACK && at.first.releases == 1);
    CHECK_TEXT(at.message, "not that text");
}

static void ask_and_quit(void)
{
    CHECK(paste(&at.first) == NVA_OK);
    CHECK(nva_app_copy_text(at.app, "the last", NVA_STRLEN) == NVA_OK);
    CHECK(nva_app_quit(at.app) == NVA_OK);
}

static void the_end_releases_the_handler(void)
{
    start();
    RUN_STEPS(at.app, ask_and_quit);
    CHECK(at.first.calls == 0 && at.first.releases == 1);

    /* The same for one that never ran. */
    start();
    CHECK(paste(&at.first) == NVA_OK);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
    CHECK(at.first.calls == 0 && at.first.releases == 1);
    CHECK_REFUSED(paste(&at.first), NVA_ERROR_ENDED);
    CHECK(at.first.releases == 2);
}

static nva_bool compute(void *user_data)
{
    (void)user_data;
    CHECK_REFUSED(nva_app_copy_text(at.app, "a", 1), NVA_ERROR_STATE);
    CHECK_REFUSED(paste(&at.first), NVA_ERROR_STATE);
    return 1;
}

static void what_computes_cannot_use_it(void)
{
    start();
    CHECK(nva_derived_new(at.app, NULL, 0, compute, NULL, NULL) != 0);
    CHECK(at.errors == 2 && at.first.releases == 1 && at.first.calls == 0);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}

int main(void)
{
    a_text_is_copied_and_pasted();
    a_refusal_is_told();
    a_handler_can_fail();
    the_end_releases_the_handler();
    what_computes_cannot_use_it();
    return 0;
}
