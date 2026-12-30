/* Signals, effects, bound properties, and callbacks that fail: what runs when,
   which value counts, who learns of an error, and when a callback is released. */

#include <pthread.h>
#include <unistd.h>

#include "support.h"

/* A callback that counts, and does something more if it is told to. */
struct callback {
    int calls, releases, is_running;
    /* For one that computes a derived signal: what it returns. */
    nva_bool has_changed;
    void (*when_called)(struct callback *, nva_value out);
    void (*when_released)(struct callback *);
};

static void call(struct callback *callback, nva_value out)
{
    CHECK(callback->releases == 0);
    callback->calls++;
    callback->is_running++;
    if (callback->when_called != NULL)
        callback->when_called(callback, out);
    callback->is_running--;
}

static nva_bool on_recompute(void *user_data)
{
    call(user_data, 0);
    return ((struct callback *)user_data)->has_changed;
}

static void on_value(void *user_data, nva_value out)
{
    CHECK(out != 0);
    call(user_data, out);
}

static void on_run(void *user_data)
{
    call(user_data, 0);
}

static void on_event(void *user_data, nva_node node)
{
    CHECK(node != 0);
    call(user_data, 0);
}

static void release(void *user_data)
{
    struct callback *callback = user_data;
    CHECK(callback->is_running == 0);
    CHECK(++callback->releases == 1);
    if (callback->when_released != NULL)
        callback->when_released(callback);
}

/* What every test here has, and the errors that its application was told of. */
static struct {
    nva_app app;
    nva_node window, column, label, button;
    nva_signal source, signal;
    nva_effect effect;
    int number;
    struct callback a, b, c, d;
    int errors, returned;
    nva_status status;
    char function[64], message[128];
} at;

static void on_error(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data;
    at.errors++;
    at.returned += is_returned;
    at.status = status;
    CHECK(nva_last_error() == status);
    snprintf(at.function, sizeof at.function, "%s", nva_last_error_function());
    snprintf(at.message, sizeof at.message, "%s", nva_last_error_message());
}

#define CHECK_TOLD(count, expected_status, expected_function)             \
    do {                                                                  \
        CHECK(at.errors == (count) && at.status == (expected_status));    \
        CHECK_TEXT(at.function, expected_function);                       \
        at.errors = 0;                                                    \
    } while (0)

static void start(void)
{
    memset(&at, 0, sizeof at);
    at.app = test_app();
    at.window = nva_window_new(at.app);
    at.column = nva_column_new(at.app);
    at.label = nva_label_new(at.app);
    at.button = nva_button_new(at.app);
    at.source = nva_source_new(at.app);
    at.a.has_changed = at.b.has_changed = at.c.has_changed = at.d.has_changed = 1;
    CHECK(at.source != 0);
    CHECK(nva_node_append(at.window, at.column) == NVA_OK);
    CHECK(nva_node_append(at.column, at.label) == NVA_OK);
    CHECK(nva_node_append(at.column, at.button) == NVA_OK);
    CHECK(nva_app_on_error(at.app, on_error, NULL, NULL) == NVA_OK);
}

static void nothing(void)
{
}

static void change(void)
{
    CHECK(nva_source_changed(at.source) == NVA_OK);
    at.number++;
}

static void quit(void)
{
    CHECK(nva_app_quit(at.app) == NVA_OK);
}

static nva_status bind_text(struct callback *callback)
{
    return nva_label_bind_text(at.label, &at.source, 1, on_value, callback, release);
}

static nva_signal derive(struct callback *callback)
{
    return nva_derived_new(at.app, &at.source, 1, on_recompute, callback, release);
}

static nva_effect effect(struct callback *callback)
{
    return nva_effect_new(at.label, &at.source, 1, on_run, callback, release);
}

/* ---- What runs when ---- */

static struct {
    int half, twice, sum, runs_of_half, runs_of_sum, effects_of_half, effects_of_sum;
    nva_signal of_half, of_twice, of_sum;
    char text[32];
} graph;

static nva_bool store(int *value, int next)
{
    nva_bool has_changed = *value != next;
    *value = next;
    return has_changed;
}

