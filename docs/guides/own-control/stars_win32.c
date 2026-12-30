//go:build windows

// The rating on Windows: a trackbar that is drawn in another way. So it has the keys, and
// screen readers know what it is and can set it.

#ifndef UNICODE
#define UNICODE
#endif
#define COBJMACROS
#include <windows.h>

#include <commctrl.h>
#include <initguid.h>
#include <math.h>
#include <oleacc.h>
#include <stdlib.h>
#include <uxtheme.h>

#include "stars.h"

// snippet: widget
// What belongs to the window, and goes with it.
struct own {
    int value;
    // How many stars are filled just now, while that changes.
    double filled;
    BOOL is_filling;
    ULONGLONG last_picture;
    void (*on_change)(void *data, int value);
    void *data;
    void (*free_data)(void *data);
};

// Messages of our own, beyond those of a trackbar.
enum { SHOW = WM_USER + 0x200, FILLING = 0x51 };

static void draw(HWND window, HDC context, double filled);
static BOOL take_input(HWND window, struct own *own, UINT message, WPARAM wparam, LPARAM lparam);
static void set_name(HWND window, const char *name);
static void show(HWND window, struct own *own, int value);
static void choose(HWND window, struct own *own, int wanted);
static void fill_more(HWND window, struct own *own);

static LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM wparam, LPARAM lparam,
    UINT_PTR id, DWORD_PTR data)
{
    struct own *own = (struct own *)data;
    PAINTSTRUCT paint;
    LRESULT result;
    (void)id;
    if (take_input(window, own, message, wparam, lparam))
        return 0;
    switch (message) {
    case SHOW:
        show(window, own, (int)wparam);
        return 0;
    case WM_PAINT:
        draw(window, BeginPaint(window, &paint), own->filled);
        EndPaint(window, &paint);
        return 0;
    case WM_PRINTCLIENT: // For a picture of the window.
        draw(window, (HDC)wparam, own->filled);
        return 0;
    case WM_ERASEBKGND:
        return 1;
    case WM_TIMER:
        if (wparam == FILLING) {
            fill_more(window, own);
            return 0;
        }
        break;
    case WM_NCDESTROY:
        own->free_data(own->data);
        free(own);
        return DefSubclassProc(window, message, wparam, lparam);
    }
    result = DefSubclassProc(window, message, wparam, lparam);
    // The line around it comes or goes.
    if (message == WM_SETFOCUS || message == WM_KILLFOCUS || message == WM_UPDATEUISTATE)
        InvalidateRect(window, NULL, FALSE);
    // The trackbar may have moved, by a key or a screen reader.
    choose(window, own, (int)DefSubclassProc(window, TBM_GETPOS, 0, 0));
    return result;
}

void *stars_new(const char *name, void (*on_change)(void *data, int value), void *data,
    void (*free_data)(void *data))
{
    INITCOMMONCONTROLSEX classes = {sizeof classes, ICC_BAR_CLASSES};
    DWORD style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | TBS_NOTICKS | TBS_DOWNISLEFT;
    struct own *own = calloc(1, sizeof *own);
    HWND window;
    UINT dpi;
    InitCommonControlsEx(&classes);
    window = CreateWindowExW(0, TRACKBAR_CLASSW, L"", style, 0, 0, 0, 0, HWND_MESSAGE, NULL,
        GetModuleHandleW(NULL), NULL);
    if (window == NULL || own == NULL)
        abort();
    // A window is measured in pixels of the screen. The host takes its size as it is now.
    dpi = GetDpiForWindow(window);
    SetWindowPos(window, NULL, 0, 0, MulDiv(5 * 28 - 4, (int)dpi, 96), MulDiv(24, (int)dpi, 96),
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    SendMessageW(window, TBM_SETRANGE, FALSE, MAKELPARAM(0, 5));
    SendMessageW(window, TBM_SETPAGESIZE, 0, 1);
    own->on_change = on_change;
    own->data = data;
    own->free_data = free_data;
    SetWindowSubclass(window, procedure, 1, (DWORD_PTR)own);
    set_name(window, name);
    return window;
}
// end: widget

// snippet: animation
// Fills the stars one after the other, each in 40 ms. The timer ends once `value` is reached.
static void fill_more(HWND window, struct own *own)
{
    ULONGLONG now = GetTickCount64();
    double step = (double)(now - own->last_picture) / 40, rest = own->value - own->filled;
    own->last_picture = now;
    // Exactly the value at the end, which a sum would miss by a hair.
    own->filled = own->value - (rest - max(-step, min(rest, step)));
    own->is_filling = fabs(rest) > step;
    if (!own->is_filling)
        KillTimer(window, FILLING);
    InvalidateRect(window, NULL, FALSE);
}

static void fill(HWND window, struct own *own)
{
    BOOL is_animated = FALSE;
    SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &is_animated, 0);
    // Not before it is seen, and not if the user has switched animations off.
    if (!is_animated || !IsWindowVisible(window)) {
        own->filled = own->value;
        InvalidateRect(window, NULL, FALSE);
    } else if (!own->is_filling) {
        own->is_filling = TRUE;
        own->last_picture = GetTickCount64();
        SetTimer(window, FILLING, 15, NULL);
    }
}
// end: animation

