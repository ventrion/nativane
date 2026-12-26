/* When a callback is released: exactly once in each case that section 8 names,
   never while it runs, on the right thread, and whatever the callbacks and the
   release functions themselves do. */

#include <pthread.h>
#include <stdatomic.h>

#include "support.h"

/* A callback that counts, and does something more if it is told to. */
struct callback {
    int calls, releases, is_running;
    void (*when_called)(struct callback *);
    void (*when_released)(struct callback *);
    /* What the two may need. */
    nva_app app;
    nva_node node, other;
};

static void call(struct callback *callback)
{
    CHECK(callback->releases == 0);
    callback->calls++;
    callback->is_running++;
    if (callback->when_called != NULL)
        callback->when_called(callback);
    callback->is_running--;
}

static void on_event(void *user_data, nva_node node)
{
    CHECK(node == ((struct callback *)user_data)->node);
    call(user_data);
}

static void on_task(void *user_data)
{
    call(user_data);
}

static void on_error(void *user_data, nva_status status, nva_bool is_returned)
{
    CHECK(status != NVA_OK && is_returned);
    call(user_data);
}

static void release(void *user_data)
{
    struct callback *callback = user_data;
    CHECK(callback->is_running == 0);
    CHECK(++callback->releases == 1);
    if (callback->when_released != NULL)
        callback->when_released(callback);
}

static nva_status on_click(nva_node button, struct callback *callback)
{
    callback->node = button;
    return nva_button_on_click(button, on_event, callback, release);
}

/* Runs one step in each turn, so that the effect of one is there for the next. */
struct steps {
    nva_app app;
    void (*const *steps)(void);
    size_t count, next;
};

static void next_step(void *user_data)
{
    struct steps *steps = user_data;
    steps->steps[steps->next++]();
    if (steps->next < steps->count)
        CHECK(nva_app_post(steps->app, next_step, steps, NULL) == NVA_OK);
}

static void run_steps(nva_app app, void (*const *of)(void), size_t count)
{
    struct steps steps = {app, of, count, 0};
    CHECK(nva_app_post(app, next_step, &steps, NULL) == NVA_OK);
    CHECK(nva_app_run(app) == NVA_OK);
    CHECK(steps.next == count);
}

#define RUN_STEPS(app, ...)                                 \
    do {                                                    \
        static void (*const steps_[])(void) = {__VA_ARGS__}; \
        run_steps(app, steps_, sizeof steps_ / sizeof *steps_); \
    } while (0)

/* ---- Each case ---- */

static void a_release_runs_once_in_every_case(void)
{
    struct callback replaced = {0}, taken = {0}, none = {0}, destroyed = {0}, inside = {0},
                    cleared = {0}, detached = {0}, ended = {0}, posted = {0}, error = {0},
                    last_error = {0}, closed = {0};
    nva_app app = test_app();
    nva_node window = nva_window_new(app), column = nva_column_new(app), row = nva_row_new(app);
    nva_node button = nva_button_new(app), in_row = nva_button_new(app);
    nva_node alone = nva_button_new(app), in_column = nva_button_new(app);
    CHECK(nva_node_append(window, column) == NVA_OK && nva_node_append(row, in_row) == NVA_OK);
    CHECK(nva_node_append(column, in_column) == NVA_OK);

    CHECK(on_click(button, &replaced) == NVA_OK);
    CHECK(on_click(button, &taken) == NVA_OK);
    CHECK(replaced.releases == 1 && taken.releases == 0);
    CHECK(nva_button_on_click(button, NULL, &none, release) == NVA_OK);
    /* Also what comes with no function. */
    CHECK(taken.releases == 1 && none.releases == 1);
    CHECK(on_click(button, &destroyed) == NVA_OK);
    CHECK(nva_node_destroy(button) == NVA_OK && destroyed.releases == 1);
    CHECK(on_click(in_row, &inside) == NVA_OK);
    CHECK(nva_node_destroy(row) == NVA_OK && inside.releases == 1);
    CHECK(on_click(in_column, &cleared) == NVA_OK);
    CHECK(nva_node_clear(column) == NVA_OK && cleared.releases == 1);

    CHECK(nva_app_on_error(app, on_error, &error, release) == NVA_OK);
    CHECK(nva_app_on_error(app, NULL, NULL, NULL) == NVA_OK && error.releases == 1);
    CHECK(nva_app_on_error(app, on_error, &last_error, release) == NVA_OK);

    /* The end of the application, for a node in the window, one that is in none,
       a task that does not run any more and the handler for errors. */
    closed.node = window;
    CHECK(nva_window_on_closed(window, on_event, &closed, release) == NVA_OK);
    CHECK(on_click(alone, &detached) == NVA_OK);
    nva_node again = nva_button_new(app);
    CHECK(nva_node_append(column, again) == NVA_OK && on_click(again, &ended) == NVA_OK);
    CHECK(nva_app_post(app, on_task, &posted, release) == NVA_OK);
    CHECK(closed.releases + detached.releases + ended.releases + posted.releases +
              last_error.releases == 0);
    CHECK(nva_app_destroy(app) == NVA_OK);
    CHECK(closed.releases == 1 && detached.releases == 1 && ended.releases == 1);
    CHECK(posted.releases == 1 && last_error.releases == 1);
    CHECK(closed.calls + ended.calls + posted.calls + last_error.calls + error.calls == 0);
}

