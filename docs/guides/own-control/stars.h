// The rating for C++, Go and TypeScript. It is in a file for each platform: stars_gtk.c,
// stars_win32.c and stars_appkit.m.
#ifndef STARS_H
#define STARS_H

#ifdef __cplusplus
extern "C" {
#endif

// The control for the content of a NativeHost: a GtkWidget *, an HWND or an NSView *.
// `on_change` is called with `data` when the user has changed the value, and `free_data`
// once the control is gone. Until the host has it, nobody owns it.
void *stars_new(const char *name, void (*on_change)(void *data, int value), void *data,
    void (*free_data)(void *data));

// Shows a value, without a call of `on_change`.
void stars_show(void *stars, int value);

void stars_enable(void *stars, int is_enabled);

#ifdef __cplusplus
}
#endif

#endif