static nva_bool compute_half(void *user_data)
{
    (void)user_data;
    graph.runs_of_half++;
    return store(&graph.half, at.number / 2);
}

static nva_bool compute_twice(void *user_data)
{
    (void)user_data;
    return store(&graph.twice, at.number * 2);
}

static nva_bool compute_sum(void *user_data)
{
    (void)user_data;
    graph.runs_of_sum++;
    /* Never of an old and a new one. */
    CHECK(graph.half == at.number / 2 && graph.twice == at.number * 2);
    return store(&graph.sum, graph.half + graph.twice);
}

static void on_half(void *user_data)
{
    (void)user_data;
    graph.effects_of_half++;
}

static void on_sum(void *user_data)
{
    (void)user_data;
    graph.effects_of_sum++;
    CHECK(graph.sum == at.number / 2 + at.number * 2);
}

static void sum_as_text(void *user_data, nva_value out)
{
    (void)user_data;
    snprintf(graph.text, sizeof graph.text, "%d", graph.sum);
    CHECK(nva_value_set_string(out, graph.text, NVA_STRLEN) == NVA_OK);
}

static void check_1(void)
{
    /* Half of 1 is that of 0, so what follows only this does not run. */
    CHECK(graph.runs_of_half == 2 && graph.effects_of_half == 1);
    CHECK(graph.runs_of_sum == 2 && graph.effects_of_sum == 2);
    CHECK_TEXT(nva_test_property(at.label, "text"), "String(\"2\")");
}

static void change_twice_and_read(void)
{
    change();
    change();
    CHECK(graph.runs_of_sum == 2);
    CHECK(nva_signal_refresh(graph.of_sum) == NVA_OK);
    CHECK(graph.runs_of_sum == 3 && graph.sum == 7);
    CHECK(nva_signal_refresh(graph.of_sum) == NVA_OK && graph.runs_of_sum == 3);
}

static void check_3(void)
{
    CHECK(graph.runs_of_half == 3 && graph.effects_of_half == 2);
    CHECK(graph.runs_of_sum == 3 && graph.effects_of_sum == 3);
    CHECK_TEXT(nva_test_property(at.label, "text"), "String(\"7\")");
}

static void each_value_is_computed_once_and_in_order(void)
{
    start();
    memset(&graph, 0, sizeof graph);
    graph.of_half = nva_derived_new(at.app, &at.source, 1, compute_half, NULL, NULL);
    graph.of_twice = nva_derived_new(at.app, &at.source, 1, compute_twice, NULL, NULL);
    const nva_signal both[] = {graph.of_half, graph.of_twice};
    graph.of_sum = nva_derived_new(at.app, both, 2, compute_sum, NULL, NULL);
    CHECK(graph.of_sum != 0);
    CHECK(nva_effect_new(at.label, &graph.of_half, 1, on_half, NULL, NULL) != 0);
    CHECK(nva_effect_new(at.label, &graph.of_sum, 1, on_sum, NULL, NULL) != 0);
    CHECK(nva_label_bind_text(at.label, &graph.of_sum, 1, sum_as_text, NULL, NULL) == NVA_OK);
    CHECK_TEXT(nva_test_property(at.label, "text"), "String(\"0\")");
    RUN_STEPS(at.app, nothing, change, check_1, change_twice_and_read, check_3, quit);
    CHECK(at.errors == 0);
}

/* ---- Which value counts ---- */

static nva_value last_out;

static void passes_two(struct callback *callback, nva_value out)
{
    (void)callback;
    CHECK(nva_value_set_string(out, "first", NVA_STRLEN) == NVA_OK);
    CHECK(nva_value_set_string(out, "second", NVA_STRLEN) == NVA_OK);
}

static void passes_nothing(struct callback *callback, nva_value out)
{
    (void)callback;
    last_out = out;
}