/* ---- What callbacks do to themselves ---- */

static struct {
    nva_app app;
    nva_node window, column, first, second, third;
    struct callback a, b, c, d, task;
} at;

static void start(void)
{
    memset(&at, 0, sizeof at);
    at.app = test_app();
    at.window = nva_window_new(at.app);
    at.column = nva_column_new(at.app);
    at.first = nva_button_new(at.app);
    at.second = nva_button_new(at.app);
    at.third = nva_button_new(at.app);
    CHECK(nva_node_append(at.window, at.column) == NVA_OK);
    CHECK(nva_node_append(at.column, at.first) == NVA_OK);
    CHECK(nva_node_append(at.column, at.second) == NVA_OK);
    CHECK(nva_node_append(at.column, at.third) == NVA_OK);
}

static void nothing(void)
{
}

static void click_first(void)
{
    CHECK(nva_test_perform(at.first, "click") == NVA_OK);
}

static void click_second(void)
{
    CHECK(nva_test_perform(at.second, "click") == NVA_OK);
}

static void close_window(void)
{
    CHECK(nva_node_close(at.window) == NVA_OK);
}

static void replaces_itself(struct callback *callback)
{
    CHECK(on_click(callback->node, &at.b) == NVA_OK);
    /* It still runs. */
    CHECK(callback->releases == 0);
}

static void the_other_one_has_taken_over(void)
{
    CHECK(at.a.calls == 1 && at.a.releases == 1);
    CHECK(at.b.calls == 1 && at.b.releases == 0);
}

static void destroys_its_node(struct callback *callback)
{
    CHECK(nva_node_destroy(callback->node) == NVA_OK);
    CHECK_REFUSED(nva_button_set_text(callback->node, "", 0), NVA_ERROR_HANDLE);
    CHECK(callback->releases == 0);
}

static void the_node_is_gone(void)
{
    CHECK(at.c.calls == 1 && at.c.releases == 1);
}

static void a_handler_replaces_itself_or_destroys_its_node(void)
{
    start();
    at.a.when_called = replaces_itself;
    at.c.when_called = destroys_its_node;
    CHECK(on_click(at.first, &at.a) == NVA_OK && on_click(at.second, &at.c) == NVA_OK);
    CHECK(nva_app_on_error(at.app, on_error, &at.d, release) == NVA_OK);
    RUN_STEPS(at.app, nothing, click_first, click_first, the_other_one_has_taken_over,
              click_second, the_node_is_gone, close_window);
    CHECK(at.b.releases == 1);
    CHECK(at.d.calls == 1 && at.d.releases == 1);
}

static void destroys_the_window(struct callback *callback)
{
    CHECK(nva_node_destroy(at.window) == NVA_OK);
    CHECK_REFUSED(nva_node_detach(callback->node), NVA_ERROR_HANDLE);
    CHECK(callback->releases == 0);
}

static void a_handler_destroys_the_last_window(void)
{
    start();
    at.a.when_called = destroys_the_window;
    CHECK(on_click(at.first, &at.a) == NVA_OK);
    CHECK(nva_app_on_error(at.app, on_error, &at.b, release) == NVA_OK);
    /* Nothing else ends the application. */
    RUN_STEPS(at.app, nothing, click_first);
    CHECK(at.a.calls == 1 && at.a.releases == 1 && at.b.calls == 1);
}

static void opens_another_window(struct callback *callback)
{
    destroys_the_window(callback);
    at.window = nva_window_new(at.app);
    CHECK(at.window != 0);
}

