/* What the tests in C share. Each test is a program that prints what is wrong
   and returns 1 at the first failure. */
#ifndef NATIVANE_TEST_SUPPORT_H
#define NATIVANE_TEST_SUPPORT_H

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "nativane.h"

/* From the feature `test-support` of the library. Does what a user does:
   "click", "toggle", "submit", "focus", "scroll_to", "close", "type <text>",
   "number <n>", "select <key> <key>" or, for a Message, "answer confirm". */
nva_status nva_test_perform(nva_node node, const char *action);
/* The value of a property as Rust shows it, until the next of these calls. */
const char *nva_test_property(nva_node node, const char *name);
/* A node with all that is in it: kind, changed properties, events with a handler,
   children. */
const char *nva_test_describe(nva_node node);
/* The rows of a Table that the platform was sent, those in view with their key and
   texts: "3 rows, 0-2 in view, a=x|y, *b=" with a * for a selected one and a ? for
   one without texts. Of a List, the place and the text of each: "3 rows, 0-2 in view,
   0=x, 1=?". */
const char *nva_test_rows(nva_node table);
/* The parts that a NativeHost tells, asked for now: "a=text 0,0,20,10; b=..." with the frame
   of each, and then "wrong: ..." for each reason to leave one out. */
const char *nva_test_parts(nva_node host);
/* The capabilities of the platform as Rust shows them. */
const char *nva_test_capabilities(nva_app app);
nva_bool nva_test_is_focused(nva_node node);
/* Whether the user has to scroll to see anything of a node. */
nva_bool nva_test_is_out_of_view(nva_node node);
/* Whether the platform does not have the kind of a node yet. */
nva_bool nva_test_is_unfinished(nva_node node);
/* The child of a node at a place, such as a column of a Table or a row of a List. 0 if there
   is none. */
nva_node nva_test_child(nva_node node, size_t index);
/* Only without a screen: another program puts a text on the clipboard. With a reason that
   is not NULL the platform refuses the clipboard to the application from then on. */
nva_status nva_test_set_clipboard(nva_app app, const char *text, const char *refusal);
/* The text on that clipboard. */
const char *nva_test_clipboard(nva_app app);
/* A bug in the library, at once or in the next turn. */
nva_status nva_test_panic(nva_node node);
nva_status nva_test_panic_in_turn(nva_app app);

#define CHECK(condition)                                                       \
    do {                                                                       \
        if (!(condition)) {                                                    \
            fprintf(stderr, "%s:%d: not true: %s\nlast error: %s: %s\n",       \
                    __FILE__, __LINE__, #condition, nva_last_error_function(), \
                    nva_last_error_message());                                 \
            exit(1);                                                           \
        }                                                                      \
    } while (0)

#define CHECK_TEXT(found, expected)                                            \
    do {                                                                       \
        const char *found_ = (found);                                          \
        if (strcmp(found_, (expected)) != 0) {                                 \
            fprintf(stderr, "%s:%d: found:    %s\nexpected: %s\n", __FILE__,   \
                    __LINE__, found_, (expected));                             \
            exit(1);                                                           \
        }                                                                      \
    } while (0)

/* The call must fail with this status, and be the last error. */
#define CHECK_REFUSED(call, status)                                            \
    do {                                                                       \
        CHECK((call) == (status));                                             \
        CHECK(nva_last_error() == (status));                                   \
    } while (0)

/* Runs the application, which makes no difference to it with one call or in steps. With
   NATIVANE_TEST_STEPS=1 it is in steps, and so all programs are a test for them too. */
static inline nva_status test_run(nva_app app)
{
    if (getenv("NATIVANE_TEST_STEPS") == NULL)
        return nva_app_run(app);
    int32_t answer;
    while ((answer = nva_app_step(app, -1)) == 1)
        continue;
    return answer;
}

/* User data of a callback, on the heap so that a use after the release is
   found. The counts outlive it. */
struct counts {
    int calls;
    int releases;
};

struct data {
    struct counts *counts;
};

static inline struct data *data_new(struct counts *counts)
{
    struct data *data = malloc(sizeof *data);
    CHECK(data != NULL);
    data->counts = counts;
    return data;
}

static inline void data_release(void *user_data)
{
    struct data *data = user_data;
    data->counts->releases++;
    free(data);
}

/* Runs one step in each turn, so that the effect of one is there for the next. */
struct steps {
    nva_app app;
    void (*const *steps)(void);
    size_t count, next;
};

/* Set by a step that looks again in the next turn. */
static int step_runs_again;
/* When the step that is looking began to wait, or 0. */
static time_t step_waits_since;

/* For a step that looks at what the platform shows, which may be later than the
   turn does it: says whether it is there. If not, the step runs again, and has to
   return. Gives up after 10 s. */
static inline int shown_by_now(int is_there)
{
    step_runs_again = !is_there;
    if (!is_there) {
        /* One clock for all that a step looks for, which only the step ends. */
        if (step_waits_since == 0)
            step_waits_since = time(NULL);
        CHECK(time(NULL) - step_waits_since < 10);
    }
    return is_there;
}

static inline void run_next_step(void *user_data)
{
    struct steps *steps = user_data;
    steps->steps[steps->next++]();
    if (step_runs_again) {
        step_runs_again = 0;
        steps->next--;
    } else {
        step_waits_since = 0;
    }
    if (steps->next < steps->count)
        CHECK(nva_app_post(steps->app, run_next_step, steps, NULL) == NVA_OK);
}

static inline void run_steps(nva_app app, void (*const *of)(void), size_t count)
{
    struct steps steps = {app, of, count, 0};
    CHECK(nva_app_post(app, run_next_step, &steps, NULL) == NVA_OK);
    CHECK(test_run(app) == NVA_OK);
    CHECK(steps.next == count);
}

#define RUN_STEPS(app, ...)                                 \
    do {                                                    \
        static void (*const steps_[])(void) = {__VA_ARGS__}; \
        run_steps(app, steps_, sizeof steps_ / sizeof *steps_); \
    } while (0)

static inline nva_app test_app(void)
{
    nva_app app = nva_app_new(NVA_ABI_VERSION, "org.example.Test", NVA_STRLEN);
    CHECK(app != 0);
    return app;
}

#endif