/* Each is refused at once, and what was passed before stays. */
static void passes_wrong_ones(struct callback *callback, nva_value out)
{
    (void)callback;
    CHECK(nva_value_set_string(out, "right", NVA_STRLEN) == NVA_OK);
    CHECK_REFUSED(nva_value_set_bool(out, 1), NVA_ERROR_KIND);
    CHECK_TOLD(1, NVA_ERROR_KIND, "nva_value_set_bool");
    CHECK_REFUSED(nva_value_set_f64(out, 1), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_value_set_length(out, 1), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_value_set_insets(out, 1, 1, 1, 1), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_value_set_enum(out, NVA_ALIGN_CENTER), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_value_set_strings(out, NULL, NULL, 0), NVA_ERROR_KIND);
    CHECK_REFUSED(nva_value_set_string(out, "\377", 1), NVA_ERROR_VALUE);
    /* The one before it has returned. */
    CHECK(last_out != out);
    CHECK_REFUSED(nva_value_set_string(last_out, "", 0), NVA_ERROR_HANDLE);
    CHECK_TOLD(7, NVA_ERROR_HANDLE, "nva_value_set_string");
}

static void passes_and_fails(struct callback *callback, nva_value out)
{
    (void)callback;
    CHECK(nva_value_set_string(out, "not this", NVA_STRLEN) == NVA_OK);
    CHECK(nva_callback_fail("no value", NVA_STRLEN) == NVA_OK);
    CHECK(at.errors == 0);
}

/* One callback inside the other. Each has its own value. */
static void binds_another(struct callback *callback, nva_value out)
{
    at.b.when_called = passes_two;
    if (callback->calls == 4)
        CHECK(nva_window_bind_title(at.window, &at.source, 1, on_value, &at.b, release) == NVA_OK);
    CHECK(nva_value_set_string(out, "outer", NVA_STRLEN) == NVA_OK);
}

/* Sets the value of the one that it was called inside of. */
static void sets_the_outer_value(struct callback *callback, nva_value out)
{
    (void)callback;
    CHECK(nva_value_set_string(last_out, "from inside", NVA_STRLEN) == NVA_OK);
    CHECK(nva_value_set_string(out, "the title", NVA_STRLEN) == NVA_OK);
}

static void binds_one_that_sets_its_value(struct callback *callback, nva_value out)
{
    (void)callback;
    last_out = out;
    at.b.when_called = sets_the_outer_value;
    CHECK(nva_window_bind_title(at.window, &at.source, 1, on_value, &at.b, release) == NVA_OK);
}

static void check_text(const char *expected)
{
    char text[64];
    snprintf(text, sizeof text, "String(\"%s\")", expected);
    CHECK_TEXT(nva_test_property(at.label, "text"), text);
}

static void then_nothing(void)
{
    check_text("second");
    at.a.when_called = passes_nothing;
    change();
}

static void then_wrong_ones(void)
{
    check_text("second");
    at.a.when_called = passes_wrong_ones;
    change();
}

static void then_binds(void)
{
    check_text("right");
    at.a.when_called = binds_another;
    change();
}

static void then_fails(void)
{
    check_text("outer");
    CHECK_TEXT(nva_test_property(at.window, "title"), "String(\"second\")");
    CHECK(at.b.calls == 1 && at.errors == 0);
    at.a.when_called = passes_and_fails;
    change();
}

static void then_works_again(void)
{
    check_text("outer");
    CHECK_TOLD(1, NVA_ERROR_CALLBACK, "nva_label_bind_text");
    CHECK_TEXT(at.message, "no value");
    CHECK(at.returned == 8);
    at.a.when_called = passes_two;
    change();
}

static void then_is_set(void)
{
    check_text("second");
    CHECK(at.a.releases == 0);
    CHECK(nva_label_set_text(at.label, "set", NVA_STRLEN) == NVA_OK);
    CHECK(at.a.releases == 1);
    change();
}

static void then_stays(void)
{
    check_text("set");
    quit();
}

static void the_last_value_counts(void)
{
    start();
    at.a.when_called = passes_two;
    CHECK(bind_text(&at.a) == NVA_OK);
    check_text("second");
    RUN_STEPS(at.app, nothing, then_nothing, then_wrong_ones, then_binds, then_fails,
              then_works_again, then_is_set, then_stays);
    CHECK(at.a.calls == 6 && at.b.releases == 1);
}