static void a_handler_puts_another_window_in_place_of_the_last(void)
{
    start();
    at.a.when_called = opens_another_window;
    CHECK(on_click(at.first, &at.a) == NVA_OK);
    CHECK(nva_app_on_error(at.app, on_error, &at.b, release) == NVA_OK);
    RUN_STEPS(at.app, nothing, click_first, nothing, close_window);
}

static void handles_errors_with_another(struct callback *callback)
{
    CHECK(nva_app_on_error(at.app, on_error, &at.b, release) == NVA_OK);
    /* An error of its own goes to stderr, and the last one is its cause again
       when the call returns. */
    CHECK_REFUSED(nva_node_detach(at.window), NVA_ERROR_TREE);
    CHECK(callback->releases == 0);
}

static void the_handler_for_errors_replaces_itself(void)
{
    start();
    at.a.when_called = handles_errors_with_another;
    CHECK(nva_app_on_error(at.app, on_error, &at.a, release) == NVA_OK);
    CHECK_REFUSED(nva_button_set_grow(at.first, -1), NVA_ERROR_VALUE);
    CHECK_TEXT(nva_last_error_function(), "nva_button_set_grow");
    CHECK(at.a.calls == 1 && at.a.releases == 1 && at.b.calls == 0);
    CHECK_REFUSED(nva_button_set_grow(at.first, -1), NVA_ERROR_VALUE);
    CHECK(at.a.calls == 1 && at.b.calls == 1);
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_INTERFACE);
    CHECK(at.b.calls == 1 && at.b.releases == 1);
}

/* ---- What release functions do ---- */

static void sets_c(struct callback *callback)
{
    (void)callback;
    CHECK(on_click(at.first, &at.c) == NVA_OK);
}

static void destroys_the_second(struct callback *callback)
{
    (void)callback;
    CHECK(nva_node_destroy(at.second) == NVA_OK);
}

static void posts(struct callback *callback)
{
    (void)callback;
    CHECK(nva_app_post(at.app, on_task, &at.task, release) == NVA_OK);
}

static void makes_a_wrong_call(struct callback *callback)
{
    (void)callback;
    CHECK_REFUSED(nva_button_set_grow(at.first, -1), NVA_ERROR_VALUE);
}

static void a_release_changes_what_has_caused_it(void)
{
    start();
    at.a.when_released = sets_c;
    CHECK(on_click(at.first, &at.a) == NVA_OK && on_click(at.first, &at.b) == NVA_OK);
    /* The last one wins, as if it had been set after the call. */
    CHECK(at.a.releases == 1 && at.b.releases == 1 && at.c.releases == 0);
    at.c.when_released = destroys_the_second;
    CHECK(on_click(at.second, &at.d) == NVA_OK);
    at.d.when_released = posts;
    CHECK(nva_node_clear(at.column) == NVA_OK);
    CHECK_TEXT(nva_test_describe(at.window), "Window(Column)");
    CHECK(at.c.releases == 1 && at.d.releases == 1);
    CHECK(at.task.calls == 0 && at.task.releases == 0);
    RUN_STEPS(at.app, nothing, close_window);
    CHECK(at.task.calls == 1 && at.task.releases == 1);
}

static void a_release_fails_within_a_refused_call(void)
{
    start();
    CHECK(nva_app_on_error(at.app, on_error, &at.b, release) == NVA_OK);
    at.a.when_released = makes_a_wrong_call;
    CHECK(nva_button_on_click(at.window, on_event, &at.a, release) == NVA_ERROR_KIND);
    CHECK(nva_last_error() == NVA_ERROR_KIND);
    CHECK_TEXT(nva_last_error_function(), "nva_button_on_click");
    CHECK(at.a.releases == 1 && at.b.calls == 2);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
}

static void moves_the_second(struct callback *callback)
{
    CHECK(nva_node_append(callback->other, at.second) == NVA_OK);
}

static void a_release_saves_a_node_from_clear(void)
{
    start();
    nva_node row = nva_row_new(at.app);
    at.a.when_released = moves_the_second;
    at.a.other = row;
    CHECK(on_click(at.first, &at.a) == NVA_OK && on_click(at.second, &at.b) == NVA_OK);
    CHECK(nva_node_clear(at.column) == NVA_OK);
    CHECK_TEXT(nva_test_describe(at.window), "Window(Column)");
    CHECK_TEXT(nva_test_describe(row), "Row(Button +click)");
    CHECK(at.a.releases == 1 && at.b.releases == 0);
    CHECK(nva_app_destroy(at.app) == NVA_OK && at.b.releases == 1);
}

