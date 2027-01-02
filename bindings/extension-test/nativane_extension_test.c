/* The library of the extension `nativane-extension-test` for the tests of the bindings: with
 * EXTENSION_TEST_GTK a spin button of GTK4, and else a stand-in without a widget. It keeps the
 * contract of section 11 of the architecture document as a real one does. */
#include "nativane_extension_test_test.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <process.h>
#else
#include <pthread.h>
#endif

#ifdef EXTENSION_TEST_GTK
#include <gtk/gtk.h>
#endif

/* The number that the buttons go to. */
#define LIMIT 100

enum { most_waiting = 16, most_of_unit = 15, most_numbers = 100, most_of_text = 100 };
enum event { amount_event, wraps_event, unit_event, tone_event, limit_event, events };

/* What has happened before the function for it was given. */
struct told {
    enum event of;
    double amount;
    int32_t number;
    char unit[most_of_unit + 1];
};

struct nativane_extension_test_stepper {
    double amount;
    /* The number that `lead` has answered, or -1. */
    double led_from;
    int32_t wraps, tone, given, calls;
    char unit[most_of_unit + 1];
    nativane_extension_test_f64_fn on_change;
    nativane_extension_test_i32_fn on_wraps_change, on_tone_change;
    nativane_extension_test_string_fn on_unit_change;
    nativane_extension_test_fn on_limit, on_ask;
    void *ask_data;
    nativane_extension_test_f64_fn on_level;
    void *level_data;
    void *user_data[events];
    struct told waiting[most_waiting];
    int count;
    /* The drawing that it shows. */
    double numbers[most_numbers];
    size_t numbers_len, text_len;
    int32_t shapes;
    char text[most_of_text + 1];
#ifdef EXTENSION_TEST_GTK
    GtkWidget *button;
    guint idle;
    gboolean is_setting;
#endif
};

static char message[200];
static nativane_extension_test_stepper *last;
static int32_t count, fails, tells_on_free, is_something;
static int32_t is_asking, freed_within = -1;
static int32_t keeps_with = NATIVANE_EXTENSION_TEST_KEPT;
static double begins_with = -1;
static char heard[200];
static int32_t (*when_heard)(void *user_data);
static void *when_heard_data;
static double heard_steps;
static int32_t heard_refuses;
/* The function for the amount that was given last, which outlives its instance here. */
static struct {
    nativane_extension_test_f64_fn function;
    void *user_data;
    double amount;
} late;
static volatile int32_t told_elsewhere;

static int32_t refuse(const char *why, const char *text, size_t length)
{
    snprintf(message, sizeof message, why, (int)(length < 50 ? length : 50), text);
    return NATIVANE_EXTENSION_TEST_ERROR_VALUE;
}

uint32_t nativane_extension_test_version(void) { return NATIVANE_EXTENSION_TEST_VERSION; }
const char *nativane_extension_test_last_error(void) { return message; }

static void tell(nativane_extension_test_stepper *stepper)
{
    int i, kept = 0;
    for (i = 0; i < stepper->count; ++i) {
        const struct told *const one = &stepper->waiting[i];
        void *const to = stepper->user_data[one->of];
        if (one->of == amount_event && stepper->on_change != NULL)
            stepper->on_change(to, one->amount);
        else if (one->of == wraps_event && stepper->on_wraps_change != NULL)
            stepper->on_wraps_change(to, one->number);
        else if (one->of == unit_event && stepper->on_unit_change != NULL)
            stepper->on_unit_change(to, one->unit, strlen(one->unit));
        else if (one->of == tone_event && stepper->on_tone_change != NULL)
            stepper->on_tone_change(to, one->number);
        else if (one->of == limit_event && stepper->on_limit != NULL)
            stepper->on_limit(to);
        else
            stepper->waiting[kept++] = *one;
    }
    stepper->count = kept;
}

