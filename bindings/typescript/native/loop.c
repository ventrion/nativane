/* The loop of Node and that of the platform on one thread, of which only one can
   wait. Node keeps its own, as nothing that a handler awaits would go on otherwise,
   and the application runs in steps (nva_app_step) where Node would wait:

   - Before libuv waits, it calls `on_prepare`. That runs a step, which waits for the
     platform for as long as libuv would have waited for Node. libuv itself then only
     looks at what is there, as the idle handle is active.
   - Meanwhile a thread of the addon, the watcher, waits for what libuv waits for.
     When something is there it ends the step with an empty task, which nva_app_post
     takes from any thread.
   - While the platform runs a loop of its own, as for a menu that is open, the step
     does not return. Tasks run all the same, so one has libuv do its work from within.
     libuv says that uv_run must not be called from one of its callbacks, and this does
     it. It happens when a step takes longer than some ms, for whatever reason. It does not
     wait and is never nested, and no JavaScript is under way then.
   - What a handler begins in such a loop, a timer for example, is something else to wait
     for. So the watcher is told after each handler.

   Where the watcher cannot know what libuv waits for, a step waits for 16 ms at most.

   Everything belongs to one thread of Node: each worker has a loop and a driver of its
   own. See docs/adr/0039-the-loop-of-node.md. */
/* For uv.h, which needs more of the system than C11 has. */
#define _GNU_SOURCE
#define NAPI_VERSION 9
#include "loop.h"

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include <uv.h>

#ifdef __APPLE__
#include <sys/event.h>
#include <sys/time.h>
#include <unistd.h>
#elif !defined(_WIN32)
#include <poll.h>
#include <unistd.h>
#endif

#include "nativane.h"

#ifdef _MSC_VER
#define NATIVANE_THREAD __declspec(thread)
#else
#define NATIVANE_THREAD _Thread_local
#endif

/* How long a step waits where nobody watches for libuv, in ms. */
#define TICK 16
/* How long a step waits if there is another application on the thread whose loop is not
   the same, in ms. So it is without a screen only. */
#define TURN_ABOUT 10
/* How long a step may take to return before the platform is taken to run a loop of its
   own, in ms. */
#define STUCK 8
/* How long Node goes round without a step while it has something to do at once, in ms, and
   as long from within one. It may do so several hundred times in that time, and a step takes
   longer than a round. */
#define BUSY 4

#define NEVER UINT64_MAX

/* An application that runs. */
typedef struct application {
    nva_app handle;
    /* The function that is told of the end. */
    napi_ref ended;
    bool has_begun, is_over;
    struct application *next;
} application;

/* What the watcher is to do. */
typedef enum {
    /* Nothing, until the next step. */
    SLEEP,
    /* To look whether the step returns, as Node has something to do already. */
    LOOK,
    /* To wait for libuv, and then to look. */
    WATCH
} task;

typedef struct {
    napi_env env;
    uv_loop_t *loop;
    uv_prepare_t prepare;
    uv_idle_t idle;
    napi_async_cleanup_hook_handle cleanup;
    int open_handles;
    application *applications;
    /* Whether libuv runs within a step. */
    bool is_within;
    /* When the last step was over, in ns. */
    uint64_t rested;

    /* Whether the watcher cannot wait for libuv. */
    bool is_blind;
    bool has_watcher;
    uv_thread_t watcher;
#ifndef _WIN32
    /* What is written to the second ends the wait of the watcher. */
    uv_file poke[2];
#endif
#ifdef __APPLE__
    int queue;
#endif

    /* For both threads, with `mutex`. */
    uv_mutex_t mutex;
    uv_cond_t changed;
    bool is_leaving;
    task task;
    /* How often it was told what to do. */
    uint64_t told;
    /* The number of the step, and the application whose step it is, 0 between two. */
    uint64_t step;
    nva_app stepping;
    /* The step within which libuv was last asked to do its work. */
    uint64_t asked;
    /* Whether the watcher looks at the clock every few ms, and needs no signal. */
    bool is_looking;
    /* When libuv has a timer that is due, and until when the watcher waits for it, in
       ns; 0 if it does not wait. */
    uint64_t due;
    uint64_t waits_until;

    /* For the tests. */
    double steps, rounds_within;
} driver;

static NATIVANE_THREAD driver *here;

#ifdef NATIVANE_TEST_SUPPORT
/* Whether the next driver is to be blind. */
static NATIVANE_THREAD bool is_to_be_blind;
#endif

