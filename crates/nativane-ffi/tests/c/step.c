/* An application in steps: the program has a loop of its own, and calls
   nva_app_step in it. */

#include <math.h>
#include <pthread.h>

#include "support.h"

static struct {
    nva_app app;
    nva_node window, button;
    int clicks, closed, errors, released, turns, has_run;
    nva_status last, answer;
    char message[200];
} at;

static void released(void *user_data)
{
    ++*(int *)user_data;
}

static void clicked(void *user_data, nva_node node)
{
    (void)user_data, (void)node;
    at.clicks++;
}

static void closed(void *user_data, nva_node node)
{
    (void)user_data, (void)node;
    at.closed++;
}

static void failed(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data, (void)is_returned;
    at.errors++;
    at.last = status;
    snprintf(at.message, sizeof at.message, "%s", nva_last_error_message());
}

static void has_run(void *user_data)
{
    (void)user_data;
    at.has_run++;
}

/* A window with a button. Five callbacks tell of their release. */
static void start(void)
{
    memset(&at, 0, sizeof at);
    at.app = test_app();
    at.window = nva_window_new(at.app);
    at.button = nva_button_new(at.app);
    CHECK(nva_button_on_click(at.button, clicked, &at.released, released) == NVA_OK);
    CHECK(nva_window_on_closed(at.window, closed, &at.released, released) == NVA_OK);
    CHECK(nva_node_append(at.window, at.button) == NVA_OK);
    CHECK(nva_app_on_error(at.app, failed, &at.released, released) == NVA_OK);
}

static double now(void)
{
    struct timespec time;
    CHECK(timespec_get(&time, TIME_UTC) == TIME_UTC);
    return (double)time.tv_sec * 1000 + (double)time.tv_nsec / 1e6;
}

/* Steps that wait for 20 ms, until this is so. */
#define STEP_UNTIL(condition)                     \
    do {                                          \
        double since_ = now();                    \
        do {                                      \
            CHECK(nva_app_step(at.app, 20) == 1); \
            CHECK(now() - since_ < 10000);        \
        } while (!(condition));                   \
    } while (0)

/* Acts as the user, if the platform shows the button by now. */
static int does(const char *action)
{
    int errors = at.errors;
    if (nva_test_perform(at.button, action) == NVA_OK)
        return 1;
    at.errors = errors;
    return 0;
}

/* Steps until the application has ended, and what the last one returns. */
static nva_status last_step(nva_app app)
{
    double since = now();
    int32_t answer;
    while ((answer = nva_app_step(app, 20)) == 1)
        CHECK(now() - since < 10000);
    return answer;
}

/* ---- From the start to the end ---- */

static void goes_on_until_the_window_has_closed(void)
{
    start();
    CHECK(nva_app_step(at.app, 0) == 1);
    /* Between two steps the program does what it likes. */
    STEP_UNTIL(does("click"));
    STEP_UNTIL(at.clicks == 1);
    CHECK(nva_button_set_text(at.button, "Clicked", NVA_STRLEN) == NVA_OK);
    CHECK_TEXT(nva_test_property(at.button, "text"), "String(\"Clicked\")");

    CHECK(nva_node_close(at.window) == NVA_OK);
    CHECK(last_step(at.app) == NVA_OK);
    CHECK(at.closed == 1 && at.released == 3 && at.errors == 0);
    CHECK_REFUSED(nva_app_step(at.app, 0), NVA_ERROR_ENDED);
    CHECK_REFUSED(nva_button_set_text(at.button, "", 0), NVA_ERROR_ENDED);
}

static void ends_with_quit(void)
{
    start();
    CHECK(nva_app_step(at.app, 0) == 1);
    CHECK(nva_app_quit(at.app) == NVA_OK);
    CHECK(last_step(at.app) == NVA_OK);
    CHECK(at.closed == 1 && at.released == 3);
    /* Also before the first one, as with nva_app_run. */
    start();
    CHECK(nva_app_quit(at.app) == NVA_OK);
    CHECK(last_step(at.app) == NVA_OK);
    CHECK(at.closed == 1 && at.released == 3);
}

static void is_destroyed_between_two_steps(void)
{
    start();
    STEP_UNTIL(does("focus"));
    CHECK(nva_app_destroy(at.app) == NVA_OK);
    CHECK(at.closed == 0 && at.released == 3);
    CHECK_REFUSED(nva_app_step(at.app, 0), NVA_ERROR_ENDED);
}

/* ---- The wait ---- */

static void waits_for_as_long_as_it_is_told(void)
{
    start();
    STEP_UNTIL(does("focus"));
    /* The platform may have something to do meanwhile, but not all the time. */
    double end = now() + 200;
    int count = 0;
    for (double left; (left = end - now()) > 0; count++)
        CHECK(nva_app_step(at.app, left) == 1);
    CHECK(now() - end < 5000);
    CHECK(count < 100);
    /* Without a wait. */
    double since = now();
    for (int i = 0; i < 20; i++)
        CHECK(nva_app_step(at.app, 0) == 1);
    CHECK(now() - since < 5000);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}

