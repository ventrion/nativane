// The crystal for C++, Go, Python and TypeScript. It is in a file for each platform:
// solid_gtk.c, solid_win32.c and solid_appkit.m.
#ifndef SOLID_H
#define SOLID_H

#ifdef __cplusplus
extern "C" {
#endif

// The content of a NativeHost: a GtkWidget *, an HWND or an NSView *. `on_turn` is called
// with `data` and an angle in degrees when the crystal has been turned, by the user or by
// itself, and `free_data` once it is gone. Until the host has it, nobody owns it.
void *solid_new(const char *name, void (*on_turn)(void *data, double angle), void *data,
    void (*free_data)(void *data));

// Shows an angle, without a call of `on_turn`.
void solid_show(void *solid, double angle);

// Each part of the color is between 0 and 1.
void solid_paint(void *solid, float red, float green, float blue);

// Whether it turns by itself.
void solid_turn(void *solid, int is_on);

#ifdef __cplusplus
}
#endif

#endif