/* ---- The watcher ---- */

static void do_nothing(void *user_data)
{
    (void)user_data;
}

static void serve(void *user_data);

/* The ms from now until `when`, and -1 for never. Rounded up, as a wait that ends too
   early finds nothing. */
static int ms_until(uint64_t when)
{
    if (when == NEVER)
        return -1;
    uint64_t now = uv_hrtime();
    if (when <= now)
        return 0;
    uint64_t left = (when - now + 999999) / 1000000;
    return left < 86400000 ? (int)left : 86400000;
}

/* Ends the wait of the watcher in `wait_for_libuv`. */
static void poke(driver *all)
{
#ifdef _WIN32
    /* libuv takes one without a request for a call to wake up, and so does this. */
    if (!all->is_blind)
        PostQueuedCompletionStatus(all->loop->iocp, 0, 0, NULL);
#else
    /* If it is full, the wait ends anyway. */
    ssize_t written = write(all->poke[1], "", 1);
    (void)written;
#endif
}

#ifndef _WIN32
static void forget_pokes(driver *all)
{
    char taken[64];
    while (read(all->poke[0], taken, sizeof taken) > 0) {
    }
}
#endif

/* Waits until libuv has something to do, until `until` or until it is poked. Nothing of
   it is taken away from libuv. */
static void wait_for_libuv(driver *all, uint64_t until)
{
#if defined(_WIN32)
    /* The port tells of each thing once, so it gets back what is for libuv. */
    DWORD bytes = 0;
    ULONG_PTR key = 0;
    OVERLAPPED *request = NULL;
    int ms = ms_until(until);
    GetQueuedCompletionStatus(all->loop->iocp, &bytes, &key, &request,
            ms < 0 ? INFINITE : (DWORD)ms);
    if (request != NULL)
        PostQueuedCompletionStatus(all->loop->iocp, bytes, key, request);
#elif defined(__APPLE__)
    /* macOS puts timers off to save power, by 10 ms and more, unless they are critical. */
    struct kevent changes[3], event;
    int count = 0;
    EV_SET(&changes[count++], uv_backend_fd(all->loop), EVFILT_READ, EV_ADD | EV_ONESHOT, 0, 0,
            NULL);
    EV_SET(&changes[count++], all->poke[0], EVFILT_READ, EV_ADD | EV_ONESHOT, 0, 0, NULL);
    if (until != NEVER)
        EV_SET(&changes[count++], 1, EVFILT_TIMER, EV_ADD | EV_ONESHOT,
                NOTE_USECONDS | NOTE_CRITICAL, (intptr_t)ms_until(until) * 1000, NULL);
    kevent(all->queue, changes, count, &event, 1, NULL);
    if (until != NEVER) {
        EV_SET(&changes[0], 1, EVFILT_TIMER, EV_DELETE, 0, 0, NULL);
        /* It is gone if it was the timer that has ended the wait. */
        kevent(all->queue, changes, 1, NULL, 0, NULL);
    }
    forget_pokes(all);
#else
    struct pollfd both[2] = {
        {.fd = uv_backend_fd(all->loop), .events = POLLIN},
        {.fd = all->poke[0], .events = POLLIN},
    };
    poll(both, 2, ms_until(until));
    forget_pokes(all);
#endif
}

/* With the mutex. Whether the step is still under way, and nothing else is to be done. */
static bool is_still(const driver *all, uint64_t step)
{
    return !all->is_leaving && all->task == SLEEP && all->stepping != 0 && all->step == step;
}

/* With the mutex, which it lets go of meanwhile: nva_app_post may wait for another thread. */
static void post(driver *all, nva_task_fn run)
{
    nva_app app = all->stepping;
    uv_mutex_unlock(&all->mutex);
    /* If the application has ended meanwhile, so has the step. */
    nva_app_post(app, run, run == serve ? all : NULL, NULL);
    uv_mutex_lock(&all->mutex);
}

/* On Windows, libuv finds nothing while another thread that waited at its port is awake.
   So the watcher sleeps from the moment when it has ended a step until the next one, for
   which libuv has looked in between. */
