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

typedef void (*nativane_sample_f64_fn)(void *user_data, double value);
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
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_enter(
        nativane_sample_stepper *stepper, const char *text, size_t text_len);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_parts(
        nativane_sample_stepper *stepper, nativane_sample_part_fn function, void *user_data);
NATIVANE_SAMPLE_API int32_t nativane_sample_stepper_click_part(
        nativane_sample_stepper *stepper, const char *name, size_t name_len);
NATIVANE_SAMPLE_API void nativane_sample_stepper_free(nativane_sample_stepper *stepper);

/* For the tests alone: what an application never calls. */

/* The next `new` finds out this number, or fails. */
NATIVANE_SAMPLE_API void nativane_sample_test_begin(double amount, int32_t fails);
/* The instance that was made last, or NULL once it is freed, and how many there are. */
NATIVANE_SAMPLE_API nativane_sample_stepper *nativane_sample_test_last(void);
NATIVANE_SAMPLE_API int32_t nativane_sample_test_count(void);
/* The user presses a button. */
NATIVANE_SAMPLE_API void nativane_sample_test_step(double by);
/* The loop comes back to the library. */
NATIVANE_SAMPLE_API void nativane_sample_test_idle(void);
NATIVANE_SAMPLE_API double nativane_sample_test_amount(void);
/* How often `set_amount` has given it another number. */
NATIVANE_SAMPLE_API int32_t nativane_sample_test_given(void);

#ifdef __cplusplus
}
#endif

#endif
