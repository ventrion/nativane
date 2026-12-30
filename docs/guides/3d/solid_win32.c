//go:build windows

// The crystal on Windows: Direct3D 11 in a window of its own.

#define COBJMACROS
#ifndef UNICODE
#define UNICODE
#endif
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0A00
#endif

#include <windows.h>
#include <windowsx.h>

#include <d3d11_1.h>
#include <d3dcompiler.h>
#include <dxgi1_3.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

#include "solid.h"

// The crystal has no file: the graphics card computes its 36 corners, three for each side.
static const char code[] =
    "cbuffer View { float4 color; float2 fit; float angle; };\n"
    "struct Corner {\n"
    "    float4 at : SV_Position;\n"
    "    nointerpolation float3 normal : NORMAL;\n"
    "    float3 place : PLACE;\n"
    "};\n"
    "float3 corner(int side) {\n"
    "    float at = radians(60.0 * side);\n"
    "    return float3(0.75 * cos(at), 0.0, 0.75 * sin(at));\n"
    "}\n"
    "float3 turned(float3 from) {\n"
    "    float2 a = float2(cos(angle), sin(angle));\n"
    "    from.xz = float2(a.x * from.x + a.y * from.z, a.x * from.z - a.y * from.x);\n"
    // It leans to us, so that one sees it from above.
    "    return float3(from.x, 0.94 * from.y - 0.34 * from.z, 0.34 * from.y + 0.94 * from.z);\n"
    "}\n"
    "Corner place_corner(uint id : SV_VertexID) {\n"
    "    int side = id / 3;\n"
    "    int upper = side < 6 ? 1 : 0;\n"
    // Against the clock, seen from outside.
    "    float3 points[3] = { float3(0.0, upper == 1 ? 1.1 : -1.1, 0.0), corner(side + upper),\n"
    "        corner(side + 1 - upper) };\n"
    "    Corner result;\n"
    "    result.normal = turned(normalize(cross(points[1] - points[0], points[2] - points[0])));\n"
    "    result.place = turned(points[id % 3]) - float3(0.0, 0.0, 4.0);\n"
    "    result.at = float4(fit * 3.0 * result.place.xy, -0.5 * result.place.z, -result.place.z);\n"
    "    return result;\n"
    "}\n"
    "float4 light(Corner corner) : SV_Target {\n"
    "    float3 light = normalize(float3(-0.5, 0.7, 0.8));\n"
    "    float shade = 0.4 + 0.6 * max(dot(corner.normal, light), 0.0);\n"
    "    float3 seen = normalize(-corner.place);\n"
    "    float shine = pow(max(dot(reflect(-light, corner.normal), seen), 0.0), 12.0);\n"
    "    return float4(min(color.rgb * shade + 0.35 * shine, 1.0), 1.0);\n"
    "}\n";

// What the graphics card gets with each picture, as `View` above.
typedef struct {
    float color[4];
    float fit[2];
    float angle;
    float unused;
} View;

// What there is on the graphics card.
typedef struct {
    ID3D11Device *device;
    ID3D11DeviceContext1 *context;
    IDXGISwapChain2 *chain;
    // Says when the chain can take another picture.
    HANDLE can_draw;
    ID3D11VertexShader *corners;
    ID3D11PixelShader *light;
    ID3D11Buffer *view;
    ID3D11RasterizerState *rasterizer;
    // The picture with four samples for each pixel, for smooth edges, and its size.
    ID3D11Texture2D *smooth;
    ID3D11RenderTargetView *target;
    LONG width, height;
} Gpu;

typedef struct {
    HWND window;
    Gpu gpu;
    BOOL is_drawing;
    // In degrees.
    double angle;
    float color[3];
    BOOL turns;
    ULONGLONG last_picture;
    // Waits in a thread of Windows until the screen can take another picture.
    PTP_WAIT wait;
    // Where the mouse has been, in pixels.
    int held_at;
    void (*on_turn)(void *data, double angle);
    void *data;
    void (*free_data)(void *data);
} Own;

// A message of our own: the screen can take another picture.
#define NEXT (WM_USER + 1)

static Own *own_of(HWND window) { return (Own *)GetWindowLongPtrW(window, GWLP_USERDATA); }

