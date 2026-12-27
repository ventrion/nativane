/* The threads of POSIX as far as the tests use them, for a compiler that has none:
   MSVC. */
#ifndef NATIVANE_TEST_PTHREAD_H
#define NATIVANE_TEST_PTHREAD_H

#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <stdlib.h>

struct pthread_work {
    void *(*run)(void *);
    void *argument, *result;
};

typedef struct {
    DWORD id;
    HANDLE handle;
    struct pthread_work *work;
} pthread_t;

static inline DWORD WINAPI pthread_run(void *of)
{
    struct pthread_work *work = of;
    work->result = work->run(work->argument);
    return 0;
}

/* The second parameter is for attributes, of which there are none. */
static inline int pthread_create(pthread_t *thread, const void *attributes, void *(*run)(void *),
                                 void *argument)
{
    (void)attributes;
    thread->work = malloc(sizeof *thread->work);
    if (thread->work == NULL)
        return 1;
    *thread->work = (struct pthread_work){run, argument, NULL};
    thread->handle = CreateThread(NULL, 0, pthread_run, thread->work, 0, &thread->id);
    return thread->handle == NULL;
}

static inline int pthread_join(pthread_t thread, void **result)
{
    if (WaitForSingleObject(thread.handle, INFINITE) != WAIT_OBJECT_0)
        return 1;
    if (result != NULL)
        *result = thread.work->result;
    CloseHandle(thread.handle);
    free(thread.work);
    return 0;
}

static inline pthread_t pthread_self(void)
{
    return (pthread_t){GetCurrentThreadId(), NULL, NULL};
}

static inline int pthread_equal(pthread_t one, pthread_t other)
{
    return one.id == other.id;
}

#endif