/* A property is another one, but not by a function that sets it. */
static void changed(nativane_extension_test_stepper *stepper, enum event of)
{
    struct told *one;
    if (stepper->count >= most_waiting)
        return;
    one = &stepper->waiting[stepper->count++];
    one->of = of;
    one->amount = stepper->amount;
    one->number = of == wraps_event ? stepper->wraps : stepper->tone;
    memcpy(one->unit, stepper->unit, sizeof one->unit);
}

/* What waits to be told of a property is not told once that was set. */
static void forget(nativane_extension_test_stepper *stepper, enum event of)
{
    int i, kept = 0;
    for (i = 0; i < stepper->count; ++i)
        if (stepper->waiting[i].of != of)
            stepper->waiting[kept++] = stepper->waiting[i];
    stepper->count = kept;
}

#ifdef EXTENSION_TEST_GTK
static gboolean back_in_loop(gpointer data)
{
    nativane_extension_test_stepper *const stepper = data;
    stepper->idle = 0;
    tell(stepper);
    return G_SOURCE_REMOVE;
}

static void value_changed(GtkSpinButton *button, gpointer data)
{
    nativane_extension_test_stepper *const stepper = data;
    if (stepper->is_setting)
        return;
    stepper->amount = gtk_spin_button_get_value(button);
    stepper->led_from = -1;
    changed(stepper, amount_event);
    if (stepper->amount == LIMIT)
        changed(stepper, limit_event);
    tell(stepper);
}
#endif

/* The widget has another number that the user has not chosen. */
static void show(nativane_extension_test_stepper *stepper, double amount)
{
    stepper->amount = amount;
#ifdef EXTENSION_TEST_GTK
    stepper->is_setting = TRUE;
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(stepper->button), amount);
    stepper->is_setting = FALSE;
#endif
}

/* What the user does. */
static void choose(nativane_extension_test_stepper *stepper, double amount)
{
#ifdef EXTENSION_TEST_GTK
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(stepper->button), amount);
#else
    stepper->amount = amount;
    stepper->led_from = -1;
    changed(stepper, amount_event);
    if (amount == LIMIT)
        changed(stepper, limit_event);
    tell(stepper);
#endif
}

nativane_extension_test_stepper *nativane_extension_test_stepper_new(void)
{
    nativane_extension_test_stepper *stepper;
    if (fails) {
        fails = 0;
        refuse("the engine is missing%.*s", "", 0);
        return NULL;
    }
    stepper = calloc(1, sizeof *stepper);
    if (stepper == NULL) {
        refuse("there is no memory%.*s", "", 0);
        return NULL;
    }
    stepper->tone = NATIVANE_EXTENSION_TEST_TONE_PLAIN;
    stepper->led_from = -1;
#ifdef EXTENSION_TEST_GTK
    stepper->button = gtk_spin_button_new_with_range(0, 200, 1);
    g_object_ref_sink(stepper->button);
    g_signal_connect(stepper->button, "value-changed", G_CALLBACK(value_changed), stepper);
    stepper->idle = g_idle_add(back_in_loop, stepper);
#endif
    if (begins_with >= 0) {
        stepper->amount = begins_with;
        changed(stepper, amount_event);
    }
    begins_with = -1;
    heard[0] = 0;
    when_heard = NULL;
    heard_steps = heard_refuses = 0;
    last = stepper;
    ++count;
    return stepper;
}

void nativane_extension_test_stepper_free(nativane_extension_test_stepper *stepper)
{
    if (tells_on_free && stepper->on_change != NULL) {
        tells_on_free = 0;
        stepper->on_change(stepper->user_data[amount_event], stepper->amount);
    }
    if (stepper == last)
        last = NULL;
    --count;
    if (freed_within != 1)
        freed_within = is_asking;
#ifdef EXTENSION_TEST_GTK
    if (stepper->idle != 0)
        g_source_remove(stepper->idle);
    g_signal_handlers_disconnect_by_data(stepper->button, stepper);
    g_object_unref(stepper->button);
#endif
    free(stepper);
}

