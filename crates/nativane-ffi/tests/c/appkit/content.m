/* Views of the program in a NativeHost: who owns them when, what is refused, and what
   the action of such a view may call. The program is built with ARC. */

#import <AppKit/AppKit.h>
#include <pthread.h>

#include "nativane_appkit.h"

#include "../every.h"
#include "../support.h"

static struct {
    nva_app app;
    nva_node window, column, host, other, label;
    nva_signal source;
    int number, refused, clicks;
} at;

static void start(void)
{
    memset(&at, 0, sizeof at);
    at.app = test_app();
    at.window = nva_window_new(at.app);
    at.column = nva_column_new(at.app);
    at.host = nva_native_host_new(at.app);
    at.other = nva_native_host_new(at.app);
    at.label = nva_label_new(at.app);
    CHECK(nva_node_append(at.window, at.column) == NVA_OK);
    CHECK(nva_node_append(at.column, at.host) == NVA_OK);
    CHECK(nva_node_append(at.column, at.other) == NVA_OK);
    CHECK(nva_node_append(at.column, at.label) == NVA_OK);
}

static nva_status put(nva_node host, NSView *view)
{
    return nva_appkit_native_host_set_content(host, view);
}

/* ---- Ownership ---- */

/* The views that are still there, one bit each. */
static unsigned alive;

@interface Mine : NSView
@property unsigned bit;
- (instancetype)initWithBit:(unsigned)bit;
@end

@implementation Mine
- (instancetype)initWithBit:(unsigned)bit
{
    if ((self = [super initWithFrame:NSMakeRect(0, 0, 120, 40)]) != nil) {
        _bit = bit;
        alive |= bit;
    }
    return self;
}
- (void)dealloc
{
    alive &= ~_bit;
}
@end

enum { FIRST = 1, REPLACED = 2, REMOVED = 4, KEPT = 8, LAST = 16 };

static Mine *kept;

/* The first step runs in the turn that shows the window. */
static void nothing(void)
{
}

/* The last reference of a view goes once AppKit is done with it. */
static void wait_until_gone(unsigned bits, void (*next)(void *))
{
    static int tries;
    tries = alive & bits ? tries + 1 : 0;
    CHECK(tries < 1000);
    CHECK(nva_app_post(at.app, next, NULL, NULL) == NVA_OK);
}

static void the_node_is_gone(void *user_data)
{
    (void)user_data;
    CHECK(alive == (KEPT | LAST));
    CHECK(kept.superview == nil);
    CHECK(put(at.other, kept) == NVA_OK && kept.window != nil);
    CHECK(nva_app_quit(at.app) == NVA_OK);
}

static void it_was_removed(void *user_data)
{
    (void)user_data;
    if (alive & (REPLACED | REMOVED)) {
        wait_until_gone(REPLACED | REMOVED, it_was_removed);
        return;
    }
    CHECK(alive == KEPT);
    /* It goes out of the node, not with it. */
    CHECK(nva_node_destroy(at.other) == NVA_OK);
    at.other = nva_native_host_new(at.app);
    CHECK(nva_node_append(at.column, at.other) == NVA_OK);
    @autoreleasepool {
        CHECK(put(at.host, [[Mine alloc] initWithBit:LAST]) == NVA_OK);
    }
    CHECK(nva_app_post(at.app, the_node_is_gone, NULL, NULL) == NVA_OK);
}

static void they_are_in(void)
{
    CHECK(alive == (REPLACED | KEPT));
    CHECK(kept.window != nil && NSWidth(kept.frame) == 120 && NSHeight(kept.frame) == 40);
    /* The one that is there may be given again. */
    CHECK(put(at.other, kept) == NVA_OK && kept.window != nil);
    @autoreleasepool {
        Mine *removed = [[Mine alloc] initWithBit:REMOVED];
        CHECK(put(at.host, removed) == NVA_OK && removed.window != nil);
        CHECK(nva_appkit_native_host_remove_content(at.host) == NVA_OK);
        CHECK(removed.superview == nil);
        /* Without one there is nothing to do. */
        CHECK(nva_appkit_native_host_remove_content(at.host) == NVA_OK);
    }
    CHECK(nva_app_post(at.app, it_was_removed, NULL, NULL) == NVA_OK);
}