/* ---- A list that is refused ---- */

static nva_node select_of_the_list;

static void passes_options(struct callback *callback, nva_value out)
{
    static const char *const different[] = {"A4", "Letter"};
    static const char *const equal[] = {"Legal", "Legal"};
    if (callback->calls == 1)
        CHECK(nva_value_set_strings(out, different, NULL, 2) == NVA_OK);
    else
        CHECK_REFUSED(nva_value_set_strings(out, equal, NULL, 2), NVA_ERROR_VALUE);
}

static void check_options(void)
{
    CHECK_TEXT(nva_test_property(select_of_the_list, "options"),
               "Strings(Strings([\"A4\", \"Letter\"]))");
}

static void then_passes_equal_ones(void)
{
    check_options();
    change();
}

static void then_keeps_the_old_list(void)
{
    CHECK_TOLD(1, NVA_ERROR_VALUE, "nva_value_set_strings");
    CHECK(at.a.calls == 2);
    check_options();
    quit();
}

static void equal_texts_of_a_signal_leave_the_list_as_it_is(void)
{
    start();
    select_of_the_list = nva_select_new(at.app);
    CHECK(nva_node_append(at.column, select_of_the_list) == NVA_OK);
    at.a.when_called = passes_options;
    CHECK(nva_select_bind_options(select_of_the_list, &at.source, 1, on_value, &at.a, release)
          == NVA_OK);
    RUN_STEPS(at.app, nothing, then_passes_equal_ones, then_keeps_the_old_list);
}

/* ---- What a callback may call ---- */

static void refuse_the_end(void)
{
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_destroy(at.app), NVA_ERROR_STATE);
    CHECK_TOLD(1, NVA_ERROR_STATE, "nva_app_destroy");
}

static void uses_all_but_a_source(struct callback *callback, nva_value out)
{
    (void)callback;
    (void)out;
    refuse_the_end();
    CHECK_REFUSED(nva_source_changed(at.source), NVA_ERROR_STATE);
    CHECK_TOLD(1, NVA_ERROR_STATE, "nva_source_changed");
    nva_signal other = nva_source_new(at.app);
    CHECK(nva_signal_release(other) == NVA_OK);
    CHECK(nva_node_destroy(nva_label_new(at.app)) == NVA_OK);
}

/* As a handler may. A value that changes its own signal is computed again. */
static void uses_everything(struct callback *callback, nva_value out)
{
    refuse_the_end();
    if (callback->calls == 1)
        change();
    if (out != 0)
        CHECK(nva_value_set_string(out, at.number == 0 ? "old" : "new", NVA_STRLEN) == NVA_OK);
}

static void check_calls(void)
{
    /* The effect has changed the source too, so everything ran once more. */
    check_text("new");
    CHECK(at.a.calls >= 2 && at.b.calls >= 2 && at.c.calls >= 2);
    quit();
}

static void use_the_application(void)
{
    at.a.when_called = uses_all_but_a_source;
    at.b.when_called = at.c.when_called = uses_everything;
    CHECK(derive(&at.a) != 0);
    CHECK(bind_text(&at.b) == NVA_OK);
    CHECK(effect(&at.c) != 0);
}

static void a_callback_may_call_what_the_contract_says(void)
{
    start();
    use_the_application();
    /* The refused calls count as those that build the interface. */
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_INTERFACE);
    CHECK(at.a.releases == 1 && at.b.releases == 1 && at.c.releases == 1 && at.c.calls == 0);

    /* In a turn they do not prevent the start. */
    start();
    RUN_STEPS(at.app, nothing, use_the_application, nothing, check_calls);
    CHECK(at.a.releases == 1 && at.b.releases == 1 && at.c.releases == 1);
}

static void an_inner_callback_may_set_the_outer_value(void)
{
    start();
    at.a.when_called = binds_one_that_sets_its_value;
    CHECK(bind_text(&at.a) == NVA_OK);
    check_text("from inside");
    CHECK_TEXT(nva_test_property(at.window, "title"), "String(\"the title\")");
    CHECK(at.errors == 0);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}