void *nativane_extension_test_stepper_widget(nativane_extension_test_stepper *stepper)
{
#ifdef EXTENSION_TEST_GTK
    return stepper->button;
#else
    return is_something ? stepper : NULL;
#endif
}

int32_t nativane_extension_test_stepper_set_amount(nativane_extension_test_stepper *stepper, double amount)
{
    char text[40];
    ++stepper->calls;
    if (!(amount >= 0)) {
        snprintf(text, sizeof text, "%g", amount);
        return refuse("the amount cannot be %.*s", text, strlen(text));
    }
    if (stepper->led_from == amount)
        return keeps_with;
    stepper->led_from = -1;
    forget(stepper, amount_event);
    if (stepper->amount == amount)
        return 0;
    show(stepper, amount);
    ++stepper->given;
    return 0;
}

/* A function is given once. */
static int32_t given_already(void) { return refuse("the function was given already%.*s", "", 0); }

int32_t nativane_extension_test_stepper_on_change(
        nativane_extension_test_stepper *stepper, nativane_extension_test_f64_fn function, void *user_data)
{
    if (function != NULL && stepper->on_change != NULL)
        return given_already();
    stepper->on_change = function;
    stepper->user_data[amount_event] = user_data;
    late.function = function;
    late.user_data = user_data;
    return 0;
}

static int32_t handled(nativane_extension_test_stepper *stepper, const char *event)
{
    const size_t length = strlen(heard);
    const double by = heard_steps;
    snprintf(heard + length, sizeof heard - length, "%s %g;", event, stepper->amount);
    heard_steps = 0;
    if (by != 0)
        choose(stepper, stepper->amount + by);
    if (heard_refuses) {
        heard_refuses = 0;
        return refuse("it has ended%.*s", "", 0);
    }
    return when_heard == NULL ? 0 : when_heard(when_heard_data);
}

int32_t nativane_extension_test_stepper_change_heard(nativane_extension_test_stepper *stepper)
{
    return handled(stepper, "change");
}

int32_t nativane_extension_test_stepper_limit_heard(nativane_extension_test_stepper *stepper)
{
    return handled(stepper, "limit");
}

int32_t nativane_extension_test_stepper_on_wraps_change(
        nativane_extension_test_stepper *stepper, nativane_extension_test_i32_fn function, void *user_data)
{
    if (function != NULL && stepper->on_wraps_change != NULL)
        return given_already();
    stepper->on_wraps_change = function;
    stepper->user_data[wraps_event] = user_data;
    return 0;
}

int32_t nativane_extension_test_stepper_on_unit_change(
        nativane_extension_test_stepper *stepper, nativane_extension_test_string_fn function, void *user_data)
{
    if (function != NULL && stepper->on_unit_change != NULL)
        return given_already();
    stepper->on_unit_change = function;
    stepper->user_data[unit_event] = user_data;
    return 0;
}

int32_t nativane_extension_test_stepper_on_tone_change(
        nativane_extension_test_stepper *stepper, nativane_extension_test_i32_fn function, void *user_data)
{
    if (function != NULL && stepper->on_tone_change != NULL)
        return given_already();
    stepper->on_tone_change = function;
    stepper->user_data[tone_event] = user_data;
    return 0;
}

int32_t nativane_extension_test_stepper_on_limit(
        nativane_extension_test_stepper *stepper, nativane_extension_test_fn function, void *user_data)
{
    if (function != NULL && stepper->on_limit != NULL)
        return given_already();
    stepper->on_limit = function;
    stepper->user_data[limit_event] = user_data;
    return 0;
}

int32_t nativane_extension_test_stepper_set_wraps(nativane_extension_test_stepper *stepper, int32_t wraps)
{
    forget(stepper, wraps_event);
    if (stepper->wraps != (wraps != 0)) {
        stepper->wraps = wraps != 0;
        ++stepper->given;
    }
    return 0;
}

