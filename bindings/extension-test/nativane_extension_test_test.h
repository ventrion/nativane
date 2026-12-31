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
/* A library that is newer than the binding: the tone is this number, which may be one that
 * the header does not have, and an event tells of it. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_tell_tone(int32_t tone);
/* The next `free` calls the function of the amount first, which the contract forbids. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_tell_on_free(void);
/* Whether the stand-in says that it has a widget, for a test that never shows it. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_show_something(int32_t is_there);
/* The loop comes back to the library. */
NATIVANE_EXTENSION_TEST_API void nativane_extension_test_test_idle(void);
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
