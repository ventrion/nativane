// The dialogs of macOS on a Mac that somebody works on, where `screen.swift` may
// not be used: it changes settings and needs permissions. This is loaded into
// `nativane-gallery` while it shows one scene; scripts/site-dialogs-macos.sh
// builds and runs it.
//
//   OWN_WINDOWS_DARK  the dark look, of this process only; without it the light one
//   OWN_WINDOWS_TO    saves the windows of the process, which needs no permission,
//                     as layer-<n>.png there with their places, and ends it
//
// Without a directory the scene stays until its dialog is answered, for a person
// who takes the picture: what is in a dialog for files is drawn by another process,
// and macOS gives nobody a picture of it without a permission.
#import <AppKit/AppKit.h>
#import <dlfcn.h>
#import <objc/runtime.h>

typedef CGImageRef (*CreateImage)(CGRect, uint32_t, uint32_t, uint32_t);

static BOOL yes(id self, SEL _cmd) { return YES; }

// The program stays in the background, but its windows look as if it did not.
static void look_active(void) {
    for (NSString *name in @[ @"hasKeyAppearance", @"hasMainAppearance", @"_hasActiveAppearance",
                              @"_hasActiveControls", @"_hasKeyAppearance", @"_hasMainAppearance" ]) {
        Method method = class_getInstanceMethod(NSWindow.class, NSSelectorFromString(name));
        if (method) method_setImplementation(method, (IMP)yes);
    }
}

static void save(void) {
    NSString *to = NSProcessInfo.processInfo.environment[@"OWN_WINDOWS_TO"];
    // As `composed` in nativane-appkit: only for windows of the process itself.
    CreateImage create = (CreateImage)dlsym(RTLD_DEFAULT, "CGWindowListCreateImage");
    NSMutableString *list = [NSMutableString string];
    int count = 0;
    // `orderedWindows` leaves out panels. A sheet comes after its window.
    NSArray *windows = [NSApp.windows sortedArrayUsingComparator:^(NSWindow *a, NSWindow *b) {
        return [@(a.sheetParent != nil) compare:@(b.sheetParent != nil)];
    }];
    for (NSWindow *window in windows) {
        if (!window.isVisible || window.frame.size.width < 2) continue;
        [window displayIfNeeded];
        CGImageRef image = create(CGRectNull, 8, (uint32_t)window.windowNumber, 1);
        if (!image) continue;
        NSBitmapImageRep *picture = [[NSBitmapImageRep alloc] initWithCGImage:image];
        NSData *png = [picture representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        NSString *name = [NSString stringWithFormat:@"layer-%d.png", count++];
        [png writeToFile:[to stringByAppendingPathComponent:name] atomically:YES];
        NSRect frame = window.frame;
        [list appendFormat:@"%@ %@ %.0f %.0f %.0f %.0f %ld\n", name, window.className, frame.origin.x,
                           frame.origin.y, frame.size.width, frame.size.height, (long)picture.pixelsWide];
    }
    [list writeToFile:[to stringByAppendingPathComponent:@"layers.txt"] atomically:YES
             encoding:NSUTF8StringEncoding error:nil];
    exit(0);
}

__attribute__((constructor)) static void start(void) {
    NSDictionary *given = NSProcessInfo.processInfo.environment;
    if (given[@"OWN_WINDOWS_TO"]) look_active();
    [NSNotificationCenter.defaultCenter
        addObserverForName:NSApplicationWillFinishLaunchingNotification
                    object:nil queue:nil
                usingBlock:^(NSNotification *note) {
                    // Always named, or a light picture would be dark on a Mac that is.
                    NSAppearanceName look = given[@"OWN_WINDOWS_DARK"] ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua;
                    NSApp.appearance = [NSAppearance appearanceNamed:look];
                }];
    // Two pixels for a point, if this Mac has such a screen.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        for (NSScreen *screen in NSScreen.screens) {
            if (screen.backingScaleFactor < 2) continue;
            for (NSWindow *window in NSApp.windows)
                if (window.isVisible && !window.sheetParent)
                    [window setFrameOrigin:NSMakePoint(NSMidX(screen.visibleFrame) - 200, NSMidY(screen.visibleFrame) - 100)];
            break;
        }
    });
    // Without a directory the dialog stays, for a person who takes the picture.
    // The program ends with it.
    if (!given[@"OWN_WINDOWS_TO"])
        [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidEndSheetNotification object:nil queue:nil
                                                    usingBlock:^(NSNotification *note) { exit(0); }];
    // After the movement of the sheet.
    if (given[@"OWN_WINDOWS_TO"])
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{ save(); });
}
