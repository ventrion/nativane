/* The loop of Node and that of the platform on one thread. See loop.c. */
#ifndef NATIVANE_TYPESCRIPT_LOOP_H
#define NATIVANE_TYPESCRIPT_LOOP_H

#include <node_api.h>
#include <stdbool.h>

/* Adds `loopRun` to what the addon exports, and in a build for the tests what they
   ask the loop. Returns false if Node could not. */
bool nativane_add_loop(napi_env env, napi_value exports);

/* Does what had to wait as the library has called on another stack than that of the thread, where
   no JavaScript runs: tells the applications that something was lost, and releases what the
   library has released. In calls.c. */
void nativane_catch_up(napi_env env);

/* A function of the application has run, which may have begun something that Node now waits
   for. Does nothing outside of a step. */
void nativane_has_reacted(void);

#ifdef NATIVANE_TEST_SUPPORT
/* See nested.c. */
napi_value nativane_test_nested(napi_env env, napi_callback_info info);
napi_value nativane_test_is_nested(napi_env env, napi_callback_info info);
napi_value nativane_test_end_nested(napi_env env, napi_callback_info info);
#endif

#endif
