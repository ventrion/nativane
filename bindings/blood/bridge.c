/* Between the library and Blood.

   Blood can lend a closure to C only for the time of one call, and nativane_blood_run
   is that call: it runs the application and hands everything that the library calls
   back for to this one closure, with a number in place of the user data. Blood keeps
   what the number stands for.

   The closure has the state of the application for itself while it runs, and the
   compiler of Blood does not see that C could call it again. So nothing here ever
   does. The library calls back within a call for three reasons:

   - for the value of a property that is bound: it gets none. The binding has set the
     value just before.
   - for an error: it is kept until the closure has returned.
   - to release a callback: the number is kept in the same way. */

#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "nativane.h"

/* What a call of the closure is about. The numbers are those in nativane.blood. */
enum about { EVENT, ERRORS, VALUE, KEYS, CELLS, ROW, WAKE };

typedef void (*dispatch_fn)(uint32_t about, uint64_t token, double number,
        const uint8_t *text, size_t text_len, const uint64_t *lengths, size_t count,
        uint64_t a, uint64_t b, void *context);

struct list {
    void *items;
    size_t count, room;
};

/* An error, with the name of the method that was called. */
struct failure {
    char *method, *message;
};

/* An error of something that is computed again after each message, such as the value of a
   property. It would be told of each time, and as that is a message too, without an end. So
   it is told of once, until it has not come again after a message. */
struct standing {
    char *method, *message;
    int has_come;
};

/* Of the application that this thread builds or runs. There is one at a time. */
static _Thread_local struct {
    nva_app app;
    dispatch_fn dispatch;
    void *context;
    /* Whether the closure is running. */
    int is_busy;
    /* Whether errors are kept for the closure, and not printed. */
    int has_handler;
    /* Whether a task is on its way that hands the errors over. */
    int is_told;
    /* Whether the library has told of an error since the application runs. */
    int has_failed;
    struct list errors, standing, released;
    /* The texts for the next call that takes a list of them. */
    struct list texts, lengths, letters;
} run;

/* Room for `more` further items, or no return: the library itself ends the process if
   there is no memory. */
static void *grow(struct list *list, size_t more, size_t size)
{
    if (list->room - list->count < more) {
        size_t room = (list->count + more) * 2;
        void *items = realloc(list->items, room * size);
        if (items == NULL)
            abort();
        list->items = items;
        list->room = room;
    }
    return (char *)list->items + list->count * size;
}

static char *copy(const char *text, size_t length)
{
    char *made = malloc(length + 1);
    if (made == NULL)
        abort();
    memcpy(made, text, length);
    made[length] = '\0';
    return made;
}

/* ---- Errors ---- */

static void pass_errors(void *user_data);

static void print(const char *method, size_t method_len, const char *message)
{
    fprintf(stderr, "nativane: %.*s%s%s\n", (int)method_len, method, method_len > 0 ? ": " : "",
            message);
}

static void fail(const char *method, size_t method_len, const char *message)
{
    /* While the interface is built, they are printed together at its end. Without an
       application, as after its end, nobody would come back to them. */
    int is_building = run.app != 0 && run.dispatch == NULL;
    if (!run.has_handler && !is_building) {
        print(method, method_len, message);
        return;
    }
    struct failure *failure = grow(&run.errors, 1, sizeof *failure);
    failure->method = copy(method, method_len);
    failure->message = copy(message, strlen(message));
    run.errors.count++;
    /* While the closure runs it looks for errors at its end. A value or a row is no
       place for a handler, so the errors of these come in a turn. */
    if (run.dispatch != NULL && !run.is_told) {
        run.is_told = 1;
        if (nva_app_post(run.app, pass_errors, NULL, NULL) != NVA_OK)
            run.is_told = 0;
    }
}

static void fail_once(const char *method, size_t method_len, const char *message)
{
    struct standing *all = run.standing.items;
    for (size_t i = 0; i < run.standing.count; i++) {
        if (strlen(all[i].method) == method_len && memcmp(all[i].method, method, method_len) == 0
                && strcmp(all[i].message, message) == 0) {
            all[i].has_come = 1;
            return;
        }
    }
    struct standing *new = grow(&run.standing, 1, sizeof *new);
    new->method = copy(method, method_len);
    new->message = copy(message, strlen(message));
    new->has_come = 1;
    run.standing.count++;
    fail(method, method_len, message);
}

/* Something has happened, so what stands is computed again: forgets the errors that did not
   come the last time. */
static void forget_errors(void)
{
    struct standing *all = run.standing.items;
    size_t kept = 0;
    for (size_t i = 0; i < run.standing.count; i++) {
        if (!all[i].has_come) {
            free(all[i].method);
            free(all[i].message);
            continue;
        }
        all[kept] = all[i];
        all[kept++].has_come = 0;
    }
    run.standing.count = kept;
}

/* An error of a turn, or one that its caller names. */
static void on_error(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data;
    (void)status;
    run.has_failed = run.has_failed || run.dispatch != NULL;
    const char *function = nva_last_error_function();
    if (!is_returned)
        fail_once(function, strlen(function), nva_last_error_message());
}

