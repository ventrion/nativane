//! The crystal on macOS: Metal in an `MTKView`. To define a class is `unsafe`.
#![allow(unsafe_code)]

use std::cell::{Cell, OnceCell};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::time::Instant;

use nativane::NativeHost;
use nativane::appkit::{HostContent, objc2, objc2_app_kit, objc2_foundation};

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility as _, NSAccessibilityImageRole, NSEvent, NSRectFill, NSTextField,
    NSWindowDidChangeOcclusionStateNotification, NSWindowDidDeminiaturizeNotification,
    NSWindowDidMiniaturizeNotification, NSWindowOcclusionState,
};
use objc2_foundation::{NSNotificationCenter, NSObjectProtocol, NSRect, NSString};
use objc2_metal::{
    MTLClearColor, MTLCommandBuffer as _, MTLCommandEncoder as _, MTLCommandQueue,
    MTLCreateSystemDefaultDevice, MTLCullMode, MTLDevice, MTLLibrary as _, MTLPrimitiveType,
    MTLRenderCommandEncoder as _, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLWinding,
};
use objc2_metal_kit::MTKView;

// The crystal has no file: the graphics card computes its 36 corners, three for each side.
const CODE: &str = "
#include <metal_stdlib>
using namespace metal;
struct View { float4 color; float2 fit; float angle; };
struct Corner { float4 at [[position]]; float3 normal [[flat]]; float3 place; };
static float3 corner(int side) {
    float at = float(side) * M_PI_F / 3.0;
    return float3(0.75 * cos(at), 0.0, 0.75 * sin(at));
}
static float3 turned(float3 point, float angle) {
    float2 a = float2(cos(angle), sin(angle));
    point.xz = float2(a.x * point.x + a.y * point.z, a.x * point.z - a.y * point.x);
    // It leans to us, so that one sees it from above.
    return float3(point.x, 0.94 * point.y - 0.34 * point.z,
        0.34 * point.y + 0.94 * point.z);
}
vertex Corner place_corner(uint id [[vertex_id]], constant View &view [[buffer(0)]]) {
    int side = id / 3;
    int upper = side < 6 ? 1 : 0;
    // Against the clock, seen from outside.
    float3 points[3] = { float3(0.0, upper == 1 ? 1.1 : -1.1, 0.0),
        corner(side + upper), corner(side + 1 - upper) };
    Corner out;
    out.normal = turned(
        normalize(cross(points[1] - points[0], points[2] - points[0])), view.angle);
    out.place = turned(points[id % 3], view.angle) - float3(0.0, 0.0, 4.0);
    out.at = float4(view.fit * 3.0 * out.place.xy, -0.5 * out.place.z, -out.place.z);
    return out;
}
fragment float4 light(Corner in [[stage_in]], constant View &view [[buffer(0)]]) {
    float3 light = normalize(float3(-0.5, 0.7, 0.8));
    float shade = 0.4 + 0.6 * max(dot(in.normal, light), 0.0);
    float shine = pow(
        max(dot(reflect(-light, in.normal), normalize(-in.place)), 0.0), 12.0);
    return float4(min(view.color.rgb * shade + 0.35 * shine, 1.0), 1.0);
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
pub struct Solid(Result<Retained<View>, String>);

type Queue = Retained<ProtocolObject<dyn MTLCommandQueue>>;
type Pipeline = Retained<ProtocolObject<dyn MTLRenderPipelineState>>;

pub struct Own {
    metal: OnceCell<(Queue, Pipeline)>,
    /// In degrees.
    angle: Cell<f64>,
    color: Cell<[f32; 3]>,
    turns: Cell<bool>,
    last_picture: Cell<Option<Instant>>,
    on_turn: Box<dyn Fn(f64)>,
}

impl Solid {
    // snippet: device
    /// `on_turn` is called when it has been turned, by the user or by itself.
    pub fn new(name: &str, on_turn: impl Fn(f64) + 'static) -> Solid {
        let make = || {
            // The interface is on the main thread, the only one with views.
            let main = MainThreadMarker::new().ok_or("not the main thread")?;
            // There is none in some virtual machines.
            let device = MTLCreateSystemDefaultDevice().ok_or("This Mac has no Metal.")?;
            let view = View::alloc(main).set_ivars(Own {
                metal: OnceCell::new(),
                angle: Cell::default(),
                color: Cell::default(),
                turns: Cell::default(),
                last_picture: Cell::default(),
                on_turn: Box::new(on_turn),
            });
            // SAFETY: the initializer of `MTKView`, with its types.
            let view: Retained<View> =
                unsafe { msg_send![super(view), initWithFrame: NSRect::ZERO, device: &*device] };
            view.prepare(&device)?;
            view.setAccessibilityElement(true);
            // SAFETY: a constant of AppKit.
            view.setAccessibilityRole(Some(unsafe { NSAccessibilityImageRole }));
            view.setAccessibilityLabel(Some(&NSString::from_str(name)));
            view.follow_windows();
            view.change_pace();
            Ok(view)
        };
        Solid(make())
    }

    pub fn put_into(&self, host: NativeHost) {
        match (&self.0, MainThreadMarker::new()) {
            (Ok(view), _) => host.content(view),
            (Err(reason), Some(main)) => {
                let text = NSString::from_str(reason);
                host.content(&NSTextField::wrappingLabelWithString(&text, main))
            }
            _ => host,
        };
    }
    // end: device

    pub fn show(&self, angle: f64) {
        if let Ok(view) = &self.0 {
            view.show(angle);
        }
    }

    pub fn paint(&self, color: [f32; 3]) {
        if let Ok(view) = &self.0 {
            view.ivars().color.set(color);
            view.setNeedsDisplay(true);
        }
    }

    pub fn turn(&self, on: bool) {
        if let Ok(view) = &self.0 {
            view.ivars().turns.set(on);
            view.change_pace();
        }
    }
}

define_class!(
    // SAFETY: `MTKView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = MTKView)]
    #[thread_kind = MainThreadOnly]
    #[name = "OwnSolid"]
    #[ivars = Own]
    pub struct View;

    // SAFETY: it has no methods that are required.
    unsafe impl NSObjectProtocol for View {}

    impl View {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            if !self.isPaused() {
                self.go_on();
            }
            // Nothing is missing if there is no picture just now: none is to be seen.
            let _ = self.draw_crystal();
        }

        // snippet: frames
        #[unsafe(method(viewDidHide))]
        fn view_did_hide(&self) {
            // SAFETY: what it overrides.
            let () = unsafe { msg_send![super(self), viewDidHide] };
            self.change_pace();
        }

        #[unsafe(method(viewDidUnhide))]
        fn view_did_unhide(&self) {
            // SAFETY: as above.
            let () = unsafe { msg_send![super(self), viewDidUnhide] };
            self.change_pace();
        }

        #[unsafe(method(viewDidMoveToWindow))]
        fn view_did_move_to_window(&self) {
            // SAFETY: as above.
            let () = unsafe { msg_send![super(self), viewDidMoveToWindow] };
            self.change_pace();
        }

        #[unsafe(method(changePace))]
        fn pace_changes(&self) {
            self.change_pace();
        }
        // end: frames

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            self.bounds()
        }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            NSRectFill(self.bounds());
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) {
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self));
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.turn_by(event.deltaX() / 2.0);
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            match event.keyCode() {
                123 => self.turn_by(-5.0),
                124 => self.turn_by(5.0),
                // SAFETY: as above.
                _ => unsafe { msg_send![super(self), keyDown: event] },
            }
        }
    }
);