/* ---- Callbacks that fail ---- */

static void says_so(struct callback *callback, nva_value out)
{
    (void)callback;
    (void)out;
    int before = at.errors;
    CHECK(nva_callback_fail("Gr\303\274\303\237e\377 and more", 9) == NVA_OK);
    /* The first one is the cause, and nobody is told yet. */
    CHECK(nva_callback_fail("second", NVA_STRLEN) == NVA_OK);
    CHECK(at.errors == before);
}

static void release_says_so(struct callback *callback)
{
    says_so(callback, 0);
}

static void check_failure(const char *function)
{
    CHECK_TEXT(at.message, "Gr\303\274\303\237e\357\277\275 ");
    CHECK(at.returned == 0);
    CHECK_TOLD(1, NVA_ERROR_CALLBACK, function);
}

static void click(void)
{
    CHECK(nva_test_perform(at.button, "click") == NVA_OK);
}

static void a_handler_has_failed(void)
{
    check_failure("nva_button_on_click");
    CHECK(nva_app_post(at.app, on_run, &at.b, release) == NVA_OK);
}

static void a_task_has_failed(void)
{
    check_failure("nva_app_post");
    at.c.when_called = NULL;
    at.signal = derive(&at.c);
    CHECK(at.signal != 0);
    CHECK(nva_effect_new(at.label, &at.signal, 1, on_run, &at.d, release) != 0);
}

static void change_what_fails(void)
{
    CHECK(at.errors == 0 && at.d.calls == 1);
    at.c.when_called = says_so;
    change();
    CHECK(nva_signal_refresh(at.signal) == NVA_OK);
    check_failure("nva_derived_new");
}

static void change_it_again(void)
{
    /* It returned that it has changed, which does not count. */
    CHECK(at.c.calls == 2 && at.d.calls == 1 && at.errors == 0);
    at.c.when_called = NULL;
    at.d.when_called = says_so;
    change();
}

static void an_effect_has_failed(void)
{
    CHECK(at.c.calls == 3 && at.d.calls == 2);
    check_failure("nva_effect_new");
    at.a.when_released = release_says_so;
    CHECK(nva_button_on_click(at.button, NULL, NULL, NULL) == NVA_OK);
    /* No call returns it, but it is the last error. */
    check_failure("nva_button_on_click");
    CHECK(nva_last_error() == NVA_ERROR_CALLBACK);
    quit();
}

static void every_callback_can_say_that_it_has_failed(void)
{
    CHECK_REFUSED(nva_callback_fail("outside", NVA_STRLEN), NVA_ERROR_STATE);
    start();
    at.a.when_called = at.b.when_called = says_so;
    CHECK(nva_button_on_click(at.button, on_event, &at.a, release) == NVA_OK);
    RUN_STEPS(at.app, nothing, click, a_handler_has_failed, nothing, a_task_has_failed, nothing,
              change_what_fails, change_it_again, an_effect_has_failed);
    CHECK(at.a.releases == 1 && at.b.releases == 1 && at.c.releases == 1 && at.d.releases == 1);
}

static void fails_itself(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)status;
    (void)is_returned;
    ++*(int *)user_data;
    CHECK(nva_callback_fail(NULL, 0) == NVA_OK);
}

static void a_failure_prevents_the_start(void)
{
    /* The first value of a signal has to be there, so the call fails. */
    start();
    at.a.when_called = says_so;
    CHECK(derive(&at.a) == 0);
    CHECK(at.returned == 1 && at.a.calls == 1 && at.a.releases == 1);
    CHECK_TOLD(1, NVA_ERROR_CALLBACK, "nva_derived_new");
    CHECK(nva_last_error() == NVA_ERROR_CALLBACK);
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_INTERFACE);

    /* A property has a value without it. */
    start();
    at.a.when_called = says_so;
    CHECK(bind_text(&at.a) == NVA_OK);
    check_failure("nva_label_bind_text");
    CHECK(at.a.releases == 0);
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_INTERFACE);
    CHECK(strstr(nva_last_error_message(), "nva_label_bind_text: Gr") != NULL);
    CHECK(at.a.releases == 1);

    /* The handler for errors is not told of its own, which are printed. */
    int calls = 0;
    start();
    CHECK(nva_app_on_error(at.app, fails_itself, &calls, NULL) == NVA_OK);
    CHECK_REFUSED(nva_label_set_width(at.label, -2), NVA_ERROR_VALUE);
    CHECK(calls == 1);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}