// snippet: value
void stars_show(void *stars, int value)
{
    SendMessageW(stars, SHOW, (WPARAM)value, 0);
}

static void show(HWND window, struct own *own, int value)
{
    own->value = value;
    DefSubclassProc(window, TBM_SETPOS, TRUE, value);
    fill(window, own);
}

// The user wants this value.
static void choose(HWND window, struct own *own, int wanted)
{
    wanted = max(0, min(wanted, 5));
    if (wanted == own->value)
        return;
    show(window, own, wanted);
    // The last thing here, as it may destroy the window.
    own->on_change(own->data, wanted);
}

// Windows disables only the host around it, and draws nothing again.
void stars_enable(void *stars, int is_enabled)
{
    EnableWindow(stars, is_enabled);
    InvalidateRect(stars, NULL, FALSE);
}
// end: value

// snippet: input
// Whether the message was for the control and not for the trackbar.
static BOOL take_input(HWND window, struct own *own, UINT message, WPARAM wparam, LPARAM lparam)
{
    switch (message) {
    case WM_LBUTTONDOWN:
    case WM_LBUTTONDBLCLK:
        SetFocus(window);
        choose(window, own, MulDiv((short)LOWORD(lparam), 96, (int)GetDpiForWindow(window)) / 28 + 1);
        return TRUE;
    case WM_KEYDOWN:
        // The trackbar has the arrows, and Home and End.
        if (wparam < '0' || wparam > '5' || GetKeyState(VK_CONTROL) < 0)
            return FALSE;
        choose(window, own, (int)wparam - '0');
        return TRUE;
    case WM_MOUSEWHEEL:
        // The wheel scrolls what is around the control and does not change it.
        DefWindowProcW(window, message, wparam, lparam);
        return TRUE;
    }
    return FALSE;
}
// end: input

// snippet: names
// That it is a slider, and its value, a screen reader gets from the trackbar.
static void set_name(HWND window, const char *name)
{
    IAccPropServices *names;
    WCHAR text[128];
    MultiByteToWideChar(CP_UTF8, 0, name, -1, text, 128);
    if (SUCCEEDED(CoCreateInstance(&CLSID_AccPropServices, NULL, CLSCTX_INPROC_SERVER,
            &IID_IAccPropServices, (void **)&names))) {
        IAccPropServices_SetHwndPropStr(names, window, (DWORD)OBJID_CLIENT, CHILDID_SELF,
            PROPID_ACC_NAME, text);
        IAccPropServices_Release(names);
    }
}
// end: names

// snippet: colors
// The colour for the stars, once the window has set those of `context`.
static DWORD color_of(HWND window, HDC context)
{
    // Two that are right with a contrast theme as well.
    COLORREF color = GetSysColor(IsWindowEnabled(window) ? COLOR_HOTLIGHT : COLOR_GRAYTEXT);
    int red = GetRValue(color), green = GetGValue(color), blue = GetBValue(color);
    // Windows has no colours for a dark application: there the text has another one than
    // elsewhere, and the stars are half as far from white.
    if (IsWindowEnabled(window) && GetTextColor(context) != GetSysColor(COLOR_WINDOWTEXT)) {
        red = red / 2 + 128;
        green = green / 2 + 128;
        blue = blue / 2 + 128;
    }
    return (DWORD)(red << 16 | green << 8 | blue);
}
// end: colors

