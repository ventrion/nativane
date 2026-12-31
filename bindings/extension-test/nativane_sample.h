/* The header of the extension `nativane-sample` of the architecture document, section 11,
 * as the generator will write it, for the tests of the bindings. */
#ifndef NATIVANE_SAMPLE_H
#define NATIVANE_SAMPLE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The version of this header, 0.1: the major part in the upper 16 bits. */
#define NATIVANE_SAMPLE_VERSION 1

#ifndef NATIVANE_SAMPLE_API
#ifdef _WIN32
#define NATIVANE_SAMPLE_API __declspec(dllexport)
#else
#define NATIVANE_SAMPLE_API __attribute__((visibility("default")))
#endif
#endif

/* An instance of the kind Stepper: a number that the user changes with two buttons. */
typedef struct nativane_sample_stepper nativane_sample_stepper;

/* How the number looks. */
typedef enum nativane_sample_tone {
    NATIVANE_SAMPLE_TONE_PLAIN = 0,
    NATIVANE_SAMPLE_TONE_STRONG = 1
} nativane_sample_tone;

typedef void (*nativane_sample_f64_fn)(void *user_data, double value);
typedef void (*nativane_sample_i32_fn)(void *user_data, int32_t value);
typedef void (*nativane_sample_string_fn)(void *user_data, const char *value, size_t value_len);
typedef void (*nativane_sample_part_fn)(void *user_data, const char *name, size_t name_len,
        const char *text, size_t text_len, double x, double y, double width, double height);

NATIVANE_SAMPLE_API uint32_t nativane_sample_version(void);
NATIVANE_SAMPLE_API const char *nativane_sample_last_error(void);

NATIVANE_SAMPLE_API nativane_sample_stepper *nativane_sample_stepper_new(void);
NATIVANE_SAMPLE_API void *nativane_sample_stepper_widget(nativane_sample_stepper *stepper);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_set_amount(
        nativane_sample_stepper *stepper, double amount);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_on_change(
        nativane_sample_stepper *stepper, nativane_sample_f64_fn function, void *user_data);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_reset(nativane_sample_stepper *stepper);
/* Whether it goes on from the other end, the unit behind the number, of 15 bytes at most,
 * and the tone. For each a function sets it, an event tells that it is another one, and a
 * call does what the user would do to choose it. */
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_set_wraps(
        nativane_sample_stepper *stepper, int32_t wraps);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_on_wraps_change(
        nativane_sample_stepper *stepper, nativane_sample_i32_fn function, void *user_data);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_wrap(
        nativane_sample_stepper *stepper, int32_t wraps);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_set_unit(
        nativane_sample_stepper *stepper, const char *unit, size_t unit_len);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_on_unit_change(
        nativane_sample_stepper *stepper, nativane_sample_string_fn function, void *user_data);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_rename(
        nativane_sample_stepper *stepper, const char *unit, size_t unit_len);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_set_tone(
        nativane_sample_stepper *stepper, int32_t tone);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_on_tone_change(
        nativane_sample_stepper *stepper, nativane_sample_i32_fn function, void *user_data);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_paint(
        nativane_sample_stepper *stepper, int32_t tone);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_enter(
        nativane_sample_stepper *stepper, const char *text, size_t text_len);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_parts(
        nativane_sample_stepper *stepper, nativane_sample_part_fn function, void *user_data);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_click_part(
        nativane_sample_stepper *stepper, const char *name, size_t name_len);
NATIVANE_SAMPLE_API void nativane_sample_stepper_free(nativane_sample_stepper *stepper);

/* For the tests alone: what an application never calls. */

/* 1 with GTK: the stand-in without it has no widget that could be shown. */
NATIVANE_SAMPLE_API int32_t nativane_sample_test_has_widget(void);
/* The next `new` finds out this number, or fails. */
NATIVANE_SAMPLE_API void nativane_sample_test_begin(double amount, int32_t fails);
/* The instance that was made last, or NULL once it is freed, and how many there are. */
NATIVANE_SAMPLE_API nativane_sample_stepper *nativane_sample_test_last(void);
NATIVANE_SAMPLE_API int32_t nativane_sample_test_count(void);
/* The user presses a button. */
NATIVANE_SAMPLE_API void nativane_sample_test_step(double by);
/* A library that is newer than the binding: the tone is this number, which may be one that
 * the header does not have, and an event tells of it. */
NATIVANE_SAMPLE_API void nativane_sample_test_tell_tone(int32_t tone);
/* The next `free` calls the function of the amount first, which the contract forbids. */
NATIVANE_SAMPLE_API void nativane_sample_test_tell_on_free(void);
/* The loop comes back to the library. */
NATIVANE_SAMPLE_API void nativane_sample_test_idle(void);
NATIVANE_SAMPLE_API double nativane_sample_test_amount(void);
NATIVANE_SAMPLE_API int32_t nativane_sample_test_wraps(void);
NATIVANE_SAMPLE_API const char *nativane_sample_test_unit(void);
NATIVANE_SAMPLE_API int32_t nativane_sample_test_tone(void);
/* How often a function that sets a property has given it another value. */
NATIVANE_SAMPLE_API int32_t nativane_sample_test_given(void);

#ifdef __cplusplus
}
#endif

#endif