/* The last call of this thread has failed, for this method. */
void nativane_blood_failed(const uint8_t *method, size_t method_len)
{
    fail((const char *)method, method_len, nva_last_error_message());
}

/* The same for a call that is made again after each message. */
void nativane_blood_failed_again(const uint8_t *method, size_t method_len)
{
    fail_once((const char *)method, method_len, nva_last_error_message());
}

void nativane_blood_report_again(const uint8_t *method, size_t method_len, const uint8_t *message,
        size_t message_len)
{
    char *text = copy((const char *)message, message_len);
    fail_once((const char *)method, method_len, text);
    free(text);
}

/* Something else has gone wrong, which the application says itself, without a method. */
void nativane_blood_report(const uint8_t *message, size_t message_len)
{
    char *text = copy((const char *)message, message_len);
    fail("", 0, text);
    free(text);
}

uint64_t nativane_blood_errors(void)
{
    return run.errors.count;
}

const char *nativane_blood_error_method(uint64_t index)
{
    return ((struct failure *)run.errors.items)[index].method;
}

const char *nativane_blood_error_message(uint64_t index)
{
    return ((struct failure *)run.errors.items)[index].message;
}

/* Forgets the errors, once the closure has them all. */
void nativane_blood_clear_errors(void)
{
    struct failure *failures = run.errors.items;
    for (size_t i = 0; i < run.errors.count; i++) {
        free(failures[i].method);
        free(failures[i].message);
    }
    run.errors.count = 0;
}

static void print_errors(void)
{
    struct failure *failures = run.errors.items;
    for (size_t i = 0; i < run.errors.count; i++)
        print(failures[i].method, strlen(failures[i].method), failures[i].message);
    nativane_blood_clear_errors();
}

/* From now on errors are kept for the closure, or printed: those of the function that
   handles errors itself. */
void nativane_blood_keep_errors(int32_t is_kept)
{
    run.has_handler = is_kept;
}

/* ---- The closure ---- */

static int enter(uint32_t about, void *token, double number, const char *text, size_t text_len,
        const uint64_t *lengths, size_t count, uint64_t a, uint64_t b)
{
    /* An empty slice of Blood may be NULL. */
    if (run.is_busy || run.dispatch == NULL)
        return 0;
    run.is_busy = 1;
    if (about == EVENT || about == WAKE)
        forget_errors();
    run.dispatch(about, (uintptr_t)token, number, (const uint8_t *)text, text_len, lengths, count,
            a, b, run.context);
    run.is_busy = 0;
    return 1;
}

/* The library calls no handler while another one runs, nor in a call. */
static void enter_turn(uint32_t about, void *token, double number, const char *text,
        size_t text_len, const uint64_t *lengths, size_t count, uint64_t a, uint64_t b)
{
    static const char nested[] = "the binding for Blood was called while it was running";
    if (!enter(about, token, number, text, text_len, lengths, count, a, b))
        nva_callback_fail(nested, sizeof nested - 1);
}

static void pass_errors(void *user_data)
{
    run.is_told = 0;
    if (run.errors.count > 0)
        enter_turn(ERRORS, user_data, 0, NULL, 0, NULL, 0, 0, 0);
}

void nativane_blood_on_event(void *token, nva_node node)
{
    (void)node;
    enter_turn(EVENT, token, 0, NULL, 0, NULL, 0, 0, 0);
}

void nativane_blood_on_string(void *token, nva_node node, const char *value, size_t value_len)
{
    (void)node;
    enter_turn(EVENT, token, 0, value, value_len, NULL, 0, 0, 0);
}

void nativane_blood_on_bool(void *token, nva_node node, nva_bool value)
{
    (void)node;
    enter_turn(EVENT, token, value != 0, NULL, 0, NULL, 0, 0, 0);
}

void nativane_blood_on_f64(void *token, nva_node node, double value)
{
    (void)node;
    enter_turn(EVENT, token, value, NULL, 0, NULL, 0, 0, 0);
}

/* The texts one after the other, and their lengths. */
void nativane_blood_on_strings(void *token, nva_node node, const char *const *texts,
        const size_t *lengths, size_t count)
{
    (void)node;
    struct list letters = {0}, sizes = {0};
    for (size_t i = 0; i < count; i++) {
        if (lengths[i] > 0)
            memcpy(grow(&letters, lengths[i], 1), texts[i], lengths[i]);
        letters.count += lengths[i];
        *(uint64_t *)grow(&sizes, 1, sizeof(uint64_t)) = lengths[i];
        sizes.count++;
    }
    enter_turn(EVENT, token, 0, letters.items, letters.count, sizes.items, count, 0, 0);
    free(letters.items);
    free(sizes.items);
}

void nativane_blood_on_text(void *token, const char *text, size_t text_len)
{
    enter_turn(EVENT, token, 0, text, text_len, NULL, 0, 0, 0);
}

void nativane_blood_on_task(void *token)
{
    enter_turn(EVENT, token, 0, NULL, 0, NULL, 0, 0, 0);
}

static void on_wake(void *token)
{
    enter_turn(WAKE, token, 0, NULL, 0, NULL, 0, 0, 0);
}