static void a_host_owns_its_view_and_no_longer(void)
{
    start();
    @autoreleasepool {
        /* Nobody but the host owns this one. */
        CHECK(put(at.host, [[Mine alloc] initWithBit:FIRST]) == NVA_OK);
    }
    CHECK(alive == FIRST);
    @autoreleasepool {
        CHECK(put(at.host, [[Mine alloc] initWithBit:REPLACED]) == NVA_OK);
        kept = [[Mine alloc] initWithBit:KEPT];
        CHECK(put(at.other, kept) == NVA_OK);
        RUN_STEPS(at.app, nothing, they_are_in);
    }
    CHECK(alive == KEPT && kept.superview == nil);
    kept = nil;
    CHECK(alive == 0);

    /* An application that never ran. It is released without a pool around it. */
    start();
    @autoreleasepool {
        CHECK(put(at.host, [[Mine alloc] initWithBit:LAST]) == NVA_OK);
    }
    CHECK(alive == LAST);
    CHECK(nva_app_destroy(at.app) == NVA_OK && alive == 0);
}

/* ---- What is refused ---- */

static void count_error(void *user_data, nva_status status, nva_bool is_returned)
{
    (void)user_data;
    CHECK(status != NVA_OK && is_returned);
    at.refused++;
}

static void what_cannot_be_hosted_is_refused(void)
{
    start();
    CHECK(nva_app_on_error(at.app, count_error, NULL, NULL) == NVA_OK);
    @autoreleasepool {
        Mine *view = [[Mine alloc] initWithBit:FIRST];
        nva_node stale = nva_native_host_new(at.app);
        CHECK(nva_node_destroy(stale) == NVA_OK);
        CHECK_REFUSED(put(at.label, view), NVA_ERROR_KIND);
        CHECK_REFUSED(put(stale, view), NVA_ERROR_HANDLE);
        CHECK_REFUSED(put(at.app, view), NVA_ERROR_HANDLE);
        CHECK_REFUSED(put(at.host, nil), NVA_ERROR_VALUE);
        CHECK_TEXT(nva_last_error_message(), "the view is NULL");
        CHECK_REFUSED(nva_appkit_native_host_remove_content(at.label), NVA_ERROR_KIND);
        CHECK_REFUSED(nva_appkit_native_host_remove_content(stale), NVA_ERROR_HANDLE);

        /* It is in another view, is that of a window, or in another host. */
        NSView *around = [[NSView alloc] init];
        [around addSubview:view];
        CHECK_REFUSED(put(at.host, view), NVA_ERROR_VALUE);
        CHECK(view.superview == around);
        [view removeFromSuperview];
        NSWindow *window = [[NSWindow alloc] init];
        CHECK_REFUSED(put(at.host, window.contentView), NVA_ERROR_VALUE);
        CHECK(put(at.other, view) == NVA_OK);
        CHECK_REFUSED(put(at.host, view), NVA_ERROR_VALUE);

        /* An object, but no view. */
        id object = window;
        CHECK_REFUSED(put(at.host, object), NVA_ERROR_VALUE);
        CHECK_TEXT(nva_last_error_message(), "the object is not an NSView");
        CHECK(at.refused == 10);
    }
    CHECK(alive == FIRST);
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_INTERFACE);
    /* Nothing that was refused has kept it. */
    CHECK(alive == 0);
    @autoreleasepool {
        CHECK(put(at.host, [[Mine alloc] initWithBit:FIRST]) == NVA_ERROR_ENDED);
    }
    CHECK(alive == 0);
}

/* ---- Another thread ---- */

static void *call_every_function(void *view)
{
    CHECK_REFUSED(put(at.host, (__bridge NSView *)view), NVA_ERROR_THREAD);
    CHECK_REFUSED(nva_appkit_native_host_remove_content(at.host), NVA_ERROR_THREAD);
    /* AppKit wants the first thread of the process, so there is no application here. */
    CHECK(nva_app_new(NVA_ABI_VERSION, "org.example.Test", NVA_STRLEN) == 0);
    CHECK(nva_last_error() == NVA_ERROR_PLATFORM);
    CHECK(strstr(nva_last_error_message(), "main thread") != NULL);
    return NULL;
}