static void fails_then_binds(struct callback *callback, nva_value out)
{
    (void)callback;
    CHECK(nva_callback_fail("outer", NVA_STRLEN) == NVA_OK);
    at.b.when_called = passes_two;
    CHECK(nva_window_bind_title(at.window, &at.source, 1, on_value, &at.b, release) == NVA_OK);
    CHECK(nva_value_set_string(out, "not this", NVA_STRLEN) == NVA_OK);
}

static void a_failure_survives_a_callback_inside(void)
{
    start();
    at.a.when_called = fails_then_binds;
    CHECK(bind_text(&at.a) == NVA_OK);
    CHECK_TEXT(at.message, "outer");
    CHECK_TOLD(1, NVA_ERROR_CALLBACK, "nva_label_bind_text");
    check_text("");
    CHECK_TEXT(nva_test_property(at.window, "title"), "String(\"second\")");
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}

/* What the second application of a test was told. */
static struct {
    nva_app app;
    int errors;
    char message[64];
} other;

static void on_other_error(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data;
    (void)is_returned;
    CHECK(status == NVA_ERROR_CALLBACK);
    other.errors++;
    snprintf(other.message, sizeof other.message, "%s", nva_last_error_message());
}

static void fails_as_the_second(struct callback *callback, nva_value out)
{
    (void)callback;
    (void)out;
    CHECK(nva_callback_fail("of the second", NVA_STRLEN) == NVA_OK);
}

static void fails_around_the_second(struct callback *callback, nva_value out)
{
    (void)callback;
    (void)out;
    CHECK(nva_callback_fail("of the first", NVA_STRLEN) == NVA_OK);
    nva_node label = nva_label_new(other.app);
    nva_signal source = nva_source_new(other.app);
    at.b.when_called = fails_as_the_second;
    CHECK(nva_label_bind_text(label, &source, 1, on_value, &at.b, release) == NVA_OK);
}

static void each_application_is_told_of_its_own_callbacks(void)
{
    start();
    memset(&other, 0, sizeof other);
    other.app = test_app();
    CHECK(nva_app_on_error(other.app, on_other_error, NULL, NULL) == NVA_OK);
    at.a.when_called = fails_around_the_second;
    CHECK(bind_text(&at.a) == NVA_OK);
    CHECK_TEXT(at.message, "of the first");
    CHECK_TOLD(1, NVA_ERROR_CALLBACK, "nva_label_bind_text");
    CHECK(other.errors == 1);
    CHECK_TEXT(other.message, "of the second");
    CHECK(nva_app_destroy(other.app) == NVA_OK);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}

static void fails_in_release(void *user_data)
{
    *(nva_status *)user_data = nva_callback_fail("on the other thread", NVA_STRLEN);
}

static void *posts_nothing(void *user_data)
{
    CHECK_REFUSED(nva_app_post(at.app, NULL, user_data, fails_in_release), NVA_ERROR_VALUE);
    return NULL;
}

static void a_release_on_another_thread_that_fails_is_printed(void)
{
    start();
    FILE *printed = tmpfile();
    CHECK(printed != NULL);
    int stderr_before = dup(STDERR_FILENO);
    CHECK(stderr_before >= 0 && dup2(fileno(printed), STDERR_FILENO) >= 0);
    nva_status failed = -1;
    pthread_t thread;
    int started = pthread_create(&thread, NULL, posts_nothing, &failed);
    if (started == 0)
        pthread_join(thread, NULL);
    CHECK(dup2(stderr_before, STDERR_FILENO) >= 0);
    close(stderr_before);

    char text[256] = {0};
    rewind(printed);
    CHECK(fread(text, 1, sizeof text - 1, printed) > 0);
    fclose(printed);
    CHECK(started == 0 && failed == NVA_OK);
    CHECK(strstr(text, "nva_app_post") != NULL && strstr(text, "on the other thread") != NULL);
    CHECK(at.errors == 0);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}