static void watch(void *argument)
{
    driver *all = argument;
    uv_mutex_lock(&all->mutex);
    while (!all->is_leaving) {
        if (all->task == SLEEP) {
            uv_cond_wait(&all->changed, &all->mutex);
            continue;
        }
        uint64_t step = all->step, told = all->told;
        bool is_to_wait = all->task == WATCH;
        if (is_to_wait && all->is_blind) {
            /* The step ends by itself. */
            uint64_t now = uv_hrtime();
            if (all->due > now) {
                uv_cond_timedwait(&all->changed, &all->mutex, all->due - now);
                continue;
            }
        } else if (is_to_wait) {
            uint64_t until = all->waits_until = all->due;
            uv_mutex_unlock(&all->mutex);
            wait_for_libuv(all, until);
            uv_mutex_lock(&all->mutex);
            all->waits_until = 0;
            /* There is something else to wait for. */
            if (all->is_leaving || all->told != told)
                continue;
        }
        all->task = SLEEP;
        /* Once the platform is known to run a loop of its own there is nothing to wait for.
           The library keeps what is posted from holding up what the user does. */
        if (all->asked != step) {
            if (is_to_wait && !all->is_blind && is_still(all, step))
                post(all, do_nothing);
            uint64_t end = uv_hrtime() + STUCK * UINT64_C(1000000);
            all->is_looking = true;
            for (uint64_t now = uv_hrtime(); now < end && is_still(all, step); now = uv_hrtime())
                uv_cond_timedwait(&all->changed, &all->mutex, end - now);
            all->is_looking = false;
        }
        if (is_still(all, step)) {
            all->asked = step;
            post(all, serve);
        }
    }
    uv_mutex_unlock(&all->mutex);
}

/* If the system gives no thread, the application runs without it, but Node then waits for
   as long as the platform runs a loop of its own. */
static void start_watcher(driver *all)
{
    all->is_leaving = false;
    all->task = SLEEP;
    all->has_watcher = uv_thread_create(&all->watcher, watch, all) == 0;
    if (!all->has_watcher)
        all->is_blind = true;
}

static void end_watcher(driver *all)
{
    if (!all->has_watcher)
        return;
    uv_mutex_lock(&all->mutex);
    all->is_leaving = true;
    uv_cond_signal(&all->changed);
    bool is_waiting = all->waits_until != 0;
    uv_mutex_unlock(&all->mutex);
    if (is_waiting)
        poke(all);
    uv_thread_join(&all->watcher);
    all->has_watcher = false;
}

/* With the mutex. */
static void tell_watcher(driver *all, task task, int ms)
{
    all->told++;
    all->task = task;
    all->due = ms < 0 ? NEVER : uv_hrtime() + (uint64_t)ms * 1000000;
    if (all->waits_until != 0) {
        /* It looks again when it wakes up. Only if that is too late it is woken now; the
           same timer is due at another moment each time, by less than 1 ms. */
        if (all->due < all->waits_until && all->waits_until - all->due > 1000000)
            poke(all);
    } else if (task != LOOK || !all->is_looking) {
        /* Node may go round many thousand times a second when it has something to do. */
        uv_cond_signal(&all->changed);
    }
}

/* ---- The steps ---- */

/* The ms for which the step may wait now, -1 for any time: as long as libuv would, and not
   longer than a tick if nobody would notice that it has something to do. 0 also if libuv has
   to go round first, as for a connection that was opened since it has last looked. */
static int time_to_wait(driver *all)
{
    uv_update_time(all->loop);
    int ms = uv_backend_timeout(all->loop);
    return all->is_blind && (ms < 0 || ms > TICK) ? TICK : ms;
}

void nativane_has_reacted(void)
{
    driver *all = here;
    /* When libuv runs within the step, `serve` does this after it. */
    if (all == NULL || all->stepping == 0 || all->is_within)
        return;
    int ms = time_to_wait(all);
    uv_mutex_lock(&all->mutex);
    tell_watcher(all, ms == 0 ? LOOK : WATCH, ms);
    uv_mutex_unlock(&all->mutex);
}

/* Whether Node is about to end the environment, as when a worker calls `process.exit`. */
static bool is_ending(napi_env env)
{
    napi_handle_scope scope;
    if (napi_open_handle_scope(env, &scope) != napi_ok)
        return true;
    napi_value script, result;
    bool runs = napi_create_string_utf8(env, "0", 1, &script) == napi_ok
            && napi_run_script(env, script, &result) == napi_ok;
    napi_close_handle_scope(env, scope);
    return !runs;
}

