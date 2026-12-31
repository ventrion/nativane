/* The parts of the widget in a NativeHost, of which the program tells an agent: when it is
   asked, what is refused, who learns of a failure, and when the function is released. */

#include "support.h"

struct teller {
    struct counts counts;
    int asked;
    void (*tell)(nva_value out);
};

static struct {
    nva_app app;
    nva_node window, host;
    struct teller first, second;
    int errors;
    nva_status status;
    char function[64], clicked[16];
} at;

static void on_error(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data;
    (void)is_returned;
    at.errors++;
    at.status = status;
    snprintf(at.function, sizeof at.function, "%s", nva_last_error_function());
}

static void parts(void *user_data, nva_value out)
{
    struct teller *teller = user_data;
    teller->asked++;
    teller->tell(out);
}

static void release(void *user_data)
{
    CHECK(++((struct teller *)user_data)->counts.releases == 1);
}

static void clicked(void *user_data, nva_node node, const char *name, size_t length)
{
    (void)user_data;
    CHECK(node == at.host && strlen(name) == length);
    snprintf(at.clicked, sizeof at.clicked, "%s", name);
}

static nva_status add(nva_value out, const char *name, double x, double width)
{
    return nva_value_add_part(out, name, NVA_STRLEN, "text", NVA_STRLEN, x, 0, width, 10);
}

static void two(nva_value out)
{
    CHECK(add(out, "a", 0, 20) == NVA_OK && add(out, "b", 20, 20) == NVA_OK);
}

/* What the inspection complains of is no error of the call. */
static void odd_ones(nva_value out)
{
    CHECK(add(out, "", 0, 20) == NVA_OK && add(out, "wide", 0, -1) == NVA_OK);
    CHECK(add(out, "a", 0, 20) == NVA_OK && add(out, "a", 20, 20) == NVA_OK);
}

static void refused_calls(nva_value out)
{
    CHECK_REFUSED(nva_value_add_part(out, NULL, 3, "", 0, 0, 0, 1, 1), NVA_ERROR_VALUE);
    CHECK_REFUSED(nva_value_add_part(out, "\xff", 1, "", 0, 0, 0, 1, 1), NVA_ERROR_VALUE);
    CHECK_REFUSED(nva_value_set_string(out, "a", 1), NVA_ERROR_KIND);
    /* It only computes. */
    CHECK_REFUSED(nva_source_changed(nva_source_new(at.app)), NVA_ERROR_STATE);
    CHECK(add(out, "a", 0, 20) == NVA_OK);
}

static void failed(nva_value out)
{
    two(out);
    nva_callback_fail("no parts today", NVA_STRLEN);
}

static nva_status tell(struct teller *teller, void (*how)(nva_value))
{
    teller->tell = how;
    return nva_native_host_set_parts(at.host, parts, teller, release);
}

/* The first step is still before the first batch. */
static void nothing(void)
{
}

static void they_are_asked_for_when_somebody_looks(void)
{
    CHECK_TEXT(nva_test_parts(at.host), "nobody tells them");
    CHECK(tell(&at.first, two) == NVA_OK);
    CHECK(at.first.asked == 0);
    CHECK_TEXT(nva_test_parts(at.host), "a=text 0,0,20,10; b=text 20,0,20,10");
    CHECK(at.first.asked == 1);
    CHECK(nva_test_perform(at.host, "part b") == NVA_OK);
}

static void one_was_clicked(void)
{
    CHECK_TEXT(at.clicked, "b");
    CHECK_REFUSED(nva_test_perform(at.host, "part c"), NVA_ERROR_STATE);
    at.errors = 0;
}

static void what_is_wrong_is_left_out(void)
{
    at.first.tell = odd_ones;
    CHECK_TEXT(nva_test_parts(at.host),
               "a=text 0,0,20,10; wrong: a part has no name; wrong: the frame of the part "
               "\"wide\" is none; wrong: several parts have the name \"a\"");
    CHECK(at.errors == 0);
    at.first.tell = refused_calls;
    CHECK_TEXT(nva_test_parts(at.host), "a=text 0,0,20,10");
    CHECK(at.errors == 4);
}

static void a_failed_function_tells_none(void)
{
    at.errors = 0;
    at.first.tell = failed;
    CHECK_TEXT(nva_test_parts(at.host), "");
    CHECK(at.errors == 1 && at.status == NVA_ERROR_CALLBACK);
    CHECK_TEXT(at.function, "nva_native_host_set_parts");
}

static void another_takes_its_place(void)
{
    CHECK_REFUSED(nva_native_host_set_parts(at.window, parts, &at.second, release),
                  NVA_ERROR_KIND);
    CHECK(at.second.counts.releases == 1);
    memset(&at.second, 0, sizeof at.second);
    CHECK(tell(&at.second, two) == NVA_OK);
    CHECK(at.first.counts.releases == 1 && at.second.counts.releases == 0);
    CHECK(nva_native_host_set_parts(at.host, NULL, NULL, NULL) == NVA_OK);
    CHECK(at.second.counts.releases == 1);
    CHECK_TEXT(nva_test_parts(at.host), "nobody tells them");
    memset(&at.second, 0, sizeof at.second);
    CHECK(tell(&at.second, two) == NVA_OK);
}

static void it_goes_with_the_node(void)
{
    CHECK(nva_node_destroy(at.host) == NVA_OK);
    CHECK(at.second.counts.releases == 1);
    CHECK(nva_node_close(at.window) == NVA_OK);
}

int main(void)
{
    at.app = test_app();
    CHECK(nva_app_on_error(at.app, on_error, NULL, NULL) == NVA_OK);
    at.window = nva_window_new(at.app);
    at.host = nva_native_host_new(at.app);
    CHECK(nva_native_host_on_click_part(at.host, clicked, NULL, NULL) == NVA_OK);
    CHECK(nva_node_append(at.window, at.host) == NVA_OK);
    RUN_STEPS(at.app, nothing, they_are_asked_for_when_somebody_looks, one_was_clicked,
              what_is_wrong_is_left_out, a_failed_function_tells_none, another_takes_its_place,
              it_goes_with_the_node);
    return 0;
}
