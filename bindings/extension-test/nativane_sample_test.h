/* What the library nativane_sample.c has for the tests alone: what its user does, and what
 * its widget has. */
#ifndef NATIVANE_SAMPLE_TEST_H
#define NATIVANE_SAMPLE_TEST_H

#include "include/nativane_sample.h"

#ifdef __cplusplus
extern "C" {
#endif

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
/* Whether the stand-in says that it has a widget, for a test that never shows it. */
NATIVANE_SAMPLE_API void nativane_sample_test_show_something(int32_t is_there);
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
