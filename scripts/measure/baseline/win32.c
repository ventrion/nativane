/* The baseline of scripts/measure/native.py on Windows: an empty window of Win32. It prints a line
 * once it is painted, and stays until it is ended. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <stdio.h>

static LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM word, LPARAM data) {
    static int is_painted;
    switch (message) {
    case WM_PAINT: {
        PAINTSTRUCT paint;
        HDC context = BeginPaint(window, &paint);
        FillRect(context, &paint.rcPaint, (HBRUSH)(COLOR_WINDOW + 1));
        EndPaint(window, &paint);
        if (!is_painted) {
            is_painted = 1;
            puts("painted");
            fflush(stdout);
        }
        return 0;
    }
    case WM_DESTROY:
        PostQuitMessage(0);
        return 0;
    default:
        return DefWindowProcW(window, message, word, data);
    }
}

int main(void) {
    WNDCLASSW class = {0};
    HWND window;
    MSG message;

    /* As a Nativane application does: Windows then does not scale the window. */
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    class.lpfnWndProc = procedure;
    class.hInstance = GetModuleHandleW(NULL);
    class.hCursor = LoadCursorW(NULL, (LPCWSTR)IDC_ARROW);
    class.lpszClassName = L"baseline";
    RegisterClassW(&class);
    window = CreateWindowExW(0, class.lpszClassName, L"Baseline", WS_OVERLAPPEDWINDOW,
                             CW_USEDEFAULT, CW_USEDEFAULT, 296, 160, NULL, NULL, class.hInstance,
                             NULL);
    if (window == NULL) {
        return 1;
    }
    ShowWindow(window, SW_SHOWDEFAULT);
    UpdateWindow(window);
    while (GetMessageW(&message, NULL, 0, 0) > 0) {
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
    return 0;
}
