/* What the library nativane_extension_test.c has for the tests alone: what its user does, and what
 * its widget has. */
#ifndef NATIVANE_EXTENSION_TEST_TEST_H
#define NATIVANE_EXTENSION_TEST_TEST_H

#include "include/nativane_extension_test.h"

#ifdef __cplusplus
extern "C" {
#endif

/* The next `new` finds out this number, or fails. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_begin(double amount, int32_t fails);
/* The instance that was made last, or NULL once it is freed, and how many there are. */
NATIVANE_EXTENSION_TEST_API nativane_extension_test_stepper *nativane_extension_test_test_last(void);
NATIVANE_EXTENSION_TEST_API int32_t nativane_extension_test_test_count(void);
/* The user presses a button. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_step(double by);
/* The widget goes from the number that it was given on to this one and tells of it, as a
 * server leads a browser on to another address, and keeps it when it is given the former one
 * again. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_lead(double to);
/* The status with which it keeps it, instead of that of the header. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_keep_with(int32_t status);
/* What the application has handled since the last `new`: each event with the number of that moment,
 * such as "change 3;limit 100;". */
NATIVANE_EXTENSION_TEST_API const char *nativane_extension_test_test_heard(void);
/* What the library does when it is told of that, until the next `new`. The status is returned. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_on_heard(
        int32_t (*function)(void *user_data), void *user_data);
/* The next time the user presses a button too, or the library refuses it. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_when_heard(double step, int32_t refuses);
/* A library that is newer than the binding: the tone is this number, which may be one that
 * the header does not have, and an event tells of it. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_tell_tone(int32_t tone);
/* The next `free` calls the function of the amount first, which the contract forbids. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_tell_on_free(void);
/* The function for the amount that was given last is called with what it was given, also if its
 * instance is freed, which the contract forbids. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_tell_late(double amount);
/* The same on a thread of its own, which the contract forbids too, and which is not waited for:
 * `told_elsewhere` says whether the function has returned there. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_tell_elsewhere(double amount);
NATIVANE_EXTENSION_TEST_API int32_t nativane_extension_test_test_told_elsewhere(void);
/* Whether the stand-in says that it has a widget, for a test that never shows it. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_show_something(int32_t is_there);
/* The loop comes back to the library. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_idle(void);
/* An event that only the package of an extension hears. The library tells of it in `ask`, for the
 * instance that was made last, and goes on with that when the function has returned. `ask_of` is
 * the same as a call of the extension, which has an instance. */
NATIVANE_EXTENSION_TEST_API int32_t nativane_extension_test_stepper_test_on_ask(
        nativane_extension_test_stepper *stepper, nativane_extension_test_fn function, void *user_data);
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_ask(void);
NATIVANE_EXTENSION_TEST_API int32_t nativane_extension_test_stepper_test_ask_of(
        nativane_extension_test_stepper *stepper);
/* The same with a value, which `level` tells for the instance that was made last. */
NATIVANE_EXTENSION_TEST_API int32_t nativane_extension_test_stepper_test_on_level(
        nativane_extension_test_stepper *stepper, nativane_extension_test_f64_fn function, void *user_data);
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_level(double level);
/* Since the last `ask`: -1 if no instance was freed, 1 if one was within it, which the contract
 * forbids, and else 0. */
NATIVANE_EXTENSION_TEST_API int32_t nativane_extension_test_test_freed_within(void);
NATIVANE_EXTENSION_TEST_API double nativane_extension_test_test_amount(void);
NATIVANE_EXTENSION_TEST_API int32_t nativane_extension_test_test_wraps(void);
NATIVANE_EXTENSION_TEST_API const char *nativane_extension_test_test_unit(void);
NATIVANE_EXTENSION_TEST_API int32_t nativane_extension_test_test_tone(void);
/* The drawing that it shows: how many numbers, and where they are, and the text. */
NATIVANE_EXTENSION_TEST_API size_t nativane_extension_test_test_numbers(const double **numbers);
NATIVANE_EXTENSION_TEST_API const char *nativane_extension_test_test_text(void);
/* How often a function that sets the amount was called. */
NATIVANE_EXTENSION_TEST_API int32_t nativane_extension_test_test_calls(void);
/* How often a function that sets a property has given it another value. */
NATIVANE_EXTENSION_TEST_API int32_t nativane_extension_test_test_given(void);

#ifdef __cplusplus
}
#endif

#endif
