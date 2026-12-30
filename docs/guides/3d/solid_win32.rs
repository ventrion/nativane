//! The crystal on Windows: Direct3D 11 in a window of its own. To call Windows is `unsafe`.
#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Once;
use std::time::Instant;

use nativane::NativeHost;
use nativane::win32::{HostContent, control, windows};

use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetObjectW, HGDIOBJ, InvalidateRect, LOGBRUSH, PAINTSTRUCT, TextOutW,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CloseThreadpoolWait, CreateThreadpoolWait, PTP_CALLBACK_INSTANCE, PTP_WAIT, SetThreadpoolWait,
    WaitForThreadpoolWaitCallbacks,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, ReleaseCapture, SetCapture, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    DLGC_WANTARROWS, DefWindowProcW, GWLP_USERDATA, GetClientRect, GetParent, GetWindowLongPtrW,
    IDC_ARROW, LoadCursorW, PostMessageW, RegisterClassW, SendMessageW, SetWindowLongPtrW,
    UISF_HIDEFOCUS, WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_GETDLGCODE, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_QUERYUISTATE,
    WM_SETFOCUS, WM_SIZE, WM_UPDATEUISTATE, WM_USER, WNDCLASSW, WS_TABSTOP,
};
use windows::core::{Interface as _, PCSTR, Result, s, w};

// The crystal has no file: the graphics card computes its 36 corners, three for each side.
const CODE: &str = "
cbuffer View { float4 color; float2 fit; float angle; };
struct Corner {
    float4 at : SV_Position;
    nointerpolation float3 normal : NORMAL;
    float3 place : PLACE;
};

float3 corner(int side) {
    float at = radians(60.0 * side);
    return float3(0.75 * cos(at), 0.0, 0.75 * sin(at));
}

float3 turned(float3 from) {
    float2 a = float2(cos(angle), sin(angle));
    from.xz = float2(a.x * from.x + a.y * from.z, a.x * from.z - a.y * from.x);
    // It leans to us, so that one sees it from above.
    return float3(from.x, 0.94 * from.y - 0.34 * from.z, 0.34 * from.y + 0.94 * from.z);
}

Corner place_corner(uint id : SV_VertexID) {
    int side = id / 3;
    int upper = side < 6 ? 1 : 0;
    // Against the clock, seen from outside.
    float3 points[3] = { float3(0.0, upper == 1 ? 1.1 : -1.1, 0.0), corner(side + upper),
        corner(side + 1 - upper) };
    Corner result;
    result.normal = turned(normalize(cross(points[1] - points[0], points[2] - points[0])));
    result.place = turned(points[id % 3]) - float3(0.0, 0.0, 4.0);
    result.at = float4(fit * 3.0 * result.place.xy, -0.5 * result.place.z, -result.place.z);
    return result;
}

float4 light(Corner corner) : SV_Target {
    float3 light = normalize(float3(-0.5, 0.7, 0.8));
    float shade = 0.4 + 0.6 * max(dot(corner.normal, light), 0.0);
    float3 seen = normalize(-corner.place);
    float shine = pow(max(dot(reflect(-light, corner.normal), seen), 0.0), 12.0);
    return float4(min(color.rgb * shade + 0.35 * shine, 1.0), 1.0);
}";

/// What the graphics card gets with each picture, as `View` above.
#[repr(C)]
struct Look {
    color: [f32; 4],
    fit: [f32; 2],
    angle: f32,
    unused: f32,
}

/// What the rest of the application has of the crystal.
#[derive(Clone)]
pub struct Solid(Option<Rc<Own>>);

struct Own {
    window: HWND,
    gpu: RefCell<Option<Gpu>>,
    /// In degrees.
    angle: Cell<f64>,
    color: Cell<[f32; 3]>,
    turns: Cell<bool>,
    last_picture: Cell<Option<Instant>>,
    /// Waits in a thread of Windows until the screen can take another picture.
    wait: PTP_WAIT,
    /// Where the mouse has been, in pixels.
    held_at: Cell<i32>,
    on_turn: Box<dyn Fn(f64)>,
}

/// A message of our own: the screen can take another picture.
const NEXT: u32 = WM_USER + 1;