/* Runs in a step that does not return, in a turn of the application. */
static void serve(void *user_data)
{
    driver *all = user_data;
    uv_mutex_lock(&all->mutex);
    /* One that comes late, when the step has returned after all, has nothing to do. */
    bool is_late = all->stepping == 0 || all->asked != all->step;
    uv_mutex_unlock(&all->mutex);
    if (is_late || all->is_within)
        return;
    all->is_within = true;
    uint64_t end = uv_hrtime() + BUSY * UINT64_C(1000000);
    do {
        all->rounds_within++;
        uv_run(all->loop, UV_RUN_NOWAIT);
        if (is_ending(all->env)) {
            /* Node has asked for it with uv_stop, which this run has taken. */
            uv_stop(all->loop);
            break;
        }
    } while (uv_backend_timeout(all->loop) == 0 && uv_hrtime() < end);
    all->is_within = false;
    nativane_has_reacted();
}

/* Tells JavaScript that an application has ended, with the status and what was wrong. */
static void tell_end(driver *all, napi_ref ended, int32_t status)
{
    napi_env env = all->env;
    napi_handle_scope scope;
    if (napi_open_handle_scope(env, &scope) != napi_ok)
        return;
    napi_value global, function, arguments[2];
    const char *message = status < 0 ? nva_last_error_message() : "";
    if (napi_create_int32(env, status, &arguments[0]) == napi_ok
            && napi_create_string_utf8(env, message, NAPI_AUTO_LENGTH, &arguments[1]) == napi_ok
            && napi_get_global(env, &global) == napi_ok
            && napi_get_reference_value(env, ended, &function) == napi_ok
            && napi_make_callback(env, NULL, global, function, 2, arguments, NULL)
                    == napi_pending_exception) {
        napi_value exception;
        if (napi_get_and_clear_last_exception(env, &exception) == napi_ok)
            napi_fatal_exception(env, exception);
    }
    napi_delete_reference(env, ended);
    napi_close_handle_scope(env, scope);
}

/* Runs a step of one application, which waits for `ms`. */
static void step(driver *all, application *one, int ms)
{
    uv_mutex_lock(&all->mutex);
    all->step++;
    all->steps++;
    all->stepping = one->handle;
    tell_watcher(all, ms == 0 ? LOOK : WATCH, ms);
    uv_mutex_unlock(&all->mutex);

    nativane_catch_up(all->env);
    int32_t status = nva_app_step(one->handle, ms);

    uv_mutex_lock(&all->mutex);
    all->stepping = 0;
    uv_mutex_unlock(&all->mutex);
    one->has_begun = true;
    all->rested = uv_hrtime();
    if (status == 1)
        return;
    one->is_over = true;
    tell_end(all, one->ended, status);
}

static void remove_ended(driver *all)
{
    for (application **place = &all->applications; *place != NULL;) {
        application *one = *place;
        if (one->is_over) {
            *place = one->next;
            free(one);
        } else {
            place = &one->next;
        }
    }
}

/* Whether Node may go round once more before the next step. The first one of an application,
   which shows its interface, does not wait. */
static bool can_wait(const driver *all)
{
    for (const application *one = all->applications; one != NULL; one = one->next) {
        if (!one->has_begun)
            return false;
    }
    return uv_hrtime() - all->rested < BUSY * UINT64_C(1000000);
}

static void stay_awake(uv_idle_t *handle)
{
    (void)handle;
}

static void on_prepare(uv_prepare_t *handle)
{
    driver *all = handle->data;
    if (all->is_within)
        return;
    uv_idle_stop(&all->idle);
    if (time_to_wait(all) == 0 && can_wait(all)) {
        uv_idle_start(&all->idle, stay_awake);
        return;
    }
    /* All but the first get what waits, and that one waits. On a platform it does so for
       all. What a step calls may add an application, at the end, but takes none away. */
    application *first = all->applications;
    for (application *one = first->next; one != NULL; one = one->next)
        step(all, one, 0);
    int ms = time_to_wait(all);
    if (first->next != NULL && (ms < 0 || ms > TURN_ABOUT)
            && nva_app_has(first->handle, NVA_CAPABILITY_NATIVE_HOST) != 1)
        ms = TURN_ABOUT;
    step(all, first, ms);
    remove_ended(all);
    if (all->applications != NULL) {
        uv_idle_start(&all->idle, stay_awake);
        return;
    }
    uv_prepare_stop(&all->prepare);
    end_watcher(all);
}

/* ---- The driver of a thread ---- */