impl View {
    // snippet: device
    fn prepare(&self, device: &ProtocolObject<dyn MTLDevice>) -> Result<(), String> {
        // Smooth edges: four samples for each pixel. The view brings them together.
        self.setSampleCount(4);
        // Where there is no crystal, the window is seen, light or dark.
        self.setClearColor(MTLClearColor {
            red: 0.0,
            green: 0.0,
            blue: 0.0,
            alpha: 0.0,
        });
        if let Some(layer) = self.layer() {
            layer.setOpaque(false);
        }
        let code = NSString::from_str(CODE);
        let library = device
            .newLibraryWithSource_options_error(&code, None)
            .map_err(|error| error.localizedDescription().to_string())?;
        let function = |name| library.newFunctionWithName(&NSString::from_str(name));
        let pipeline = MTLRenderPipelineDescriptor::new();
        pipeline.setVertexFunction(function("place_corner").as_deref());
        pipeline.setFragmentFunction(function("light").as_deref());
        pipeline.setRasterSampleCount(self.sampleCount());
        // SAFETY: there is always a first one.
        unsafe { pipeline.colorAttachments().objectAtIndexedSubscript(0) }
            .setPixelFormat(self.colorPixelFormat());
        let pipeline = device
            .newRenderPipelineStateWithDescriptor_error(&pipeline)
            .map_err(|error| error.localizedDescription().to_string())?;
        let queue = device.newCommandQueue().ok_or("Metal has no queue.")?;
        let _ = self.ivars().metal.set((queue, pipeline));
        Ok(())
    }
    // end: device