int32_t nativane_extension_test_stepper_wrap(nativane_extension_test_stepper *stepper, int32_t wraps)
{
    if (stepper->wraps != (wraps != 0)) {
        stepper->wraps = wraps != 0;
        changed(stepper, wraps_event);
        tell(stepper);
    }
    return 0;
}

/* 1 if it is another unit, which is taken then. */
static int32_t take_unit(nativane_extension_test_stepper *stepper, const char *unit, size_t unit_len)
{
    if (unit_len > most_of_unit)
        return refuse("the unit \"%.*s\" is too long", unit, unit_len);
    if (strlen(stepper->unit) == unit_len && memcmp(stepper->unit, unit, unit_len) == 0)
        return 0;
    memcpy(stepper->unit, unit, unit_len);
    stepper->unit[unit_len] = 0;
    return 1;
}

int32_t nativane_extension_test_stepper_set_unit(
        nativane_extension_test_stepper *stepper, const char *unit, size_t unit_len)
{
    const int32_t taken = take_unit(stepper, unit, unit_len);
    if (taken >= 0)
        forget(stepper, unit_event);
    if (taken > 0)
        ++stepper->given;
    return taken < 0 ? taken : 0;
}

int32_t nativane_extension_test_stepper_rename(
        nativane_extension_test_stepper *stepper, const char *unit, size_t unit_len)
{
    const int32_t taken = take_unit(stepper, unit, unit_len);
    if (taken > 0) {
        changed(stepper, unit_event);
        tell(stepper);
    }
    return taken < 0 ? taken : 0;
}

/* 1 if it is another tone, which is taken then. */
static int32_t take_tone(nativane_extension_test_stepper *stepper, int32_t tone)
{
    if (tone != NATIVANE_EXTENSION_TEST_TONE_PLAIN && tone != NATIVANE_EXTENSION_TEST_TONE_STRONG)
        return refuse("there is no such tone%.*s", "", 0);
    if (stepper->tone == tone)
        return 0;
    stepper->tone = tone;
    return 1;
}

int32_t nativane_extension_test_stepper_set_tone(nativane_extension_test_stepper *stepper, int32_t tone)
{
    const int32_t taken = take_tone(stepper, tone);
    if (taken >= 0)
        forget(stepper, tone_event);
    if (taken > 0)
        ++stepper->given;
    return taken < 0 ? taken : 0;
}

int32_t nativane_extension_test_stepper_paint(nativane_extension_test_stepper *stepper, int32_t tone)
{
    const int32_t taken = take_tone(stepper, tone);
    if (taken > 0) {
        changed(stepper, tone_event);
        tell(stepper);
    }
    return taken < 0 ? taken : 0;
}

int32_t nativane_extension_test_stepper_reset(nativane_extension_test_stepper *stepper)
{
    choose(stepper, 0);
    return 0;
}

int32_t nativane_extension_test_stepper_step(nativane_extension_test_stepper *stepper, double by, double times)
{
    for (; times >= 1; times -= 1)
        choose(stepper, stepper->amount + by);
    return 0;
}

/* How many numbers a shape has that begins here, and its bytes of the text, or 0 if it is
 * not whole. A library that draws also looks for NaN, infinity and texts that are not UTF-8. */
static size_t length_of(const double *numbers, size_t numbers_len, double *bytes)
{
    size_t i, needed = 1;
    /* Where the fields are whose length is in front, after the code. */
    const char *fields = numbers[0] == NATIVANE_EXTENSION_TEST_SHAPE_CLEAR ? ""
        : numbers[0] == NATIVANE_EXTENSION_TEST_SHAPE_DOT                  ? "nnnnn"
        : numbers[0] == NATIVANE_EXTENSION_TEST_SHAPE_PANEL                ? "nnnnnn"
        : numbers[0] == NATIVANE_EXTENSION_TEST_SHAPE_SIGN                 ? "tptpn"
                                                                           : NULL;
    if (fields == NULL)
        return 0;
    for (i = 0; fields[i] != 0; ++i) {
        const double number = needed < numbers_len ? numbers[needed] : -1;
        ++needed;
        if (fields[i] == 'n')
            continue;
        if (!(number >= 0 && number <= most_numbers))
            return 0;
        if (fields[i] == 't')
            *bytes += number;
        else
            needed += 2 * (size_t)number;
    }
    return needed <= numbers_len ? needed : 0;
}