/* ---- When a callback is released ---- */

static void a_release_runs_once_in_every_case(void)
{
    struct callback bound = {0}, again = {0}, destroyed = {0}, freed = {0}, ends = {0},
                    below = {.has_changed = 1}, above = {.has_changed = 1}, ended = {0},
                    detached = {0};
    start();
    CHECK(bind_text(&bound) == NVA_OK);
    CHECK(bind_text(&again) == NVA_OK && bound.releases == 1 && again.releases == 0);
    nva_effect first = effect(&freed);
    CHECK(effect(&destroyed) != 0);
    CHECK(nva_effect_release(first) == NVA_OK && freed.releases == 1);
    CHECK_REFUSED(nva_effect_release(first), NVA_ERROR_HANDLE);
    CHECK(nva_node_destroy(at.label) == NVA_OK);
    CHECK(again.releases == 1 && destroyed.releases == 1);

    /* A signal stays for those that depend on it, whatever is released first. */
    nva_signal low = derive(&below);
    nva_signal high = nva_derived_new(at.app, &low, 1, on_recompute, &above, release);
    CHECK(nva_signal_release(low) == NVA_OK && nva_signal_release(at.source) == NVA_OK);
    CHECK_REFUSED(nva_signal_refresh(low), NVA_ERROR_HANDLE);
    CHECK(below.releases == 0);
    CHECK(nva_node_detach(at.button) == NVA_OK);
    CHECK(nva_button_bind_text(at.button, &high, 1, on_value, &ends, release) == NVA_OK);
    CHECK(nva_signal_release(high) == NVA_OK && above.releases == 0);
    CHECK(nva_button_set_text(at.button, "", 0) == NVA_OK);
    CHECK(ends.releases == 1 && above.releases == 1 && below.releases == 1);

    /* The end of the application, for a signal that nobody has released and for
       one on a node in no window. */
    at.source = nva_source_new(at.app);
    CHECK(derive(&ended) != 0);
    CHECK(nva_effect_new(at.button, NULL, 0, on_run, &detached, release) != 0);
    CHECK(ended.releases == 0 && detached.releases == 0);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
    CHECK(ended.releases == 1 && detached.releases == 1 && detached.calls == 0);
}

/* What callbacks do to themselves, at a time when nothing else may hold them. */

static void sets_its_property(struct callback *callback, nva_value out)
{
    if (callback->calls == 1)
        return;
    CHECK(nva_label_set_text(at.label, "by itself", NVA_STRLEN) == NVA_OK);
    CHECK(nva_value_set_string(out, "too late", NVA_STRLEN) == NVA_OK);
    CHECK(callback->releases == 0);
}

static void releases_its_signal(struct callback *callback, nva_value out)
{
    (void)out;
    if (callback->calls == 2)
        CHECK(nva_signal_release(at.signal) == NVA_OK);
    CHECK(callback->releases == 0);
}

static void releases_its_effect(struct callback *callback, nva_value out)
{
    (void)out;
    if (callback->calls == 2)
        CHECK(nva_effect_release(at.effect) == NVA_OK);
    CHECK(callback->releases == 0);
}

static void destroys_the_label(struct callback *callback, nva_value out)
{
    if (callback->calls == 1)
        return;
    CHECK(nva_node_destroy(at.label) == NVA_OK);
    if (out != 0)
        CHECK(nva_value_set_string(out, "nowhere", NVA_STRLEN) == NVA_OK);
    CHECK(callback->releases == 0);
}

static void all_have_let_go(void)
{
    check_text("by itself");
    CHECK(at.a.calls == 2 && at.a.releases == 1);
    CHECK(at.b.calls == 2 && at.b.releases == 1);
    CHECK(at.c.calls == 2 && at.c.releases == 1);
    memset(&at.a, 0, sizeof at.a);
    at.a.when_called = destroys_the_label;
    CHECK(bind_text(&at.a) == NVA_OK);
    change();
}