static void *post_from_a_thread(void *user_data)
{
    (void)user_data;
    CHECK(nva_app_post(at.app, has_run, NULL, NULL) == NVA_OK);
    return NULL;
}

static void *quit_from_a_thread(void *user_data)
{
    (void)user_data;
    CHECK(nva_app_quit(at.app) == NVA_OK);
    return NULL;
}

/* A negative time has no end, so only the other thread can end the wait. */
static void another_thread_ends_the_wait(void)
{
    pthread_t thread;
    start();
    STEP_UNTIL(does("focus"));
    for (int i = 1; i <= 20; i++) {
        CHECK(pthread_create(&thread, NULL, post_from_a_thread, NULL) == 0);
        while (at.has_run < i)
            CHECK(nva_app_step(at.app, -1) == 1);
        CHECK(pthread_join(thread, NULL) == 0);
    }
    CHECK(pthread_create(&thread, NULL, quit_from_a_thread, NULL) == 0);
    int32_t answer;
    while ((answer = nva_app_step(at.app, -1)) == 1)
        continue;
    CHECK(answer == NVA_OK && at.closed == 1);
    CHECK(pthread_join(thread, NULL) == 0);
}

static void post_again(void *user_data)
{
    (void)user_data;
    at.turns++;
    CHECK(nva_app_post(at.app, post_again, NULL, NULL) == NVA_OK);
}

/* Otherwise the loop of the program would stand still. */
static void returns_though_each_turn_asks_for_the_next(void)
{
    start();
    CHECK(nva_app_post(at.app, post_again, NULL, NULL) == NVA_OK);
    for (int i = 0; i < 50; i++) {
        double since = now();
        CHECK(nva_app_step(at.app, -1) == 1);
        CHECK(now() - since < 5000);
    }
    CHECK(at.turns > 10);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}

/* ---- Refused calls, after which the application goes on ---- */

static void step_within(void *user_data)
{
    nva_app app = *(nva_app *)user_data;
    at.answer = nva_app_step(app, 0);
    at.has_run++;
}

static void *step_on_a_thread(void *user_data)
{
    (void)user_data;
    CHECK_REFUSED(nva_app_step(at.app, 0), NVA_ERROR_THREAD);
    return NULL;
}

static void a_refused_step_changes_nothing(void)
{
    start();
    nva_app other = test_app();
    CHECK_REFUSED(nva_app_step(at.app, NAN), NVA_ERROR_VALUE);
    CHECK(nva_app_step(at.app, 0) == 1);

    /* In a callback of its own, and of another application. */
    CHECK(nva_app_post(at.app, step_within, &at.app, NULL) == NVA_OK);
    STEP_UNTIL(at.has_run == 1);
    CHECK(at.answer == NVA_ERROR_STATE);
    CHECK(nva_app_post(at.app, step_within, &other, NULL) == NVA_OK);
    STEP_UNTIL(at.has_run == 2);
    CHECK(at.answer == NVA_ERROR_STATE);

    /* The ways to run it exclude each other. */
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_start(at.app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_quit_now(at.app), NVA_ERROR_STATE);
    pthread_t thread;
    CHECK(pthread_create(&thread, NULL, step_on_a_thread, NULL) == 0);
    CHECK(pthread_join(thread, NULL) == 0);
    CHECK(nva_app_step(0, 0) == NVA_ERROR_HANDLE);

    CHECK(at.released == 0);
    CHECK(nva_app_destroy(other) == NVA_OK);
    CHECK(nva_node_close(at.window) == NVA_OK);
    CHECK(last_step(at.app) == NVA_OK);
#ifndef HEADLESS
    nva_app within = nva_app_new_within(NVA_ABI_VERSION, "org.example.Within", NVA_STRLEN);
    CHECK(within != 0);
    CHECK_REFUSED(nva_app_step(within, 0), NVA_ERROR_STATE);
    CHECK(nva_app_destroy(within) == NVA_OK);
#endif
}

/* ---- Errors ---- */

static void a_wrong_interface_is_not_shown(void)
{
    start();
    CHECK_REFUSED(nva_button_set_width(at.button, -8), NVA_ERROR_VALUE);
    CHECK_REFUSED(nva_app_step(at.app, 0), NVA_ERROR_INTERFACE);
    CHECK(at.released == 3 && at.closed == 0);
    CHECK_REFUSED(nva_app_step(at.app, 0), NVA_ERROR_ENDED);

    nva_app empty = test_app();
    CHECK_REFUSED(nva_app_step(empty, 0), NVA_ERROR_INTERFACE);
    CHECK_REFUSED(nva_app_step(empty, 0), NVA_ERROR_ENDED);
}

static nva_signal endless;
static int is_endless;

static void change_again(void *user_data)
{
    (void)user_data;
    if (is_endless)
        CHECK(nva_source_changed(endless) == NVA_OK);
}