/* Without a value the property stays as it is, which is right in the call that binds. */
void nativane_blood_on_value(void *token, nva_value out)
{
    enter(VALUE, token, 0, NULL, 0, NULL, 0, out, 0);
}

void nativane_blood_on_keys(void *token, size_t first, size_t count, nva_value out)
{
    const uint64_t range[] = {count};
    enter_turn(KEYS, token, 0, NULL, 0, range, 1, first, out);
}

void nativane_blood_on_cells(void *token, size_t first, size_t count, size_t columns, nva_value out)
{
    const uint64_t range[] = {count, columns};
    enter_turn(CELLS, token, 0, NULL, 0, range, 2, first, out);
}

void nativane_blood_on_row(void *token, size_t index, nva_signal record, nva_node parent)
{
    const uint64_t place[] = {index};
    enter_turn(ROW, token, 0, NULL, 0, place, 1, record, parent);
}

/* At the end of the application nobody asks for the numbers any more. */
void nativane_blood_on_release(void *token)
{
    if (run.app == 0)
        return;
    *(uint64_t *)grow(&run.released, 1, sizeof(uint64_t)) = (uintptr_t)token;
    run.released.count++;
}

/* A number that nothing calls back for any more, or UINT64_MAX. */
uint64_t nativane_blood_released(void)
{
    if (run.released.count == 0)
        return UINT64_MAX;
    return ((uint64_t *)run.released.items)[--run.released.count];
}

/* ---- What Blood calls ---- */

/* The texts and their lengths as the library takes them, until the next call of this
   function: the first ones begin where the others end. */
uint64_t nativane_blood_texts(const uint8_t *letters, size_t size, const uint64_t *lengths,
        size_t count)
{
    _Static_assert(sizeof(size_t) == sizeof(uint64_t), "the binding is for 64 bits");
    run.letters.count = run.texts.count = run.lengths.count = 0;
    char *text = grow(&run.letters, size + 1, 1);
    if (size > 0)
        memcpy(text, letters, size);
    const char **texts = grow(&run.texts, count + 1, sizeof *texts);
    size_t *sizes = grow(&run.lengths, count + 1, sizeof *sizes);
    for (size_t i = 0; i < count; i++) {
        texts[i] = text;
        sizes[i] = lengths[i];
        text += lengths[i];
    }
    return (uintptr_t)texts;
}

uint64_t nativane_blood_lengths(void)
{
    return (uintptr_t)run.lengths.items;
}

/* Gives up all that the application of this thread has here, and prints the errors that
   nobody has seen. */
void nativane_blood_end(void)
{
    print_errors();
    /* Twice, as the first time keeps those that have just come. */
    forget_errors();
    forget_errors();
    struct list *lists[] = {&run.errors, &run.standing, &run.released, &run.texts, &run.lengths, &run.letters};
    for (size_t i = 0; i < sizeof lists / sizeof *lists; i++)
        free(lists[i]->items);
    memset(&run, 0, sizeof run);
}

/* Makes the application of this thread. Returns 0 if it fails, and says why. */
uint64_t nativane_blood_begin(const uint8_t *id, size_t id_len)
{
    if (run.app != 0) {
        fprintf(stderr, "nativane: run: an application runs on this thread already\n");
        return 0;
    }
    run.app = nva_app_new(NVA_ABI_VERSION, (const char *)id, id_len);
    if (run.app == 0)
        fprintf(stderr, "nativane: run: %s\n", nva_last_error_message());
    else
        nva_app_on_error(run.app, on_error, NULL, NULL);
    return run.app;
}

/* Runs the application. What the library calls back for goes to `dispatch`, which gets
   `context` as its last argument. Returns whether it could start. */
int32_t nativane_blood_run(dispatch_fn dispatch, void *context)
{
    run.dispatch = dispatch;
    run.context = context;
    nva_status status = nva_app_run(run.app);
    run.dispatch = NULL;
    run.app = 0;
    /* The error of a turn was told of when it arose. */
    int is_new = status != NVA_OK && !run.has_failed;
    if (is_new)
        fprintf(stderr, "nativane: run: %s\n", nva_last_error_message());
    return status == NVA_OK || !is_new;
}

/* ---- The inbox ---- */

/* The application that takes messages from other threads: 0 for none so far, and ENDED
   when it has ended. A task of Blood cannot be given a number that changes, so there is
   one for the process. */
static _Atomic uint64_t receiver;
static const uint64_t ENDED = UINT64_MAX;

/* Has the application of this thread take the messages. Returns 0 if another one does. */
int32_t nativane_blood_open_inbox(void)
{
    uint64_t found = atomic_load(&receiver);
    return (found == 0 || found == ENDED)
            && atomic_compare_exchange_strong(&receiver, &found, run.app);
}

void nativane_blood_close_inbox(void)
{
    atomic_store(&receiver, ENDED);
}

/* Has the application look for a message, if it runs already. For every thread. Returns 0
   once it has ended. */
int32_t nativane_blood_wake(void)
{
    uint64_t app = atomic_load(&receiver);
    return app == 0 || (app != ENDED && nva_app_post(app, on_wake, NULL, NULL) == NVA_OK);
}
