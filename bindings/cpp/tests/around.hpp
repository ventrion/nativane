// A window of the program itself for the tests, on each platform: `begin` before the first
// one, `around::put` for a widget in it, and `pass` for one round of the loop.
#pragma once

#ifdef GTK

inline void begin()
{
    gtk_init();
    // So that no round waits for long.
    g_timeout_add(10, [](gpointer) -> gboolean { return G_SOURCE_CONTINUE; }, nullptr);
}

inline void pass() { g_main_context_iteration(nullptr, true); }

class around {
public:
    around()
    {
        gtk_window_set_child(GTK_WINDOW(window_), box_);
        gtk_window_present(GTK_WINDOW(window_));
    }
    around(const around&) = delete;
    around& operator=(const around&) = delete;
    ~around() { gtk_window_destroy(GTK_WINDOW(window_)); }

    void put(GtkWidget* widget) { gtk_box_append(GTK_BOX(box_), widget); }

private:
    GtkWidget* const window_ = gtk_window_new();
    GtkWidget* const box_ = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
};

#elif defined(WIN32_BACKEND)

inline void begin()
{
    WNDCLASSW kind{};
    kind.lpfnWndProc = DefWindowProcW;
    kind.lpszClassName = L"Around";
    RegisterClassW(&kind);
}

inline void pass()
{
    MSG message;
    MsgWaitForMultipleObjects(0, nullptr, FALSE, 10, QS_ALLINPUT);
    while (PeekMessageW(&message, nullptr, 0, 0, PM_REMOVE)) {
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}

class around {
public:
    around() { ShowWindow(window_, SW_SHOWNOACTIVATE); }
    around(const around&) = delete;
    around& operator=(const around&) = delete;
    ~around() { DestroyWindow(window_); }

    void put(HWND widget)
    {
        SetParent(widget, window_);
        MoveWindow(widget, 0, 0, 300, 200, TRUE);
        ShowWindow(widget, SW_SHOW);
    }

private:
    const HWND window_ = CreateWindowExW(0, L"Around", L"Around",
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, 20, 20, 400, 300, nullptr, nullptr, nullptr,
        nullptr);
};

#else

// In Objective-C++, with ARC.
inline void begin()
{
    @autoreleasepool {
        NSApplication.sharedApplication.activationPolicy = NSApplicationActivationPolicyAccessory;
        [NSApp finishLaunching];
    }
}

inline void pass()
{
    @autoreleasepool {
        NSEvent* const event =
            [NSApp nextEventMatchingMask:NSEventMaskAny
                               untilDate:[NSDate dateWithTimeIntervalSinceNow:0.01]
                                  inMode:NSDefaultRunLoopMode
                                 dequeue:YES];
        if (event != nil)
            [NSApp sendEvent:event];
    }
}

class around {
public:
    around()
    {
        @autoreleasepool {
            window_ = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 300, 200)
                                                  styleMask:NSWindowStyleMaskTitled
                                                    backing:NSBackingStoreBuffered
                                                      defer:NO];
            window_.releasedWhenClosed = NO;
            [window_ orderBack:nil];
        }
    }
    around(const around&) = delete;
    around& operator=(const around&) = delete;
    ~around()
    {
        @autoreleasepool {
            [window_ close];
            window_ = nil;
        }
    }

    void put(NSView* view)
    {
        @autoreleasepool {
            view.frame = window_.contentView.bounds;
            [window_.contentView addSubview:view];
        }
    }

private:
    NSWindow* window_ = nil;
};

#endif
