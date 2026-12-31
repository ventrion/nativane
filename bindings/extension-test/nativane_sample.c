/* The library of the extension `nativane-sample` for the tests of the bindings: with
 * SAMPLE_GTK a spin button of GTK4, and else a stand-in without a widget. It keeps the
 * contract of section 11 of the architecture document as a real one does. */
#include "nativane_sample.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef SAMPLE_GTK
#include <gtk/gtk.h>
#endif

enum { most_waiting = 16 };

struct nativane_sample_stepper {
    double amount;
    int32_t given;
    nativane_sample_f64_fn on_change;
    void *user_data;
    /* What has happened before the function was given. */
    double waiting[most_waiting];
    int count;
#ifdef SAMPLE_GTK
    GtkWidget *button;
    guint idle;
    gboolean is_setting;
#endif
};

static char message[200];
static nativane_sample_stepper *last;
static int32_t count, fails;
static double begins_with = -1;

static int32_t refuse(const char *why, const char *text, size_t length)
{
    snprintf(message, sizeof message, why, (int)(length < 50 ? length : 50), text);
    return -9;
}

uint32_t nativane_sample_version(void) { return NATIVANE_SAMPLE_VERSION; }
const char *nativane_sample_last_error(void) { return message; }

static void tell(nativane_sample_stepper *stepper)
{
    int i, told = stepper->on_change != NULL ? stepper->count : 0;
    for (i = 0; i < told; ++i)
        stepper->on_change(stepper->user_data, stepper->waiting[i]);
    stepper->count -= told;
}

/* The number is another one, but not by a function that sets it. */
static void changed(nativane_sample_stepper *stepper, double amount)
{
    stepper->amount = amount;
    if (stepper->count < most_waiting)
        stepper->waiting[stepper->count++] = amount;
}

#ifdef SAMPLE_GTK
static gboolean back_in_loop(gpointer data)
{
    nativane_sample_stepper *const stepper = data;
    stepper->idle = 0;
    tell(stepper);
    return G_SOURCE_REMOVE;
}

static void value_changed(GtkSpinButton *button, gpointer data)
{
    nativane_sample_stepper *const stepper = data;
    if (stepper->is_setting)
        return;
    changed(stepper, gtk_spin_button_get_value(button));
    tell(stepper);
}
#endif

/* What the user does. */
static void choose(nativane_sample_stepper *stepper, double amount)
{
#ifdef SAMPLE_GTK
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(stepper->button), amount);
#else
    changed(stepper, amount);
    tell(stepper);
#endif
}

nativane_sample_stepper *nativane_sample_stepper_new(void)
{
    nativane_sample_stepper *stepper;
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
#ifdef SAMPLE_GTK
    stepper->button = gtk_spin_button_new_with_range(0, 100, 1);
    g_object_ref_sink(stepper->button);
    g_signal_connect(stepper->button, "value-changed", G_CALLBACK(value_changed), stepper);
    stepper->idle = g_idle_add(back_in_loop, stepper);
#endif
    if (begins_with >= 0)
        changed(stepper, begins_with);
    begins_with = -1;
    last = stepper;
    ++count;
    return stepper;
}

void nativane_sample_stepper_free(nativane_sample_stepper *stepper)
{
    if (stepper == last)
        last = NULL;
    --count;
#ifdef SAMPLE_GTK
    if (stepper->idle != 0)
        g_source_remove(stepper->idle);
    g_signal_handlers_disconnect_by_data(stepper->button, stepper);
    g_object_unref(stepper->button);
#endif
    free(stepper);
}

void *nativane_sample_stepper_widget(nativane_sample_stepper *stepper)
{
#ifdef SAMPLE_GTK
    return stepper->button;
#else
    (void)stepper;
    return NULL;
#endif
}

int32_t nativane_sample_stepper_set_amount(nativane_sample_stepper *stepper, double amount)
{
    char text[40];
    if (!(amount >= 0)) {
        snprintf(text, sizeof text, "%g", amount);
        return refuse("the amount cannot be %.*s", text, strlen(text));
    }
    if (stepper->amount == amount)
        return 0;
    stepper->amount = amount;
    ++stepper->given;
#ifdef SAMPLE_GTK
    stepper->is_setting = TRUE;
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(stepper->button), amount);
    stepper->is_setting = FALSE;
#endif
    return 0;
}

int32_t nativane_sample_stepper_on_change(
        nativane_sample_stepper *stepper, nativane_sample_f64_fn function, void *user_data)
{
    if (function != NULL && stepper->on_change != NULL)
        return refuse("the function was given already%.*s", "", 0);
    stepper->on_change = function;
    stepper->user_data = user_data;
    return 0;
}

int32_t nativane_sample_stepper_reset(nativane_sample_stepper *stepper)
{
    choose(stepper, 0);
    return 0;
}

int32_t nativane_sample_stepper_enter(
        nativane_sample_stepper *stepper, const char *text, size_t text_len)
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

int32_t nativane_sample_stepper_parts(
        nativane_sample_stepper *stepper, nativane_sample_part_fn function, void *user_data)
{
    (void)stepper;
    function(user_data, "less", 4, "Less", 4, 0, 0, 20, 20);
    function(user_data, "more", 4, "More", 4, 20, 0, 20, 20);
    return 0;
}

int32_t nativane_sample_stepper_click_part(
        nativane_sample_stepper *stepper, const char *name, size_t name_len)
{
    const int is_less = name_len == 4 && memcmp(name, "less", 4) == 0;
    if (!is_less && !(name_len == 4 && memcmp(name, "more", 4) == 0))
        return refuse("there is no part \"%.*s\"", name, name_len);
    choose(stepper, stepper->amount + (is_less ? -1 : 1));
    return 0;
}

void nativane_sample_test_begin(double amount, int32_t is_to_fail)
{
    begins_with = amount;
    fails = is_to_fail;
}

nativane_sample_stepper *nativane_sample_test_last(void) { return last; }
int32_t nativane_sample_test_count(void) { return count; }
void nativane_sample_test_step(double by) { choose(last, last->amount + by); }
void nativane_sample_test_idle(void) { tell(last); }
double nativane_sample_test_amount(void) { return last->amount; }
int32_t nativane_sample_test_given(void) { return last->given; }