// Windows sends WM_PAINT once it has nothing else to do, and not while the window is hidden or
// minimized. So nothing runs then.
static void ask(const Own *own) { InvalidateRect(own->window, NULL, FALSE); }

// Shows it, and then tells the application, whose state follows.
static void turn_by(Own *own, double degrees)
{
    double angle = fmod(own->angle + degrees, 360);
    own->angle = angle < 0 ? angle + 360 : angle;
    ask(own);
    own->on_turn(own->data, own->angle);
}

// snippet: frames
// In a thread of Windows, which may not touch the interface.
static void CALLBACK can_draw(
    PTP_CALLBACK_INSTANCE instance, void *window, PTP_WAIT wait, TP_WAIT_RESULT result)
{
    (void)instance, (void)wait, (void)result;
    PostMessageW(window, NEXT, 0, 0);
}

// While it turns, each picture has the thread wait for the next one.
static void wait_for_next(Own *own)
{
    if (own->turns)
        SetThreadpoolWait(own->wait, own->gpu.can_draw, NULL);
}

static void go_on(Own *own)
{
    ULONGLONG now = GetTickCount64();
    double seconds = own->last_picture == 0 ? 0 : (double)(now - own->last_picture) / 1000;
    if (!own->turns)
        return;
    own->last_picture = now;
    ask(own);
    // It has stood still while it was hidden.
    turn_by(own, 30 * min(seconds, 0.1));
}
// end: frames

#define RELEASE(object)                                                                            \
    do {                                                                                           \
        if ((object) != NULL)                                                                      \
            IUnknown_Release((IUnknown *)(object));                                                \
        (object) = NULL;                                                                           \
    } while (0)

// snippet: release
static void release(Own *own)
{
    Gpu *gpu = &own->gpu;
    // From now on the thread waits for nothing that goes here.
    SetThreadpoolWait(own->wait, NULL, NULL);
    RELEASE(gpu->target);
    RELEASE(gpu->smooth);
    RELEASE(gpu->rasterizer);
    RELEASE(gpu->view);
    RELEASE(gpu->light);
    RELEASE(gpu->corners);
    RELEASE(gpu->chain);
    RELEASE(gpu->context);
    RELEASE(gpu->device);
    if (gpu->can_draw != NULL)
        CloseHandle(gpu->can_draw);
    memset(gpu, 0, sizeof *gpu);
}

// With the last message of the window.
static void end(Own *own)
{
    release(own);
    WaitForThreadpoolWaitCallbacks(own->wait, TRUE);
    CloseThreadpoolWait(own->wait);
    own->free_data(own->data);
    free(own);
}
// end: release

// snippet: device
// Goes on only after what has worked.
#define TRY(call)                                                                                  \
    do {                                                                                           \
        HRESULT result = (call);                                                                   \
        if (FAILED(result))                                                                        \
            return result;                                                                         \
    } while (0)

static HRESULT make_chain(Own *own, IDXGIDevice1 *device)
{
    IDXGIAdapter *adapter = NULL;
    IDXGIFactory2 *factory = NULL;
    IDXGISwapChain1 *chain = NULL;
    HRESULT result;
    DXGI_SWAP_CHAIN_DESC1 description = {
        .Format = DXGI_FORMAT_B8G8R8A8_UNORM,
        .SampleDesc = { 1, 0 },
        .BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT,
        .BufferCount = 2,
        .SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD,
        .Flags = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT,
    };
    TRY(IDXGIDevice1_GetAdapter(device, &adapter));
    result = IDXGIAdapter_GetParent(adapter, &IID_IDXGIFactory2, (void **)&factory);
    RELEASE(adapter);
    TRY(result);
    result = IDXGIFactory2_CreateSwapChainForHwnd(
        factory, (IUnknown *)device, own->window, &description, NULL, NULL, &chain);
    RELEASE(factory);
    TRY(result);
    result = IDXGISwapChain1_QueryInterface(chain, &IID_IDXGISwapChain2, (void **)&own->gpu.chain);
    RELEASE(chain);
    TRY(result);
    own->gpu.can_draw = IDXGISwapChain2_GetFrameLatencyWaitableObject(own->gpu.chain);
    return IDXGISwapChain2_SetMaximumFrameLatency(own->gpu.chain, 1);
}

