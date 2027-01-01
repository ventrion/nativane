/* What the library in stand_in.c has for the tests of the pens alone. All of it is about the
 * instance that was made last. */
#ifndef NATIVANE_CANVAS_STAND_IN_H
#define NATIVANE_CANVAS_STAND_IN_H

#include "../include/nativane_canvas.h"

#ifdef __cplusplus
extern "C" {
#endif

/* What `view` says from now on, also of instances that come. */
NATIVANE_CANVAS_API void nativane_canvas_test_view(
        double width, double height, double time, int32_t is_animated);
/* The next picture comes, for a reason of the library or only because the pen has asked. */
NATIVANE_CANVAS_API void nativane_canvas_test_frame(int32_t is_outdated);
/* The user chooses the part of this name. */
NATIVANE_CANVAS_API void nativane_canvas_test_choose(const char *name);
/* The drawing that it shows: how many numbers, and where they are, and the text. */
NATIVANE_CANVAS_API size_t nativane_canvas_test_numbers(const double **numbers);
NATIVANE_CANVAS_API size_t nativane_canvas_test_text(const char **text);
/* How often these were called since the last question. */
NATIVANE_CANVAS_API int32_t nativane_canvas_test_drawn(void);
NATIVANE_CANVAS_API int32_t nativane_canvas_test_tried(void);
NATIVANE_CANVAS_API int32_t nativane_canvas_test_animated(void);

#ifdef __cplusplus
}
#endif

#endif
