// The baseline of scripts/measure/native.py on macOS: an empty window of AppKit. It prints a line
// once it is painted, and stays until it is ended.
#import <AppKit/AppKit.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

@interface Content : NSView
@end

@implementation Content {
    BOOL _isPainted;
}

- (void)drawRect:(NSRect)area {
    [NSColor.windowBackgroundColor setFill];
    NSRectFill(area);
    if (!_isPainted) {
        _isPainted = YES;
        // Once what has been drawn is handed over.
        dispatch_async(dispatch_get_main_queue(), ^{
            puts("painted");
            fflush(stdout);
        });
    }
}
@end

int main(void) {
    @autoreleasepool {
        // As a Nativane application does: with NATIVANE_BACKGROUND=1 it has no place in the Dock
        // and its window stays behind those of others.
        const char *variable = getenv("NATIVANE_BACKGROUND");
        BOOL isInBackground = variable != NULL && strcmp(variable, "1") == 0;
        NSApplication *app = NSApplication.sharedApplication;
        [app setActivationPolicy:isInBackground ? NSApplicationActivationPolicyAccessory
                                                : NSApplicationActivationPolicyRegular];
        NSWindow *window = [[NSWindow alloc]
            initWithContentRect:NSMakeRect(200, 200, 280, 120)
                      styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                                NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
                        backing:NSBackingStoreBuffered
                          defer:NO];
        window.title = @"Baseline";
        window.contentView = [[Content alloc] init];
        if (isInBackground) {
            [window orderBack:nil];
        } else {
            [window makeKeyAndOrderFront:nil];
            [app activateIgnoringOtherApps:YES];
        }
        [app run];
    }
    return 0;
}