    // snippet: drawing
    fn draw_crystal(&self) -> Option<()> {
        let own = self.ivars();
        let (queue, pipeline) = own.metal.get()?;
        // The size of the picture follows the view and the scale of the screen by itself.
        let size = self.drawableSize();
        let smaller = size.width.min(size.height);
        // Before the first turn it has no size yet.
        if smaller < 1.0 {
            return None;
        }
        // None while nothing of the window is to be seen.
        let pass = self.currentRenderPassDescriptor()?;
        let drawable = self.currentDrawable()?;
        let [red, green, blue] = own.color.get();
        let look = Look {
            color: [red, green, blue, 1.0],
            fit: [
                (smaller / size.width) as f32,
                (smaller / size.height) as f32,
            ],
            angle: own.angle.get().to_radians() as f32,
            unused: 0.0,
        };
        let commands = queue.commandBuffer()?;
        let encoder = commands.renderCommandEncoderWithDescriptor(&pass)?;
        encoder.setRenderPipelineState(pipeline);
        // A body without dents needs no more to hide its back. Others need the depth.
        encoder.setFrontFacingWinding(MTLWinding::CounterClockwise);
        encoder.setCullMode(MTLCullMode::Back);
        let (place, length) = (NonNull::from(&look).cast::<c_void>(), size_of::<Look>());
        // SAFETY: Metal copies `look`, and the code above asks for no more than 36 corners.
        unsafe {
            encoder.setVertexBytes_length_atIndex(place, length, 0);
            encoder.setFragmentBytes_length_atIndex(place, length, 0);
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 36);
        }
        encoder.endEncoding();
        commands.presentDrawable(ProtocolObject::from_ref(&*drawable));
        commands.commit();
        Some(())
    }
    // end: drawing

    // snippet: frames
    /// Another window may cover all of this one, or the user puts it into the Dock. AppKit
    /// tells it of every window, which costs nothing, and forgets it when it goes.
    fn follow_windows(&self) {
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: constants of AppKit, and the method is above and takes nothing.
        unsafe {
            for name in [
                NSWindowDidChangeOcclusionStateNotification,
                NSWindowDidMiniaturizeNotification,
                NSWindowDidDeminiaturizeNotification,
            ] {
                let method = sel!(changePace);
                center.addObserver_selector_name_object(self, method, Some(name), None);
            }
        }
    }

    fn show(&self, angle: f64) {
        self.ivars().angle.set(angle);
        self.setNeedsDisplay(true);
    }

    /// While it turns and is seen, the view asks for a picture with each of the screen, 60 a
    /// second at most (`preferredFramesPerSecond`). Else it draws when it is asked to.
    fn change_pace(&self) {
        let is_seen = !self.isHiddenOrHasHiddenAncestor()
            && self.window().is_some_and(|window| {
                let state = window.occlusionState();
                // In the Dock, macOS 26 still calls a window visible.
                state.contains(NSWindowOcclusionState::Visible) && !window.isMiniaturized()
            });
        let is_running = self.ivars().turns.get() && is_seen;
        self.ivars().last_picture.set(None);
        self.setEnableSetNeedsDisplay(!is_running);
        self.setPaused(!is_running);
        self.setNeedsDisplay(true);
    }

    fn go_on(&self) {
        let now = Instant::now();
        let last = self.ivars().last_picture.replace(Some(now));
        let time = now - last.unwrap_or(now);
        self.turn_by(30.0 * time.as_secs_f64());
    }

    /// Shows it, and then tells the application, whose state follows.
    fn turn_by(&self, degrees: f64) {
        let own = self.ivars();
        let angle = (own.angle.get() + degrees).rem_euclid(360.0);
        self.show(angle);
        (own.on_turn)(angle);
    }
    // end: frames
}