static void tries_to_end(struct callback *callback)
{
    (void)callback;
    CHECK_REFUSED(nva_app_destroy(at.app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_STATE);
}

static void no_callback_ends_the_application(void)
{
    start();
    at.a.when_released = tries_to_end;
    CHECK(on_click(at.first, &at.a) == NVA_OK);
    CHECK(nva_button_on_click(at.first, NULL, NULL, NULL) == NVA_OK);
    CHECK(at.a.releases == 1);
    CHECK(nva_app_destroy(at.app) == NVA_OK);
    start();
    at.task.when_called = tries_to_end;
    CHECK(nva_app_post(at.app, on_task, &at.task, release) == NVA_OK);
    RUN_STEPS(at.app, close_window);
    CHECK(at.task.calls == 1 && at.task.releases == 1);
}

static void runs_the_other_one(struct callback *callback)
{
    CHECK_REFUSED(nva_app_run(callback->app), NVA_ERROR_STATE);
}

/* It is for the caller alone, and no reason not to run it later. */
static void a_refused_run_is_not_held_against_the_application(void)
{
    struct callback error = {0};
    nva_app other = test_app();
    nva_node window = nva_window_new(other);
    CHECK(nva_app_on_error(other, on_error, &error, release) == NVA_OK);
    start();
    at.task.when_called = runs_the_other_one;
    at.task.app = other;
    CHECK(nva_app_post(at.app, on_task, &at.task, release) == NVA_OK);
    RUN_STEPS(at.app, close_window);
    CHECK(at.task.calls == 1);
    CHECK(nva_node_close(window) == NVA_OK);
    CHECK(nva_app_run(other) == NVA_OK);
    CHECK(error.calls == 0 && error.releases == 1);
}

static nva_app next_app;

static void finds_everything_ended(struct callback *callback)
{
    (void)callback;
    CHECK_REFUSED(nva_node_destroy(at.window), NVA_ERROR_ENDED);
    CHECK_REFUSED(nva_button_on_click(at.first, on_event, &at.b, release), NVA_ERROR_ENDED);
    CHECK_REFUSED(nva_app_post(at.app, on_task, &at.c, release), NVA_ERROR_ENDED);
    CHECK_REFUSED(nva_app_on_error(at.app, on_error, &at.d, release), NVA_ERROR_ENDED);
    CHECK_REFUSED(nva_app_destroy(at.app), NVA_ERROR_ENDED);
    CHECK(at.b.releases == 1 && at.c.releases == 1 && at.d.releases == 1);
    /* Another application has nothing to do with it. */
    next_app = test_app();
    CHECK(nva_window_new(next_app) != 0);
}

static void a_release_calls_while_the_application_ends(void)
{
    /* As a node, a task and the handler for errors: they end at different points. */
    for (int as = 0; as < 3; as++)
        for (int runs = 0; runs < 2; runs++) {
            start();
            at.a.when_released = finds_everything_ended;
            if (as == 0)
                CHECK(on_click(nva_button_new(at.app), &at.a) == NVA_OK);
            else if (as == 1 && !runs)
                CHECK(nva_app_post(at.app, on_task, &at.a, release) == NVA_OK);
            else
                CHECK(nva_app_on_error(at.app, on_error, &at.a, release) == NVA_OK);
            if (runs)
                RUN_STEPS(at.app, close_window);
            else
                CHECK(nva_app_destroy(at.app) == NVA_OK);
            CHECK(at.a.releases == 1 && at.a.calls == 0);
            CHECK(nva_app_destroy(next_app) == NVA_OK);
        }
}

/* ---- Tasks ---- */

static void posts_the_next(struct callback *callback)
{
    CHECK(nva_app_post(at.app, on_task, &at.b, release) == NVA_OK);
    CHECK(callback->releases == 0);
}

static void tasks_run_in_order(void)
{
    start();
    at.a.when_called = posts_the_next;
    at.b.when_released = posts;
    CHECK(nva_app_post(at.app, on_task, &at.a, release) == NVA_OK);
    CHECK(nva_app_post(at.app, on_task, &at.c, release) == NVA_OK);
    /* Both run and are released before the first step. */
    static void (*const steps[])(void) = {nothing, nothing, nothing, close_window};
    run_steps(at.app, steps, 4);
    CHECK(at.a.releases == 1 && at.b.releases == 1 && at.c.releases == 1);
    CHECK(at.a.calls == 1 && at.b.calls == 1 && at.c.calls == 1 && at.task.calls == 1);
}

/* What the threads of the test below have in common. */
struct shared {
    nva_app app;
    nva_node window;
    pthread_t ui;
    atomic_int calls, released_on_ui, released_elsewhere;
};

struct task {
    struct shared *shared;
    int has_run;
};

static void count_and_close(void *user_data)
{
    struct task *task = user_data;
    CHECK(pthread_equal(pthread_self(), task->shared->ui));
    CHECK(!task->has_run);
    task->has_run = 1;
    /* The threads still post by then. */
    if (atomic_fetch_add(&task->shared->calls, 1) == 40)
        CHECK(nva_node_close(task->shared->window) == NVA_OK);
}

static void release_task(void *user_data)
{
    struct task *task = user_data;
    if (pthread_equal(pthread_self(), task->shared->ui))
        atomic_fetch_add(&task->shared->released_on_ui, 1);
    else
        atomic_fetch_add(&task->shared->released_elsewhere, 1);
    free(task);
}

/* Posts until the application has ended. Returns how many were accepted. */
static void *post_until_the_end(void *user_data)
{
    struct shared *shared = user_data;
    for (size_t accepted = 0;; accepted++) {
        struct task *task = malloc(sizeof *task);
        CHECK(task != NULL);
        *task = (struct task){shared, 0};
        nva_status status = nva_app_post(shared->app, count_and_close, task, release_task);
        if (status != NVA_OK) {
            CHECK(status == NVA_ERROR_ENDED && nva_last_error() == NVA_ERROR_ENDED);
            return (void *)accepted;
        }
    }
}

static void threads_post_while_the_application_ends(void)
{
    enum { THREADS = 4 };
    for (int round = 0; round < 10; round++) {
        struct shared shared = {.app = test_app(), .ui = pthread_self()};
        pthread_t threads[THREADS];
        size_t accepted = 0;
        shared.window = nva_window_new(shared.app);
        for (int i = 0; i < THREADS; i++)
            CHECK(pthread_create(&threads[i], NULL, post_until_the_end, &shared) == 0);
        if (round % 2 == 0)
            CHECK(nva_app_run(shared.app) == NVA_OK);
        else
            CHECK(nva_app_destroy(shared.app) == NVA_OK);
        for (int i = 0; i < THREADS; i++) {
            void *result;
            CHECK(pthread_join(threads[i], &result) == 0);
            accepted += (size_t)result;
        }
        /* An accepted one is released here, whether it has run or not, and a
           refused one where it was posted. */
        CHECK((size_t)shared.released_on_ui == accepted);
        CHECK(shared.released_elsewhere == THREADS);
        CHECK((size_t)shared.calls <= accepted);
        CHECK(round % 2 == 1 || shared.calls > 40);
    }
}

/* ---- Bugs of the library ---- */

static void a_panic_is_an_error(void)
{
    start();
    CHECK(nva_app_on_error(at.app, on_error, &at.a, release) == NVA_OK);
    CHECK_REFUSED(nva_test_panic(at.first), NVA_ERROR_INTERNAL);
    CHECK_TEXT(nva_last_error_message(), "panic: as the test wants it");
    CHECK(at.a.calls == 1);
    CHECK(nva_button_set_grow(at.first, 1) == NVA_OK);
    CHECK(nva_app_destroy(at.app) == NVA_OK && at.a.releases == 1);
}

#ifdef HEADLESS
/* With GTK it ends the process: it cannot pass through the frames of GLib. */
static void a_panic_in_a_turn_ends_the_application(void)
{
    start();
    CHECK(on_click(at.first, &at.a) == NVA_OK);
    CHECK(nva_test_panic_in_turn(at.app) == NVA_OK);
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_INTERNAL);
    CHECK_REFUSED(nva_app_destroy(at.app), NVA_ERROR_ENDED);
    CHECK(at.a.releases == 1);
}
#endif

int main(void)
{
    a_release_runs_once_in_every_case();
    a_handler_replaces_itself_or_destroys_its_node();
    a_handler_destroys_the_last_window();
    a_handler_puts_another_window_in_place_of_the_last();
    the_handler_for_errors_replaces_itself();
    a_release_changes_what_has_caused_it();
    a_release_fails_within_a_refused_call();
    a_release_saves_a_node_from_clear();
    no_callback_ends_the_application();
    a_refused_run_is_not_held_against_the_application();
    a_release_calls_while_the_application_ends();
    tasks_run_in_order();
    threads_post_while_the_application_ends();
    a_panic_is_an_error();
#ifdef HEADLESS
    a_panic_in_a_turn_ends_the_application();
#endif
    return 0;
}
