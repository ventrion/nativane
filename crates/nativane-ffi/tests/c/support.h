/* What the tests in C share. Each test is a program that prints what is wrong
   and returns 1 at the first failure. */
#ifndef NATIVANE_TEST_SUPPORT_H
#define NATIVANE_TEST_SUPPORT_H

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "nativane.h"

/* From the feature `test-support` of the library. Does what a user does:
   "click", "toggle", "submit", "focus", "close" or "type <text>". */
nva_status nva_test_perform(nva_node node, const char *action);
/* The value of a property as Rust shows it, until the next call. */
const char *nva_test_property(nva_node node, const char *name);

#define CHECK(condition)                                                       \
    do {                                                                       \
        if (!(condition)) {                                                    \
            fprintf(stderr, "%s:%d: not true: %s\nlast error: %s: %s\n",       \
                    __FILE__, __LINE__, #condition, nva_last_error_function(), \
                    nva_last_error_message());                                 \
            exit(1);                                                           \
        }                                                                      \
    } while (0)

#define CHECK_TEXT(found, expected)                                            \
    do {                                                                       \
        const char *found_ = (found);                                          \
        if (strcmp(found_, (expected)) != 0) {                                 \
            fprintf(stderr, "%s:%d: found:    %s\nexpected: %s\n", __FILE__,   \
                    __LINE__, found_, (expected));                             \
            exit(1);                                                           \
        }                                                                      \
    } while (0)

/* The call must fail with this status, and be the last error. */
#define CHECK_REFUSED(call, status)                                            \
    do {                                                                       \
        CHECK((call) == (status));                                             \
        CHECK(nva_last_error() == (status));                                   \
    } while (0)

/* User data of a callback, on the heap so that a use after the release is
   found. The counts outlive it. */
struct counts {
    int calls;
    int releases;
};

struct data {
    struct counts *counts;
};

static inline struct data *data_new(struct counts *counts)
{
    struct data *data = malloc(sizeof *data);
    CHECK(data != NULL);
    data->counts = counts;
    return data;
}

static inline void data_release(void *user_data)
{
    struct data *data = user_data;
    data->counts->releases++;
    free(data);
}

static inline nva_app test_app(void)
{
    nva_app app = nva_app_new(NVA_ABI_VERSION, "org.example.Test", NVA_STRLEN);
    CHECK(app != 0);
    return app;
}

#endif