/* Whether libuv waits for what the watcher would wait for. Node promises the functions of
   libuv to addons, but on Windows there is none for this: it is a field of the loop, whose
   place the header of another version may not know. So it is tried with a loop of its own. */
static bool can_watch(uv_loop_t *loop)
{
#ifdef _WIN32
    (void)loop;
    if (uv_loop_size() != sizeof(uv_loop_t))
        return false;
    uv_loop_t probe;
    uv_async_t async;
    if (uv_loop_init(&probe) != 0)
        return false;
    bool is_found = false;
    DWORD kind = 0;
    if (uv_async_init(&probe, &async, NULL) == 0) {
        DWORD bytes = 0;
        ULONG_PTR key = 0;
        OVERLAPPED *request = NULL;
        /* A handle at all, before it is asked. */
        if (probe.iocp != NULL && GetHandleInformation(probe.iocp, &kind)
                && uv_async_send(&async) == 0) {
            GetQueuedCompletionStatus(probe.iocp, &bytes, &key, &request, 100);
            is_found = request != NULL;
            if (is_found)
                PostQueuedCompletionStatus(probe.iocp, bytes, key, request);
        }
        uv_close((uv_handle_t *)&async, NULL);
    }
    uv_run(&probe, UV_RUN_DEFAULT);
    uv_loop_close(&probe);
    return is_found;
#else
    return uv_backend_fd(loop) >= 0;
#endif
}

static void free_driver(driver *all)
{
#ifndef _WIN32
    close(all->poke[0]);
    close(all->poke[1]);
#endif
#ifdef __APPLE__
    close(all->queue);
#endif
    uv_cond_destroy(&all->changed);
    uv_mutex_destroy(&all->mutex);
    free(all);
}

static void on_closed(uv_handle_t *handle)
{
    driver *all = handle->data;
    if (--all->open_handles > 0)
        return;
    napi_async_cleanup_hook_handle cleanup = all->cleanup;
    free_driver(all);
    napi_remove_async_cleanup_hook(cleanup);
}

/* Node takes its environment down, at the end of a worker for example, and waits until the
   handles are closed. No step is under way, and no JavaScript runs any more. */
static void on_cleanup(napi_async_cleanup_hook_handle cleanup, void *argument)
{
    driver *all = argument;
    all->cleanup = cleanup;
    here = NULL;
    end_watcher(all);
    while (all->applications != NULL) {
        application *one = all->applications;
        all->applications = one->next;
        if (!one->is_over)
            nva_app_destroy(one->handle);
        free(one);
    }
    uv_close((uv_handle_t *)&all->prepare, on_closed);
    uv_close((uv_handle_t *)&all->idle, on_closed);
}

/* The driver of this thread. NULL if it has thrown. */
static driver *driver_of(napi_env env)
{
    if (here != NULL)
        return here;
    uv_loop_t *loop = NULL;
    driver *all = calloc(1, sizeof *all);
    if (all == NULL || napi_get_uv_event_loop(env, &loop) != napi_ok) {
        free(all);
        napi_throw_error(env, NULL, "the loop of Node cannot be reached");
        return NULL;
    }
    all->env = env;
    all->loop = loop;
    bool is_good = uv_mutex_init(&all->mutex) == 0;
    bool has_condition = is_good && uv_cond_init(&all->changed) == 0;
#ifndef _WIN32
    bool has_pipe = has_condition
            && uv_pipe(all->poke, UV_NONBLOCK_PIPE, UV_NONBLOCK_PIPE) == 0;
#else
    bool has_pipe = has_condition;
#endif
    if (!has_pipe) {
        if (has_condition)
            uv_cond_destroy(&all->changed);
        if (is_good)
            uv_mutex_destroy(&all->mutex);
        free(all);
        napi_throw_error(env, NULL, "the system has no more handles");
        return NULL;
    }
    all->is_blind = !can_watch(loop);
#ifdef __APPLE__
    all->queue = kqueue();
    if (all->queue < 0)
        all->is_blind = true;
#endif
#ifdef NATIVANE_TEST_SUPPORT
    all->is_blind = all->is_blind || is_to_be_blind;
#endif
    /* These two cannot fail. */
    uv_prepare_init(loop, &all->prepare);
    uv_idle_init(loop, &all->idle);
    all->prepare.data = all->idle.data = all;
    all->open_handles = 2;
    if (napi_add_async_cleanup_hook(env, on_cleanup, all, &all->cleanup) != napi_ok) {
        napi_throw_error(env, NULL, "the end of Node cannot be followed");
        /* It stays, as libuv has its handles, but nothing uses it. */
        return NULL;
    }
    here = all;
    return all;
}