/* The handler is told of the error of a turn at once, and the last step returns it. */
static void the_error_of_a_turn_is_returned_at_the_end(void)
{
    start();
    nva_node label = nva_label_new(at.app);
    nva_node column = nva_column_new(at.app);
    CHECK(nva_node_detach(at.button) == NVA_OK);
    CHECK(nva_node_append(column, at.button) == NVA_OK);
    CHECK(nva_node_append(column, label) == NVA_OK);
    CHECK(nva_node_append(at.window, column) == NVA_OK);
    endless = nva_source_new(at.app);
    is_endless = 1;
    CHECK(nva_effect_new(label, &endless, 1, change_again, NULL, NULL) != 0);
    STEP_UNTIL(at.errors > 0);
    nva_status status = at.last;
    char message[sizeof at.message];
    memcpy(message, at.message, sizeof message);
    CHECK(status < 0);

    /* It goes on with the next turn that something asks for. */
    is_endless = 0;
    CHECK(nva_button_set_text(at.button, "Go on", NVA_STRLEN) == NVA_OK);
    STEP_UNTIL(does("click"));
    STEP_UNTIL(at.clicks == 1);
    CHECK(nva_node_close(at.window) == NVA_OK);
    CHECK(last_step(at.app) == status);
    CHECK_TEXT(nva_last_error_message(), message);
    CHECK(at.closed == 1 && at.released == 3);
    CHECK_REFUSED(nva_app_step(at.app, 0), NVA_ERROR_ENDED);
}

#ifndef GTK
/* With GTK it ends the process, as with nva_app_run. */
static void a_panic_in_a_turn_ends_the_application(void)
{
    start();
    CHECK(nva_app_step(at.app, 0) == 1);
    CHECK(nva_test_panic_in_turn(at.app) == NVA_OK);
    CHECK(last_step(at.app) == NVA_ERROR_INTERNAL);
    CHECK(at.released == 3);
    CHECK_REFUSED(nva_app_step(at.app, 0), NVA_ERROR_ENDED);
    /* The next one finds nothing of it. */
    start();
    STEP_UNTIL(does("click"));
    STEP_UNTIL(at.clicks == 1);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}
#endif

/* ---- Several applications ---- */

static void count_click(void *user_data, nva_node node)
{
    (void)node;
    ++*(int *)user_data;
}

/* One loop has both. A step of one may run turns of the other. */
static void two_applications_take_turns(void)
{
    nva_app apps[2];
    nva_node windows[2], buttons[2];
    int clicks[2] = {0, 0}, is_asked[2] = {0, 0};
    for (int i = 0; i < 2; i++) {
        apps[i] = nva_app_new(NVA_ABI_VERSION, i ? "org.example.B" : "org.example.A", NVA_STRLEN);
        CHECK(apps[i] != 0);
        windows[i] = nva_window_new(apps[i]);
        buttons[i] = nva_button_new(apps[i]);
        CHECK(nva_button_on_click(buttons[i], count_click, &clicks[i], NULL) == NVA_OK);
        CHECK(nva_node_append(windows[i], buttons[i]) == NVA_OK);
    }
    double since = now();
    while (clicks[0] == 0 || clicks[1] == 0) {
        for (int i = 0; i < 2; i++) {
            CHECK(nva_app_step(apps[i], 5) == 1);
            /* It may not be shown yet, which is then printed. */
            if (!is_asked[i])
                is_asked[i] = nva_test_perform(buttons[i], "click") == NVA_OK;
        }
        CHECK(now() - since < 10000);
    }
    /* The end of one is not that of the other. */
    CHECK(nva_node_close(windows[0]) == NVA_OK);
    CHECK(last_step(apps[0]) == NVA_OK);
    CHECK(nva_app_step(apps[1], 0) == 1);
    /* Nor is one that runs by itself in between. */
    nva_app third = test_app();
    CHECK(nva_window_new(third) != 0);
    CHECK(nva_app_quit(third) == NVA_OK);
    CHECK(nva_app_run(third) == NVA_OK);
    is_asked[1] = 0;
    since = now();
    while (clicks[1] < 2) {
        CHECK(nva_app_step(apps[1], 5) == 1);
        if (!is_asked[1])
            is_asked[1] = nva_test_perform(buttons[1], "click") == NVA_OK;
        CHECK(now() - since < 10000);
    }
    CHECK(nva_node_close(windows[1]) == NVA_OK);
    CHECK(last_step(apps[1]) == NVA_OK);
}

int main(void)
{
    goes_on_until_the_window_has_closed();
    ends_with_quit();
    is_destroyed_between_two_steps();
    waits_for_as_long_as_it_is_told();
    another_thread_ends_the_wait();
    returns_though_each_turn_asks_for_the_next();
    a_refused_step_changes_nothing();
    a_wrong_interface_is_not_shown();
    the_error_of_a_turn_is_returned_at_the_end();
#ifndef GTK
    a_panic_in_a_turn_ends_the_application();
#endif
    two_applications_take_turns();
    return 0;
}
