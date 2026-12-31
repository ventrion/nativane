/* A library `nativane-canvas` for the tests of the pens in C++, Python and Go, which shows
 * nothing: the test has the clock and the size in its hand, and sees what it was given to
 * draw. The one that is shipped has a stand-in of its own, whose clock stands still. */
#include "stand_in.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { most_of_name = 63 };

struct nativane_canvas_canvas {
    char value[most_of_name + 1];
    int32_t is_outdated;
    nativane_canvas_string_fn on_change;
    nativane_canvas_fn on_frame;
    void *change_data, *frame_data;
    double *numbers;
    size_t count;
    char *text;
    size_t text_len;
};

static nativane_canvas_canvas *last;
static double width = 300, height = 150, now;
static int32_t is_animated, drawn, tried, animated;
static char message[100];

static int32_t refuse(const char *why)
{
    snprintf(message, sizeof message, "%s", why);
    return NATIVANE_CANVAS_ERROR_VALUE;
}

/* A copy, or NULL if there is nothing. */
static void *copy(const void *from, size_t size)
{
    void *const to = size > 0 ? malloc(size) : NULL;
    if (to != NULL)
        memcpy(to, from, size);
    return to;
}

static void tell_frame(nativane_canvas_canvas *self)
{
    if (self->on_frame != NULL)
        self->on_frame(self->frame_data);
}

/* Whether it is another value, which is there then. -1 if it is too long. */
static int32_t take(nativane_canvas_canvas *self, const char *value, size_t value_len)
{
    if (value_len > most_of_name)
        return -1;
    if (strlen(self->value) == value_len && memcmp(self->value, value, value_len) == 0)
        return 0;
    memcpy(self->value, value, value_len);
    self->value[value_len] = 0;
    self->is_outdated = 1;
    return 1;
}

uint32_t nativane_canvas_version(void) { return NATIVANE_CANVAS_VERSION; }
const char *nativane_canvas_last_error(void) { return message; }

nativane_canvas_canvas *nativane_canvas_canvas_new(void)
{
    nativane_canvas_canvas *const self = calloc(1, sizeof *self);
    if (self != NULL)
        self->is_outdated = 1;
    return last = self;
}

void nativane_canvas_canvas_free(nativane_canvas_canvas *self)
{
    if (self == last)
        last = NULL;
    free(self->numbers);
    free(self->text);
    free(self);
}

void *nativane_canvas_canvas_widget(nativane_canvas_canvas *self)
{
    (void)self;
    return NULL;
}

int32_t nativane_canvas_canvas_set_value(
        nativane_canvas_canvas *self, const char *value, size_t value_len)
{
    const int32_t taken = take(self, value, value_len);
    if (taken < 0)
        return refuse("the name is too long");
    if (taken > 0)
        tell_frame(self);
    return 0;
}

int32_t nativane_canvas_canvas_on_change(
        nativane_canvas_canvas *self, nativane_canvas_string_fn function, void *user_data)
{
    self->on_change = function;
    self->change_data = user_data;
    return 0;
}

int32_t nativane_canvas_canvas_on_frame(
        nativane_canvas_canvas *self, nativane_canvas_fn function, void *user_data)
{
    self->on_frame = function;
    self->frame_data = user_data;
    return 0;
}

int32_t nativane_canvas_canvas_view(nativane_canvas_canvas *self, double *of_width,
        double *of_height, double *time, int32_t *of_animated, int32_t *is_outdated)
{
    *of_width = width;
    *of_height = height;
    *time = now;
    *of_animated = is_animated;
    *is_outdated = self->is_outdated;
    return 0;
}

int32_t nativane_canvas_canvas_tried(nativane_canvas_canvas *self, double of_width, double of_height)
{
    (void)of_width;
    (void)of_height;
    self->is_outdated = 0;
    ++tried;
    return 0;
}

int32_t nativane_canvas_canvas_is_chosen(
        nativane_canvas_canvas *self, const char *name, size_t name_len, int32_t *is_chosen)
{
    *is_chosen = name_len > 0 && strlen(self->value) == name_len
        && memcmp(self->value, name, name_len) == 0;
    return 0;
}

int32_t nativane_canvas_canvas_animate(nativane_canvas_canvas *self)
{
    (void)self;
    ++animated;
    return 0;
}

int32_t nativane_canvas_canvas_measure(nativane_canvas_canvas *self, const char *text,
        size_t text_len, double size, double *of_width, double *of_height)
{
    (void)self;
    (void)text;
    *of_width = (double)text_len * (size == 0 ? 10 : size);
    *of_height = size == 0 ? 10 : size;
    return 0;
}

int32_t nativane_canvas_canvas_draw(nativane_canvas_canvas *self, const double *numbers,
        size_t count, const char *text, size_t text_len)
{
    free(self->numbers);
    free(self->text);
    self->numbers = copy(numbers, count * sizeof *numbers);
    self->count = count;
    self->text = copy(text, text_len);
    self->text_len = text_len;
    self->is_outdated = 0;
    ++drawn;
    return 0;
}

/* Any name is a part. */
int32_t nativane_canvas_canvas_enter(nativane_canvas_canvas *self, const char *text, size_t text_len)
{
    const int32_t taken = take(self, text, text_len);
    if (taken < 0)
        return refuse("the name is too long");
    if (taken > 0) {
        if (self->on_change != NULL)
            self->on_change(self->change_data, self->value, strlen(self->value));
        tell_frame(self);
    }
    return 0;
}

int32_t nativane_canvas_canvas_parts(
        nativane_canvas_canvas *self, nativane_canvas_part_fn function, void *user_data)
{
    (void)self;
    (void)function;
    (void)user_data;
    return 0;
}

int32_t nativane_canvas_canvas_click_part(
        nativane_canvas_canvas *self, const char *name, size_t name_len)
{
    return nativane_canvas_canvas_enter(self, name, name_len);
}

void nativane_canvas_test_view(double of_width, double of_height, double time, int32_t animates)
{
    width = of_width;
    height = of_height;
    now = time;
    is_animated = animates;
}

void nativane_canvas_test_frame(int32_t is_outdated)
{
    if (last == NULL)
        return;
    if (is_outdated)
        last->is_outdated = 1;
    tell_frame(last);
}

void nativane_canvas_test_choose(const char *name)
{
    nativane_canvas_canvas_enter(last, name, strlen(name));
}

size_t nativane_canvas_test_numbers(const double **numbers)
{
    *numbers = last->numbers;
    return last->count;
}

size_t nativane_canvas_test_text(const char **text)
{
    *text = last->text;
    return last->text_len;
}

static int32_t since_last(int32_t *count)
{
    const int32_t before = *count;
    *count = 0;
    return before;
}

int32_t nativane_canvas_test_drawn(void) { return since_last(&drawn); }
int32_t nativane_canvas_test_tried(void) { return since_last(&tried); }
int32_t nativane_canvas_test_animated(void) { return since_last(&animated); }