static HRESULT make_shaders(Gpu *gpu)
{
    ID3DBlob *corners = NULL, *light = NULL;
    HRESULT result = D3DCompile(code, sizeof code - 1, NULL, NULL, NULL, "place_corner", "vs_5_0",
        0, 0, &corners, NULL);
    if (SUCCEEDED(result))
        result = D3DCompile(
            code, sizeof code - 1, NULL, NULL, NULL, "light", "ps_5_0", 0, 0, &light, NULL);
    if (SUCCEEDED(result))
        result = ID3D11Device_CreateVertexShader(gpu->device, ID3D10Blob_GetBufferPointer(corners),
            ID3D10Blob_GetBufferSize(corners), NULL, &gpu->corners);
    if (SUCCEEDED(result))
        result = ID3D11Device_CreatePixelShader(gpu->device, ID3D10Blob_GetBufferPointer(light),
            ID3D10Blob_GetBufferSize(light), NULL, &gpu->light);
    RELEASE(corners);
    RELEASE(light);
    return result;
}

static HRESULT make(Own *own)
{
    // Without a graphics card, Windows has a driver that computes on the processor.
    const D3D_DRIVER_TYPE drivers[] = { D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP };
    Gpu *gpu = &own->gpu;
    ID3D11DeviceContext *context = NULL;
    IDXGIDevice1 *device = NULL;
    HRESULT result = E_FAIL;
    D3D11_BUFFER_DESC view
        = { .ByteWidth = sizeof(View), .BindFlags = D3D11_BIND_CONSTANT_BUFFER };
    D3D11_RASTERIZER_DESC rasterizer = {
        .FillMode = D3D11_FILL_SOLID,
        // A body without dents needs no more to hide its back. Others need the depth.
        .CullMode = D3D11_CULL_BACK,
        .FrontCounterClockwise = TRUE,
        .DepthClipEnable = TRUE,
        .MultisampleEnable = TRUE,
    };
    for (int i = 0; i < 2 && FAILED(result); i++)
        result = D3D11CreateDevice(NULL, drivers[i], NULL, D3D11_CREATE_DEVICE_BGRA_SUPPORT, NULL,
            0, D3D11_SDK_VERSION, &gpu->device, NULL, &context);
    TRY(result);
    result = ID3D11DeviceContext_QueryInterface(
        context, &IID_ID3D11DeviceContext1, (void **)&gpu->context);
    RELEASE(context);
    TRY(result);
    TRY(ID3D11Device_QueryInterface(gpu->device, &IID_IDXGIDevice1, (void **)&device));
    result = make_chain(own, device);
    RELEASE(device);
    TRY(result);
    TRY(make_shaders(gpu));
    TRY(ID3D11Device_CreateBuffer(gpu->device, &view, NULL, &gpu->view));
    return ID3D11Device_CreateRasterizerState(gpu->device, &rasterizer, &gpu->rasterizer);
}
// end: device

// snippet: size
// The picture with four samples, as large as the window is now.
static HRESULT fit(Gpu *gpu, LONG width, LONG height)
{
    D3D11_TEXTURE2D_DESC description = {
        .Width = (UINT)width,
        .Height = (UINT)height,
        .MipLevels = 1,
        .ArraySize = 1,
        .Format = DXGI_FORMAT_B8G8R8A8_UNORM,
        .SampleDesc = { 4, 0 },
        .BindFlags = D3D11_BIND_RENDER_TARGET,
    };
    if (gpu->target != NULL && gpu->width == width && gpu->height == height)
        return S_OK;
    // Nobody may hold a buffer of the chain now.
    ID3D11DeviceContext1_ClearState(gpu->context);
    RELEASE(gpu->target);
    RELEASE(gpu->smooth);
    TRY(IDXGISwapChain2_ResizeBuffers(gpu->chain, 0, (UINT)width, (UINT)height,
        DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT));
    TRY(ID3D11Device_CreateTexture2D(gpu->device, &description, NULL, &gpu->smooth));
    gpu->width = width, gpu->height = height;
    return ID3D11Device_CreateRenderTargetView(
        gpu->device, (ID3D11Resource *)gpu->smooth, NULL, &gpu->target);
}
// end: size