int32_t nativane_extension_test_stepper_draw(nativane_extension_test_stepper *stepper,
        const double *numbers, size_t numbers_len, const char *text, size_t text_len)
{
    size_t at = 0;
    double bytes = 0;
    int32_t shapes = 0;
    if (numbers_len > most_numbers || text_len > most_of_text)
        return refuse("the drawing is too large%.*s", "", 0);
    while (at < numbers_len) {
        const size_t length = length_of(numbers + at, numbers_len - at, &bytes);
        if (length == 0)
            return refuse("the drawing is not whole%.*s", "", 0);
        at += length;
        ++shapes;
    }
    if (bytes != (double)text_len)
        return refuse("the text \"%.*s\" has another length", text, text_len);
    if (numbers_len > 0)
        memcpy(stepper->numbers, numbers, numbers_len * sizeof *numbers);
    if (text_len > 0)
        memcpy(stepper->text, text, text_len);
    stepper->text[text_len] = 0;
    stepper->numbers_len = numbers_len;
    stepper->text_len = text_len;
    stepper->shapes = shapes;
    return 0;
}

int32_t nativane_extension_test_stepper_find(nativane_extension_test_stepper *stepper,
        const char *text, size_t text_len, double *at, int32_t *is_last)
{
    size_t i;
    if (text_len == 0)
        return refuse("nothing is everywhere%.*s", "", 0);
    *at = -1;
    *is_last = 0;
    for (i = 0; i + text_len <= stepper->text_len; ++i) {
        if (memcmp(stepper->text + i, text, text_len) == 0) {
            *at = (double)i;
            *is_last = i + text_len == stepper->text_len;
            break;
        }
    }
    return 0;
}

int32_t nativane_extension_test_stepper_count(nativane_extension_test_stepper *stepper, double *shapes)
{
    *shapes = stepper->shapes;
    return 0;
}

int32_t nativane_extension_test_stepper_enter(
        nativane_extension_test_stepper *stepper, const char *text, size_t text_len)
{
    char copy[40] = "", *end;
    double amount;
    if (text_len < sizeof copy)
        memcpy(copy, text, text_len);
    amount = strtod(copy, &end);
    if (end == copy || *end != 0)
        return refuse("\"%.*s\" is no number", text, text_len);
    choose(stepper, amount);
    return 0;
}

int32_t nativane_extension_test_stepper_parts(
        nativane_extension_test_stepper *stepper, nativane_extension_test_part_fn function, void *user_data)
{
    (void)stepper;
    function(user_data, "less", 4, "Less", 4, 0, 0, 20, 20);
    function(user_data, "more", 4, "More", 4, 20, 0, 20, 20);
    return 0;
}

int32_t nativane_extension_test_stepper_click_part(
        nativane_extension_test_stepper *stepper, const char *name, size_t name_len)
{
    const int is_less = name_len == 4 && memcmp(name, "less", 4) == 0;
    if (!is_less && !(name_len == 4 && memcmp(name, "more", 4) == 0))
        return refuse("there is no part \"%.*s\"", name, name_len);
    choose(stepper, stepper->amount + (is_less ? -1 : 1));
    return 0;
}

void nativane_extension_test_test_begin(double amount, int32_t is_to_fail)
{
    begins_with = amount;
    fails = is_to_fail;
}