impl Solid {
    /// `on_turn` is called when it has been turned, by the user or by itself.
    pub fn new(name: &str, on_turn: impl Fn(f64) + 'static) -> Solid {
        static REGISTERED: Once = Once::new();
        // SAFETY: the class has a name and a procedure that stay.
        REGISTERED.call_once(|| unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: w!("OwnSolid"),
                ..Default::default()
            };
            RegisterClassW(&class);
        });
        // The application sees an error of this among its others.
        let Ok(window) = control("OwnSolid", name, WS_TABSTOP, 0.0, 0.0) else {
            return Solid(None);
        };
        // SAFETY: the function below only takes the handle, valid or not.
        let wait = unsafe { CreateThreadpoolWait(Some(can_draw), Some(window.0), None) };
        let own = Rc::new(Own {
            window,
            gpu: RefCell::default(),
            angle: Cell::default(),
            color: Cell::default(),
            turns: Cell::default(),
            last_picture: Cell::default(),
            wait: wait.unwrap_or_default(),
            held_at: Cell::default(),
            on_turn: Box::new(on_turn),
        });
        // SAFETY: the procedure lets go of it with the last message of the window.
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, Rc::into_raw(own.clone()) as isize) };
        Solid(Some(own))
    }

    pub fn put_into(&self, host: NativeHost) {
        if let Some(own) = &self.0 {
            host.content(own.window);
        }
    }

    pub fn show(&self, angle: f64) {
        if let Some(own) = &self.0 {
            own.show(angle);
        }
    }

    pub fn paint(&self, color: [f32; 3]) {
        if let Some(own) = &self.0 {
            own.color.set(color);
            own.ask();
        }
    }

    pub fn turn(&self, on: bool) {
        if let Some(own) = &self.0 {
            own.turns.set(on);
            own.last_picture.set(None);
            // The next one follows from this one.
            own.ask();
        }
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: `Solid::new` has left an `Rc` there or nothing, and this one holds what it is
    // for as long as the message takes. The other calls get what this function has got.
    unsafe {
        let own = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Own;
        if own.is_null() {
            return DefWindowProcW(window, message, wparam, lparam);
        }
        Rc::increment_strong_count(own);
        let held = Rc::from_raw(own);
        match message {
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let context = BeginPaint(window, &mut paint);
                if let Err(error) = held.draw() {
                    let text: Vec<u16> = format!("No 3D: {error}").encode_utf16().collect();
                    let _ = TextOutW(context, 0, 0, &text);
                }
                let _ = EndPaint(window, &paint);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_SIZE | WM_SETFOCUS | WM_KILLFOCUS | WM_UPDATEUISTATE => {
                held.ask();
                return DefWindowProcW(window, message, wparam, lparam);
            }
            NEXT => held.go_on(),
            WM_NCDESTROY => {
                held.end();
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                drop(Rc::from_raw(own));
                return DefWindowProcW(window, message, wparam, lparam);
            }
            // The arrows are for the crystal, and Tab for the window.
            WM_GETDLGCODE => return LRESULT(DLGC_WANTARROWS as isize),
            WM_KEYDOWN if wparam.0 == 0x25 => held.turn_by(-5.0),
            WM_KEYDOWN if wparam.0 == 0x27 => held.turn_by(5.0),
            WM_LBUTTONDOWN => {
                let _ = SetFocus(Some(window));
                SetCapture(window);
                held.held_at.set(i32::from(lparam.0 as i16));
            }
            WM_MOUSEMOVE if wparam.0 & 1 != 0 => {
                let x = i32::from(lparam.0 as i16);
                let moved = f64::from(x - held.held_at.replace(x));
                held.turn_by(moved * 96.0 / f64::from(GetDpiForWindow(window)) / 2.0);
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

// snippet: frames
/// In a thread of Windows, which may not touch the interface.
unsafe extern "system" fn can_draw(
    _: PTP_CALLBACK_INSTANCE,
    window: *mut c_void,
    _: PTP_WAIT,
    _: u32,
) {
    // SAFETY: takes a handle, valid or not.
    let _ = unsafe { PostMessageW(Some(HWND(window)), NEXT, WPARAM(0), LPARAM(0)) };
}

impl Own {
    /// Windows sends `WM_PAINT` once it has nothing else to do, and not while the window is
    /// hidden or minimized. So nothing runs then.
    fn ask(&self) {
        // SAFETY: takes a handle, valid or not.
        let _ = unsafe { InvalidateRect(Some(self.window), None, false) };
    }

    fn show(&self, angle: f64) {
        self.angle.set(angle);
        self.ask();
    }

    /// While it turns, each picture has the thread wait for the next one.
    fn wait_for_next(&self, can_draw: HANDLE) {
        if self.turns.get() {
            // SAFETY: both live until `end`.
            unsafe { SetThreadpoolWait(self.wait, Some(can_draw), None) };
        }
    }

    fn go_on(&self) {
        if !self.turns.get() {
            return;
        }
        let now = Instant::now();
        let last = self.last_picture.replace(Some(now)).unwrap_or(now);
        // It has stood still while it was hidden.
        let seconds = (now - last).as_secs_f64().min(0.1);
        self.turn_by(30.0 * seconds);
        self.ask();
    }

    /// Shows it, and then tells the application, whose state follows.
    fn turn_by(&self, degrees: f64) {
        let angle = (self.angle.get() + degrees).rem_euclid(360.0);
        self.show(angle);
        (self.on_turn)(angle);
    }
}
// end: frames

/// What there is on the graphics card.
struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext1,
    chain: IDXGISwapChain2,
    /// Says when the chain can take another picture.
    can_draw: HANDLE,
    corners: ID3D11VertexShader,
    light: ID3D11PixelShader,
    look: ID3D11Buffer,
    rasterizer: ID3D11RasterizerState,
    /// The picture with four samples for each pixel, for smooth edges, and its size.
    smooth: Option<Smooth>,
    size: [u32; 2],
}

type Smooth = (ID3D11Texture2D, ID3D11RenderTargetView);

const WAITABLE: DXGI_SWAP_CHAIN_FLAG = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;
const ONE_SAMPLE: DXGI_SAMPLE_DESC = DXGI_SAMPLE_DESC {
    Count: 1,
    Quality: 0,
};

impl Own {
    // snippet: device
    /// The graphics card may go: with a new driver, or if this one has failed. Then the next
    /// picture makes all of it again.
    fn draw(&self) -> Result<()> {
        // Taken if Windows asks for a picture in the middle of one.
        let Ok(mut place) = self.gpu.try_borrow_mut() else {
            return Ok(());
        };
        let gpu = match &mut *place {
            Some(gpu) => gpu,
            none => none.insert(Gpu::new(self.window)?),
        };
        let drawn = self.draw_with(gpu);
        if let Err(error) = &drawn
            && [DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET].contains(&error.code())
        {
            // SAFETY: from now on the thread waits for nothing that goes with it.
            unsafe { SetThreadpoolWait(self.wait, None, None) };
            *place = None;
            self.ask();
            return Ok(());
        }
        self.wait_for_next(gpu.can_draw);
        drawn
    }
    // end: device

    // snippet: drawing
    fn draw_with(&self, gpu: &mut Gpu) -> Result<()> {
        // SAFETY: calls of interfaces that are there, with places that live until each
        // returns, and `Look` is what the shaders expect.
        unsafe {
            let mut area = RECT::default();
            GetClientRect(self.window, &mut area)?;
            // It is in pixels, at every scale. Direct3D has no picture without any.
            let size = [area.right.max(1) as u32, area.bottom.max(1) as u32];
            let picture = gpu.fit(size)?;
            let (_, view) = &picture;
            let [width, height] = size.map(|side| side as f32);
            let [red, green, blue] = self.color.get();
            let look = Look {
                color: [red, green, blue, 1.0],
                fit: [width.min(height) / width, width.min(height) / height],
                angle: self.angle.get().to_radians() as f32,
                unused: 0.0,
            };
            let context = &gpu.context;
            let data = (&raw const look).cast();
            context.UpdateSubresource(&gpu.look, 0, None, data, 0, 0);
            context.OMSetRenderTargets(Some(&[Some(view.clone())]), None);
            context.ClearRenderTargetView(view, &self.background());
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: width,
                Height: height,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            context.RSSetState(&gpu.rasterizer);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&gpu.corners, None);
            context.PSSetShader(&gpu.light, None);
            let looks = [Some(gpu.look.clone())];
            context.VSSetConstantBuffers(0, Some(&looks));
            context.PSSetConstantBuffers(0, Some(&looks));
            context.Draw(36, 0);
            self.show_focus(gpu, view, area);
            let screen: ID3D11Texture2D = gpu.chain.GetBuffer(0)?;
            let format = DXGI_FORMAT_B8G8R8A8_UNORM;
            context.ResolveSubresource(&screen, 0, &picture.0, 0, format);
            gpu.chain.Present(1, DXGI_PRESENT::default()).ok()
        }
    }
    // end: drawing

    /// A line around it for whoever works with the keys. GDI could not draw it: what comes
    /// from a chain lies above that.
    unsafe fn show_focus(&self, gpu: &Gpu, view: &ID3D11RenderTargetView, area: RECT) {
        let RECT { right, bottom, .. } = area;
        // SAFETY: as in `draw_with`.
        unsafe {
            let state = SendMessageW(self.window, WM_QUERYUISTATE, None, None);
            if GetFocus() != self.window || state.0 as u32 & UISF_HIDEFOCUS != 0 {
                return;
            }
            // Dark on light, and light on dark.
            let [red, green, blue, _] = self.background().map(|part| 1.0 - part);
            let line = |left, top, right, bottom| RECT {
                left,
                top,
                right,
                bottom,
            };
            let lines = [
                line(0, 0, right, 2),
                line(0, bottom - 2, right, bottom),
                line(0, 0, 2, bottom),
                line(right - 2, 0, right, bottom),
            ];
            let color = [red, green, blue, 1.0];
            gpu.context.ClearView(view, &color, Some(&lines));
        }
    }

    // snippet: background
    /// That of the window around it, also if that is dark. A chain of a window cannot be
    /// seen through.
    unsafe fn background(&self) -> [f32; 4] {
        let mut brush = LOGBRUSH::default();
        // SAFETY: takes handles, valid or not, and a place of that size.
        unsafe {
            let host = GetParent(self.window).unwrap_or_default();
            let (none, own) = (WPARAM(0), LPARAM(self.window.0 as isize));
            let answer = SendMessageW(host, WM_CTLCOLORSTATIC, Some(none), Some(own));
            let (place, size) = (&raw mut brush, size_of::<LOGBRUSH>() as i32);
            GetObjectW(HGDIOBJ(answer.0 as *mut _), size, Some(place.cast()));
        }
        let [red, green, blue, _] = brush.lbColor.0.to_le_bytes();
        [red, green, blue, 255].map(|part| f32::from(part) / 255.0)
    }
    // end: background

    // snippet: release
    /// With the last message of the window. What is on the graphics card goes with `gpu`.
    fn end(&self) {
        // SAFETY: nobody uses it after this, and the thread has left `can_draw`.
        unsafe {
            SetThreadpoolWait(self.wait, None, None);
            WaitForThreadpoolWaitCallbacks(self.wait, true);
            CloseThreadpoolWait(self.wait);
        }
        self.gpu.take();
    }
    // end: release
}

impl Gpu {
    // snippet: device
    fn new(window: HWND) -> Result<Gpu> {
        // SAFETY: calls of interfaces that are there, with descriptions that live until the
        // calls return.
        unsafe {
            let (mut device, mut context) = (None, None);
            // Without a graphics card, Windows has a driver that computes on the processor.
            for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
                let (module, version) = (HMODULE::default(), D3D11_SDK_VERSION);
                let (device, context) = (Some(&raw mut device), Some(&raw mut context));
                let made = D3D11CreateDevice(
                    None, driver, module, flags, None, version, device, None, context,
                );
                if made.is_ok() {
                    break;
                }
            }
            let device: ID3D11Device = device.ok_or(DXGI_ERROR_UNSUPPORTED)?;
            let context: ID3D11DeviceContext = context.ok_or(DXGI_ERROR_UNSUPPORTED)?;

            let adapter = device.cast::<IDXGIDevice>()?.GetAdapter()?;
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let description = DXGI_SWAP_CHAIN_DESC1 {
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: ONE_SAMPLE,
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                Flags: WAITABLE.0 as u32,
                ..Default::default()
            };
            let chain =
                factory.CreateSwapChainForHwnd(&device, window, &description, None, None)?;
            let chain: IDXGISwapChain2 = chain.cast()?;
            chain.SetMaximumFrameLatency(1)?;

            let (corners, light) = (
                compile(s!("place_corner"), s!("vs_5_0"))?,
                compile(s!("light"), s!("ps_5_0"))?,
            );
            let (mut vertex, mut pixel, mut look, mut rasterizer) = (None, None, None, None);
            device.CreateVertexShader(bytes(&corners), None, Some(&mut vertex))?;
            device.CreatePixelShader(bytes(&light), None, Some(&mut pixel))?;
            let description = D3D11_BUFFER_DESC {
                ByteWidth: size_of::<Look>() as u32,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            device.CreateBuffer(&description, None, Some(&mut look))?;
            let description = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                // A body without dents needs no more to hide its back. Others need the depth.
                CullMode: D3D11_CULL_BACK,
                FrontCounterClockwise: true.into(),
                DepthClipEnable: true.into(),
                MultisampleEnable: true.into(),
                ..Default::default()
            };
            device.CreateRasterizerState(&description, Some(&mut rasterizer))?;
            let missing = || windows::core::Error::from(DXGI_ERROR_UNSUPPORTED);
            Ok(Gpu {
                can_draw: chain.GetFrameLatencyWaitableObject(),
                context: context.cast()?,
                chain,
                device,
                corners: vertex.ok_or_else(missing)?,
                light: pixel.ok_or_else(missing)?,
                look: look.ok_or_else(missing)?,
                rasterizer: rasterizer.ok_or_else(missing)?,
                smooth: None,
                size: [0, 0],
            })
        }
    }
    // end: device

    // snippet: size
    /// The picture with four samples, as large as the window is now.
    fn fit(&mut self, size: [u32; 2]) -> Result<Smooth> {
        if let Some(smooth) = &self.smooth
            && self.size == size
        {
            return Ok(smooth.clone());
        }
        let [width, height] = size;
        // SAFETY: nobody holds a buffer of the chain now, and the descriptions are whole.
        unsafe {
            self.context.ClearState();
            let same = DXGI_FORMAT::default();
            self.chain.ResizeBuffers(0, width, height, same, WAITABLE)?;
            let description = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 4,
                    Quality: 0,
                },
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                ..Default::default()
            };
            let (mut texture, mut view) = (None, None);
            let device = &self.device;
            device.CreateTexture2D(&description, None, Some(&mut texture))?;
            let texture: ID3D11Texture2D = texture.ok_or(DXGI_ERROR_UNSUPPORTED)?;
            device.CreateRenderTargetView(&texture, None, Some(&mut view))?;
            let smooth = (texture, view.ok_or(DXGI_ERROR_UNSUPPORTED)?);
            self.size = size;
            self.smooth = Some(smooth.clone());
            Ok(smooth)
        }
    }
    // end: size
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // SAFETY: the handle belongs to whoever has asked for it, and nobody waits for it.
        let _ = unsafe { CloseHandle(self.can_draw) };
    }
}

fn compile(function: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    let mut code = None;
    let (from, length) = (CODE.as_ptr().cast(), CODE.len());
    // SAFETY: the code is as long as that.
    unsafe {
        D3DCompile(
            from, length, None, None, None, function, target, 0, 0, &mut code, None,
        )?;
    }
    code.ok_or_else(|| DXGI_ERROR_UNSUPPORTED.into())
}

fn bytes(code: &ID3DBlob) -> &[u8] {
    // SAFETY: it has that many bytes for as long as it is there.
    unsafe { std::slice::from_raw_parts(code.GetBufferPointer().cast(), code.GetBufferSize()) }
}