static void the_label_is_gone(void)
{
    CHECK_REFUSED(nva_node_detach(at.label), NVA_ERROR_HANDLE);
    CHECK(at.a.calls == 2 && at.a.releases == 1);
    CHECK_TOLD(1, NVA_ERROR_HANDLE, "nva_node_detach");
    quit();
}

static void a_callback_ends_itself(void)
{
    start();
    at.a.when_called = sets_its_property;
    at.b.when_called = releases_its_signal;
    at.c.when_called = releases_its_effect;
    CHECK(bind_text(&at.a) == NVA_OK);
    at.signal = derive(&at.b);
    at.effect = effect(&at.c);
    RUN_STEPS(at.app, nothing, change, all_have_let_go, the_label_is_gone);

    /* In the call that gets it, which then fails. */
    start();
    at.a.when_called = destroys_the_label;
    at.a.calls = 1;
    CHECK_REFUSED(bind_text(&at.a), NVA_ERROR_HANDLE);
    CHECK(at.a.calls == 2 && at.a.releases == 1);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}

static void takes_over(struct callback *callback)
{
    (void)callback;
    CHECK(nva_node_destroy(at.button) == NVA_OK);
    CHECK(bind_text(&at.d) == NVA_OK);
    change();
}

static void a_release_changes_what_has_caused_it(void)
{
    start();
    at.a.when_released = takes_over;
    CHECK(nva_button_bind_text(at.button, &at.source, 1, on_value, &at.b, release) == NVA_OK);
    CHECK(bind_text(&at.a) == NVA_OK && bind_text(&at.c) == NVA_OK);
    /* As if it had been done after the call. */
    CHECK(at.a.releases == 1 && at.b.releases == 1 && at.c.releases == 1 && at.d.releases == 0);
    RUN_STEPS(at.app, nothing, quit);
    CHECK(at.d.calls == 2 && at.d.releases == 1);
}

static void finds_everything_ended(struct callback *callback)
{
    (void)callback;
    CHECK_REFUSED(nva_source_changed(at.source), NVA_ERROR_ENDED);
    CHECK_REFUSED(nva_signal_release(at.source), NVA_ERROR_ENDED);
    CHECK_REFUSED(bind_text(&at.b), NVA_ERROR_ENDED);
    CHECK(derive(&at.c) == 0 && effect(&at.d) == 0);
    CHECK_REFUSED(nva_app_quit(at.app), NVA_ERROR_ENDED);
    CHECK(at.b.releases == 1 && at.c.releases == 1 && at.d.releases == 1);
    /* Printed, as nobody is left to tell. */
    CHECK(nva_callback_fail("the last word", NVA_STRLEN) == NVA_OK);
}

static void a_release_calls_while_the_application_ends(void)
{
    for (int as = 0; as < 3; as++) {
        start();
        at.a.when_released = finds_everything_ended;
        if (as == 0)
            CHECK(derive(&at.a) != 0);
        else if (as == 1)
            CHECK(effect(&at.a) != 0);
        else
            CHECK(bind_text(&at.a) == NVA_OK);
        CHECK(nva_app_destroy(at.app) == NVA_OK);
        CHECK(at.a.releases == 1 && at.errors == 0);
        CHECK(nva_last_error() == NVA_ERROR_CALLBACK);
    }
}

int main(void)
{
    each_value_is_computed_once_and_in_order();
    the_last_value_counts();
    an_inner_callback_may_set_the_outer_value();
    equal_texts_of_a_signal_leave_the_list_as_it_is();
    a_callback_may_call_what_the_contract_says();
    every_callback_can_say_that_it_has_failed();
    a_failure_prevents_the_start();
    a_failure_survives_a_callback_inside();
    each_application_is_told_of_its_own_callbacks();
    a_release_on_another_thread_that_fails_is_printed();
    a_release_runs_once_in_every_case();
    a_callback_ends_itself();
    a_release_changes_what_has_caused_it();
    a_release_calls_while_the_application_ends();
    return 0;
}