// snippet: drawing
// From GDI+, whose header is for C++ alone. GDI itself has no smooth edges.
typedef struct { float x, y; } point;
int WINAPI GdiplusStartup(ULONG_PTR *token, const void *input, void *output);
int WINAPI GdipCreateFromHDC(HDC context, void **graphics);
int WINAPI GdipSetSmoothingMode(void *graphics, int mode);
int WINAPI GdipCreatePen1(DWORD color, float width, int unit, void **pen);
int WINAPI GdipSetPenLineJoin(void *pen, int join);
int WINAPI GdipCreateSolidFill(DWORD color, void **brush);
int WINAPI GdipFillPolygon(void *graphics, void *brush, const point *points, int count, int mode);
int WINAPI GdipDrawPolygon(void *graphics, void *pen, const point *points, int count);
int WINAPI GdipDeleteBrush(void *brush);
int WINAPI GdipDeletePen(void *pen);
int WINAPI GdipDeleteGraphics(void *graphics);
enum { ANTI_ALIAS = 4, UNIT_PIXEL = 2, JOIN_ROUND = 2, FILL_WINDING = 1 };

// Draws five stars of 24 by 24, 28 from one to the next, in logical pixels.
static void draw_stars(HWND window, HDC context, double filled)
{
    static ULONG_PTR token;
    const struct { UINT32 version; void *callback; BOOL no_thread, no_codecs; } input = {1, NULL, FALSE, FALSE};
    float scale = (float)GetDpiForWindow(window) / 96;
    DWORD color = color_of(window, context);
    void *graphics = NULL, *pen = NULL;
    int star, corner;
    // It stays started until the program ends.
    if (token == 0)
        GdiplusStartup(&token, &input, NULL);
    GdipCreateFromHDC(context, &graphics);
    GdipSetSmoothingMode(graphics, ANTI_ALIAS);
    GdipCreatePen1(0xFF000000 | color, 1.5f * scale, UNIT_PIXEL, &pen);
    GdipSetPenLineJoin(pen, JOIN_ROUND);
    for (star = 0; star < 5; star++) {
        // One that is just being filled is seen through.
        DWORD part = (DWORD)(255 * max(0, min(filled - star, 1)));
        void *brush = NULL;
        point corners[10];
        for (corner = 0; corner < 10; corner++) {
            // The first one is at the top, and each second one further inside.
            double angle = (corner * 36 - 90) * 3.14159265 / 180, radius = corner % 2 ? 4.8 : 10.5;
            corners[corner].x = scale * (float)(28 * star + 12 + radius * cos(angle));
            corners[corner].y = scale * (float)(12.6 + radius * sin(angle));
        }
        GdipCreateSolidFill(part << 24 | color, &brush);
        GdipFillPolygon(graphics, brush, corners, 10, FILL_WINDING);
        GdipDrawPolygon(graphics, pen, corners, 10);
        GdipDeleteBrush(brush);
    }
    GdipDeletePen(pen);
    GdipDeleteGraphics(graphics);
}

static void draw(HWND window, HDC context, double filled)
{
    RECT area;
    HDC picture;
    HPAINTBUFFER buffer;
    HBRUSH background;
    GetClientRect(window, &area);
    // First beside the screen, or it would flicker.
    buffer = BeginBufferedPaint(context, &area, BPBF_COMPATIBLEBITMAP, NULL, &picture);
    if (buffer == NULL)
        return;
    // The background of the window around it, also if that is dark.
    background = (HBRUSH)SendMessageW(
        GetParent(window), WM_CTLCOLORSTATIC, (WPARAM)picture, (LPARAM)window);
    FillRect(picture, &area, background);
    draw_stars(window, picture, filled);
    // Windows hides it until the user takes the keyboard.
    if (GetFocus() == window && !(SendMessageW(window, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS))
        DrawFocusRect(picture, &area);
    EndBufferedPaint(buffer, TRUE);
}
// end: drawing