// snippet: background
// That of the window around it, also if that is dark. A chain of a window cannot be seen
// through.
static void get_background(HWND window, float color[4])
{
    LOGBRUSH brush = { 0 };
    LRESULT answer = SendMessageW(GetParent(window), WM_CTLCOLORSTATIC, 0, (LPARAM)window);
    GetObjectW((HGDIOBJ)answer, sizeof brush, &brush);
    color[0] = (float)GetRValue(brush.lbColor) / 255;
    color[1] = (float)GetGValue(brush.lbColor) / 255;
    color[2] = (float)GetBValue(brush.lbColor) / 255;
    color[3] = 1;
}
// end: background

// A line around it for whoever works with the keys. GDI could not draw it: what comes from a
// chain lies above that.
static void show_focus(const Own *own, const float background[4], RECT area)
{
    const Gpu *gpu = &own->gpu;
    // Dark on light, and light on dark.
    const float color[4] = { 1 - background[0], 1 - background[1], 1 - background[2], 1 };
    const RECT lines[] = { { 0, 0, area.right, 2 },
        { 0, area.bottom - 2, area.right, area.bottom }, { 0, 0, 2, area.bottom },
        { area.right - 2, 0, area.right, area.bottom } };
    if (GetFocus() == own->window
        && !(SendMessageW(own->window, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS))
        ID3D11DeviceContext1_ClearView(
            gpu->context, (ID3D11View *)gpu->target, color, lines, ARRAYSIZE(lines));
}

// snippet: drawing
static HRESULT draw(Own *own)
{
    Gpu *gpu = &own->gpu;
    ID3D11Texture2D *screen = NULL;
    RECT area;
    float background[4], width, height;
    if (gpu->rasterizer == NULL)
        TRY(make(own));
    GetClientRect(own->window, &area);
    // It is in pixels, at every scale. Direct3D has no picture without any.
    TRY(fit(gpu, max(area.right, 1), max(area.bottom, 1)));
    width = (float)gpu->width, height = (float)gpu->height;
    get_background(own->window, background);
    View view = { { own->color[0], own->color[1], own->color[2], 1 },
        { min(width, height) / width, min(width, height) / height },
        (float)(own->angle * 3.14159265 / 180), 0 };
    D3D11_VIEWPORT port = { .Width = width, .Height = height, .MaxDepth = 1 };
    ID3D11DeviceContext1 *context = gpu->context;
    ID3D11DeviceContext1_UpdateSubresource(
        context, (ID3D11Resource *)gpu->view, 0, NULL, &view, 0, 0);
    ID3D11DeviceContext1_OMSetRenderTargets(context, 1, &gpu->target, NULL);
    ID3D11DeviceContext1_ClearRenderTargetView(context, gpu->target, background);
    ID3D11DeviceContext1_RSSetViewports(context, 1, &port);
    ID3D11DeviceContext1_RSSetState(context, gpu->rasterizer);
    ID3D11DeviceContext1_IASetPrimitiveTopology(context, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    ID3D11DeviceContext1_VSSetShader(context, gpu->corners, NULL, 0);
    ID3D11DeviceContext1_PSSetShader(context, gpu->light, NULL, 0);
    ID3D11DeviceContext1_VSSetConstantBuffers(context, 0, 1, &gpu->view);
    ID3D11DeviceContext1_PSSetConstantBuffers(context, 0, 1, &gpu->view);
    ID3D11DeviceContext1_Draw(context, 36, 0);
    show_focus(own, background, area);
    TRY(IDXGISwapChain2_GetBuffer(gpu->chain, 0, &IID_ID3D11Texture2D, (void **)&screen));
    ID3D11DeviceContext1_ResolveSubresource(context, (ID3D11Resource *)screen, 0,
        (ID3D11Resource *)gpu->smooth, 0, DXGI_FORMAT_B8G8R8A8_UNORM);
    RELEASE(screen);
    return IDXGISwapChain2_Present(gpu->chain, 1, 0);
}
// end: drawing

// snippet: device
static void paint(Own *own)
{
    PAINTSTRUCT area;
    HDC context = BeginPaint(own->window, &area);
    // Windows may ask for a picture in the middle of one.
    if (!own->is_drawing) {
        own->is_drawing = TRUE;
        HRESULT result = draw(own);
        own->is_drawing = FALSE;
        if (SUCCEEDED(result)) {
            wait_for_next(own);
        } else {
            release(own);
            TextOutW(context, 0, 0, L"No 3D", 5);
            // The graphics card may go: with a new driver, or if this one has failed. Then
            // the next picture makes all of it again.
            if (result == DXGI_ERROR_DEVICE_REMOVED || result == DXGI_ERROR_DEVICE_RESET)
                ask(own);
        }
    }
    EndPaint(own->window, &area);
}
// end: device

static LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM wparam, LPARAM lparam)
{
    Own *own = own_of(window);
    int x = GET_X_LPARAM(lparam);
    if (own == NULL)
        return DefWindowProcW(window, message, wparam, lparam);
    switch (message) {
    case WM_PAINT:
        paint(own);
        return 0;
    case WM_ERASEBKGND:
        return 1;
    case WM_SIZE:
    case WM_SETFOCUS:
    case WM_KILLFOCUS:
    case WM_UPDATEUISTATE:
        ask(own);
        break;
    case NEXT:
        go_on(own);
        return 0;
    case WM_NCDESTROY:
        SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        end(own);
        break;
    // The arrows are for the crystal, and Tab for the window.
    case WM_GETDLGCODE:
        return DLGC_WANTARROWS;
    case WM_KEYDOWN:
        if (wparam != VK_LEFT && wparam != VK_RIGHT)
            break;
        turn_by(own, wparam == VK_LEFT ? -5 : 5);
        return 0;
    case WM_LBUTTONDOWN:
        SetFocus(window);
        SetCapture(window);
        own->held_at = x;
        return 0;
    case WM_MOUSEMOVE:
        if (wparam & MK_LBUTTON) {
            int moved = x - own->held_at;
            own->held_at = x;
            turn_by(own, moved * 96.0 / GetDpiForWindow(window) / 2);
        }
        return 0;
    case WM_LBUTTONUP:
        ReleaseCapture();
        return 0;
    }
    return DefWindowProcW(window, message, wparam, lparam);
}

void *solid_new(const char *name, void (*on_turn)(void *data, double angle), void *data,
    void (*free_data)(void *data))
{
    static ATOM class;
    wchar_t title[200];
    HWND window;
    Own *own = calloc(1, sizeof *own);
    if (class == 0) {
        WNDCLASSW description = { .lpfnWndProc = procedure,
            .hInstance = GetModuleHandleW(NULL),
            .hCursor = LoadCursorW(NULL, (LPCWSTR)IDC_ARROW),
            .lpszClassName = L"OwnSolid" };
        class = RegisterClassW(&description);
    }
    if (own == NULL || !MultiByteToWideChar(CP_UTF8, 0, name, -1, title, ARRAYSIZE(title)))
        abort();
    // Without a place until the host has it, which is one of `HWND_MESSAGE`.
    window = CreateWindowExW(0, L"OwnSolid", title, WS_CHILD | WS_VISIBLE | WS_TABSTOP, 0, 0, 0, 0,
        HWND_MESSAGE, NULL, GetModuleHandleW(NULL), NULL);
    if (window == NULL)
        abort();
    own->window = window;
    own->wait = CreateThreadpoolWait(can_draw, window, NULL);
    own->on_turn = on_turn, own->data = data, own->free_data = free_data;
    SetWindowLongPtrW(window, GWLP_USERDATA, (LONG_PTR)own);
    return window;
}

void solid_show(void *solid, double angle)
{
    Own *own = own_of(solid);
    own->angle = angle;
    ask(own);
}

void solid_paint(void *solid, float red, float green, float blue)
{
    Own *own = own_of(solid);
    own->color[0] = red, own->color[1] = green, own->color[2] = blue;
    ask(own);
}

void solid_turn(void *solid, int is_on)
{
    Own *own = own_of(solid);
    own->turns = is_on != 0;
    own->last_picture = 0;
    // The next one follows from this one.
    ask(own);
}