nativane_extension_test_stepper *nativane_extension_test_test_last(void) { return last; }
int32_t nativane_extension_test_test_count(void) { return count; }
void nativane_extension_test_test_step(double by) { choose(last, last->amount + by); }
void nativane_extension_test_test_idle(void) { tell(last); }
void nativane_extension_test_test_lead(double to)
{
    last->led_from = last->amount;
    show(last, to);
    changed(last, amount_event);
    tell(last);
}
void nativane_extension_test_test_keep_with(int32_t status) { keeps_with = status; }
const char *nativane_extension_test_test_heard(void) { return heard; }

void nativane_extension_test_test_on_heard(int32_t (*function)(void *user_data), void *user_data)
{
    when_heard = function;
    when_heard_data = user_data;
}

void nativane_extension_test_test_when_heard(double step, int32_t refuses)
{
    heard_steps = step;
    heard_refuses = refuses;
}

void nativane_extension_test_test_tell_tone(int32_t tone)
{
    last->tone = tone;
    changed(last, tone_event);
    tell(last);
}
void nativane_extension_test_test_tell_on_free(void) { tells_on_free = 1; }
void nativane_extension_test_test_tell_late(double amount) { late.function(late.user_data, amount); }

#ifdef _WIN32
static void elsewhere(void *unused)
#else
static void *elsewhere(void *unused)
#endif
{
    (void)unused;
    nativane_extension_test_test_tell_late(late.amount);
    told_elsewhere = 1;
#ifndef _WIN32
    return NULL;
#endif
}

void nativane_extension_test_test_tell_elsewhere(double amount)
{
    late.amount = amount;
    told_elsewhere = 0;
#ifdef _WIN32
    _beginthread(elsewhere, 0, NULL);
#else
    {
        pthread_t thread;
        if (pthread_create(&thread, NULL, elsewhere, NULL) == 0)
            pthread_detach(thread);
    }
#endif
}

int32_t nativane_extension_test_test_told_elsewhere(void) { return told_elsewhere; }
void nativane_extension_test_test_show_something(int32_t is_there) { is_something = is_there; }
double nativane_extension_test_test_amount(void) { return last->amount; }
int32_t nativane_extension_test_test_wraps(void) { return last->wraps; }
const char *nativane_extension_test_test_unit(void) { return last->unit; }
int32_t nativane_extension_test_test_tone(void) { return last->tone; }
size_t nativane_extension_test_test_numbers(const double **numbers)
{
    *numbers = last->numbers;
    return last->numbers_len;
}
const char *nativane_extension_test_test_text(void) { return last->text; }
int32_t nativane_extension_test_test_calls(void) { return last->calls; }
int32_t nativane_extension_test_test_given(void) { return last->given; }

int32_t nativane_extension_test_stepper_test_on_ask(
        nativane_extension_test_stepper *stepper, nativane_extension_test_fn function, void *user_data)
{
    if (function != NULL && stepper->on_ask != NULL)
        return given_already();
    stepper->on_ask = function;
    stepper->ask_data = user_data;
    return 0;
}

int32_t nativane_extension_test_stepper_test_ask_of(nativane_extension_test_stepper *stepper)
{
    const int32_t before = is_asking;
    is_asking = 1;
    freed_within = -1;
    if (stepper->on_ask != NULL)
        stepper->on_ask(stepper->ask_data);
    is_asking = before;
    /* The library still has it. */
    ++stepper->given;
    return 0;
}

void nativane_extension_test_test_ask(void) { nativane_extension_test_stepper_test_ask_of(last); }

int32_t nativane_extension_test_stepper_test_on_level(nativane_extension_test_stepper *stepper,
        nativane_extension_test_f64_fn function, void *user_data)
{
    if (function != NULL && stepper->on_level != NULL)
        return given_already();
    stepper->on_level = function;
    stepper->level_data = user_data;
    return 0;
}

void nativane_extension_test_test_level(double level)
{
    if (last->on_level != NULL)
        last->on_level(last->level_data, level);
}
int32_t nativane_extension_test_test_freed_within(void) { return freed_within; }