/* loopRun(app, ended): runs the application from now on. `ended(status, message)` is called
   once, when it has ended: with 0, or with the status of its error. */
static napi_value loop_run(napi_env env, napi_callback_info info)
{
    size_t count = 2;
    napi_value arguments[2];
    napi_valuetype type = napi_undefined;
    uint64_t handle = 0;
    bool is_lossless = false;
    if (napi_get_cb_info(env, info, &count, arguments, NULL, NULL) != napi_ok || count != 2
            || napi_get_value_bigint_uint64(env, arguments[0], &handle, &is_lossless) != napi_ok
            || !is_lossless || napi_typeof(env, arguments[1], &type) != napi_ok
            || type != napi_function) {
        napi_throw_type_error(env, NULL, "loopRun takes an application and a function");
        return NULL;
    }
    driver *all = driver_of(env);
    if (all == NULL)
        return NULL;
    application *one = calloc(1, sizeof *one);
    if (one == NULL || napi_create_reference(env, arguments[1], 1, &one->ended) != napi_ok) {
        free(one);
        napi_throw_error(env, NULL, "out of memory");
        return NULL;
    }
    one->handle = handle;
    application **end = &all->applications;
    while (*end != NULL)
        end = &(*end)->next;
    bool is_first = all->applications == NULL;
    *end = one;
    if (is_first) {
        start_watcher(all);
        uv_prepare_start(&all->prepare, on_prepare);
    }
    return NULL;
}

#ifdef NATIVANE_TEST_SUPPORT
/* testLoop(): how many steps have run, how often libuv ran within one, whether the watcher can
   wait for libuv, and whether this is within a step. */
static napi_value test_loop(napi_env env, napi_callback_info info)
{
    (void)info;
    napi_value result, steps, within, watches, stepping;
    if (napi_create_object(env, &result) != napi_ok
            || napi_create_double(env, here != NULL ? here->steps : 0, &steps) != napi_ok
            || napi_create_double(env, here != NULL ? here->rounds_within : 0, &within) != napi_ok
            || napi_get_boolean(env, here != NULL && !here->is_blind, &watches) != napi_ok
            || napi_get_boolean(env, here != NULL && here->stepping != 0, &stepping) != napi_ok
            || napi_set_named_property(env, result, "steps", steps) != napi_ok
            || napi_set_named_property(env, result, "roundsWithin", within) != napi_ok
            || napi_set_named_property(env, result, "watches", watches) != napi_ok
            || napi_set_named_property(env, result, "isStepping", stepping) != napi_ok)
        return NULL;
    return result;
}

#ifdef _WIN32
/* testCtrlC(): presses it in the console of this process, for all that are in it. */
static napi_value test_ctrl_c(napi_env env, napi_callback_info info)
{
    (void)env;
    (void)info;
    /* A program that was started without Ctrl-C needs it back. */
    SetConsoleCtrlHandler(NULL, FALSE);
    GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0);
    return NULL;
}
#endif

/* testBlind(): has the loop of this thread do without the watcher of libuv, if no
   application has run on it yet. */
static napi_value test_blind(napi_env env, napi_callback_info info)
{
    (void)env;
    (void)info;
    is_to_be_blind = true;
    return NULL;
}
#endif

static bool add(napi_env env, napi_value exports, const char *name, napi_callback function)
{
    napi_value value;
    return napi_create_function(env, name, NAPI_AUTO_LENGTH, function, NULL, &value) == napi_ok
            && napi_set_named_property(env, exports, name, value) == napi_ok;
}

bool nativane_add_loop(napi_env env, napi_value exports)
{
    bool is_good = add(env, exports, "loopRun", loop_run);
#ifdef NATIVANE_TEST_SUPPORT
    is_good = is_good && add(env, exports, "testLoop", test_loop)
            && add(env, exports, "testBlind", test_blind)
            && add(env, exports, "testNested", nativane_test_nested)
            && add(env, exports, "testIsNested", nativane_test_is_nested)
            && add(env, exports, "testEndNested", nativane_test_end_nested);
#ifdef _WIN32
    is_good = is_good && add(env, exports, "testCtrlC", test_ctrl_c);
#endif
#endif
    return is_good;
}