static void another_thread_calls(void)
{
    pthread_t thread;
    CHECK(pthread_create(&thread, NULL, call_every_function, (__bridge void *)kept) == 0);
    CHECK(pthread_join(thread, NULL) == 0);
    /* Nobody is told, and the host keeps its view. */
    CHECK(at.refused == 0 && kept.window != nil);
    CHECK(nva_app_quit(at.app) == NVA_OK);
}

static void calls_from_another_thread_are_refused(void)
{
    start();
    CHECK(nva_app_on_error(at.app, count_error, NULL, NULL) == NVA_OK);
    kept = [[Mine alloc] initWithBit:KEPT];
    CHECK(put(at.host, kept) == NVA_OK);
    RUN_STEPS(at.app, nothing, another_thread_calls);
    kept = nil;
}

/* ---- What an action of a view may call ---- */

static void pass_number(void *user_data, nva_value out)
{
    char text[16];
    (void)user_data;
    snprintf(text, sizeof text, "%d", at.number);
    CHECK(nva_value_set_string(out, text, NVA_STRLEN) == NVA_OK);
}

static NSButton *button;

@interface Target : NSObject
- (void)press:(id)sender;
@end

@implementation Target
- (void)press:(id)sender
{
    CHECK(sender == button);
    at.clicks++;
    CHECK(nva_source_changed(at.source) == NVA_OK);
    at.number++;
    CHECK_REFUSED(nva_app_destroy(at.app), NVA_ERROR_STATE);
    CHECK_REFUSED(nva_app_run(at.app), NVA_ERROR_STATE);
    /* There is no callback that this could be about. */
    CHECK_REFUSED(nva_callback_fail("", 0), NVA_ERROR_STATE);
    /* The view is in its own action. */
    CHECK(nva_appkit_native_host_remove_content(at.host) == NVA_OK);
    CHECK(put(at.other, sender) == NVA_OK);
}
@end

static void the_label_follows(void *user_data)
{
    (void)user_data;
    CHECK(at.clicks == 1 && button.window != nil);
    CHECK_TEXT(nva_test_property(at.label, "text"), "String(\"1\")");
    CHECK(nva_app_quit(at.app) == NVA_OK);
}

static void wait_for_the_click(void *user_data)
{
    /* The label has the number after the turn that sees the click. */
    void (*next)(void *) = at.clicks > 0 ? the_label_follows : wait_for_the_click;
    CHECK(nva_app_post(at.app, next, user_data, NULL) == NVA_OK);
}

static void click_the_button(void)
{
    /* When this callback has returned, so that the click comes from the loop. */
    dispatch_async(dispatch_get_main_queue(), ^{
        [button sendAction:button.action to:button.target];
    });
    wait_for_the_click(NULL);
}

static void an_action_changes_the_interface(void)
{
    start();
    /* For the calls that are refused. */
    CHECK(nva_app_on_error(at.app, count_error, NULL, NULL) == NVA_OK);
    at.source = nva_source_new(at.app);
    CHECK(nva_label_bind_text(at.label, &at.source, 1, pass_number, NULL, NULL) == NVA_OK);
    @autoreleasepool {
        Target *target = [[Target alloc] init];
        button = [NSButton buttonWithTitle:@"Mine" target:target action:@selector(press:)];
        CHECK(put(at.host, button) == NVA_OK);
        RUN_STEPS(at.app, nothing, click_the_button);
        button = nil;
    }
}

static void no_function_is_left_out(void)
{
    static const char *const tested[] = {
        "nva_appkit_native_host_set_content",
        "nva_appkit_native_host_remove_content",
        /* In embedded.m. */
        "nva_appkit_window_widget",
    };
#define APPKIT_FUNCTION(name)                                          \
    do {                                                               \
        int found = 0;                                                 \
        for (size_t i = 0; i < sizeof tested / sizeof *tested; i++)    \
            found |= strcmp(tested[i], #name) == 0;                    \
        CHECK(found && "a test for " #name);                           \
    } while (0);
    EVERY_APPKIT_FUNCTION(APPKIT_FUNCTION)
#undef APPKIT_FUNCTION
}

int main(void)
{
    no_function_is_left_out();
    a_host_owns_its_view_and_no_longer();
    what_cannot_be_hosted_is_refused();
    calls_from_another_thread_are_refused();
    an_action_changes_the_interface();
    return 0;
}
