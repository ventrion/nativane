//go:build darwin

// The crystal on macOS: Metal in an MTKView, with ARC.

#import <AppKit/AppKit.h>
#import <MetalKit/MetalKit.h>

#include <math.h>

#include "solid.h"

// The crystal has no file: the graphics card computes its 36 corners, three for each side.
static NSString *const code
    = @"#include <metal_stdlib>\n"
       "using namespace metal;\n"
       "struct View { float4 color; float2 fit; float angle; };\n"
       "struct Corner { float4 at [[position]]; float3 normal [[flat]]; float3 place; };\n"
       "static float3 corner(int side) {\n"
       "    float at = float(side) * M_PI_F / 3.0;\n"
       "    return float3(0.75 * cos(at), 0.0, 0.75 * sin(at));\n"
       "}\n"
       "static float3 turned(float3 point, float angle) {\n"
       "    float2 a = float2(cos(angle), sin(angle));\n"
       "    point.xz = float2(a.x * point.x + a.y * point.z, a.x * point.z - a.y * point.x);\n"
       // It leans to us, so that one sees it from above.
       "    return float3(point.x, 0.94 * point.y - 0.34 * point.z,\n"
       "        0.34 * point.y + 0.94 * point.z);\n"
       "}\n"
       "vertex Corner place_corner(uint id [[vertex_id]], constant View &view [[buffer(0)]]) {\n"
       "    int side = id / 3;\n"
       "    int upper = side < 6 ? 1 : 0;\n"
       // Against the clock, seen from outside.
       "    float3 points[3] = { float3(0.0, upper == 1 ? 1.1 : -1.1, 0.0),\n"
       "        corner(side + upper), corner(side + 1 - upper) };\n"
       "    Corner out;\n"
       "    out.normal = turned(\n"
       "        normalize(cross(points[1] - points[0], points[2] - points[0])), view.angle);\n"
       "    out.place = turned(points[id % 3], view.angle) - float3(0.0, 0.0, 4.0);\n"
       "    out.at = float4(view.fit * 3.0 * out.place.xy, -0.5 * out.place.z, -out.place.z);\n"
       "    return out;\n"
       "}\n"
       "fragment float4 light(Corner in [[stage_in]], constant View &view [[buffer(0)]]) {\n"
       "    float3 light = normalize(float3(-0.5, 0.7, 0.8));\n"
       "    float shade = 0.4 + 0.6 * max(dot(in.normal, light), 0.0);\n"
       "    float shine = pow(\n"
       "        max(dot(reflect(-light, in.normal), normalize(-in.place)), 0.0), 12.0);\n"
       "    return float4(min(view.color.rgb * shade + 0.35 * shine, 1.0), 1.0);\n"
       "}\n";

// What the graphics card gets with each picture, as `View` above.
typedef struct {
    float color[4];
    float fit[2];
    float angle;
    float unused;
} View;

@interface OwnSolid : MTKView
@property(nonatomic) id<MTLCommandQueue> queue;
@property(nonatomic) id<MTLRenderPipelineState> pipeline;
// In degrees.
@property(nonatomic) double angle;
@property(nonatomic) NSColor *color;
@property(nonatomic) BOOL turns;
@property(nonatomic) NSTimeInterval lastPicture;
@property(nonatomic) void (*onTurn)(void *data, double angle);
@property(nonatomic) void *data;
@property(nonatomic) void (*freeData)(void *data);
@end

@implementation OwnSolid

- (void)dealloc
{
    self.freeData(self.data);
}

// snippet: device
// Without a device, or if the code is wrong, `error` says so.
- (BOOL)prepare:(NSError **)error
{
    id<MTLLibrary> library = [self.device newLibraryWithSource:code options:nil error:error];
    MTLRenderPipelineDescriptor *pipeline = [MTLRenderPipelineDescriptor new];
    // Smooth edges: four samples for each pixel. The view brings them together.
    self.sampleCount = 4;
    // Where there is no crystal, the window is seen, light or dark.
    self.clearColor = MTLClearColorMake(0, 0, 0, 0);
    self.layer.opaque = NO;
    pipeline.rasterSampleCount = self.sampleCount;
    pipeline.colorAttachments[0].pixelFormat = self.colorPixelFormat;
    pipeline.vertexFunction = [library newFunctionWithName:@"place_corner"];
    pipeline.fragmentFunction = [library newFunctionWithName:@"light"];
    if (library == nil)
        return NO;
    self.pipeline = [self.device newRenderPipelineStateWithDescriptor:pipeline error:error];
    self.queue = [self.device newCommandQueue];
    return self.pipeline != nil;
}
// end: device

// snippet: drawing
- (void)drawRect:(NSRect)area
{
    (void)area;
    if (!self.isPaused)
        [self goOn];
    // The size of the picture follows the view and the scale of the screen by itself.
    CGSize size = self.drawableSize;
    float smaller = (float)MIN(size.width, size.height);
    // Before the first turn it has no size yet.
    if (smaller < 1)
        return;
    // None while nothing of the window is to be seen.
    MTLRenderPassDescriptor *pass = self.currentRenderPassDescriptor;
    if (pass == nil || self.currentDrawable == nil)
        return;
    NSColor *color = self.color;
    View view = { { (float)color.redComponent, (float)color.greenComponent,
                      (float)color.blueComponent, 1 },
        { smaller / (float)size.width, smaller / (float)size.height },
        (float)(self.angle * M_PI / 180), 0 };
    id<MTLCommandBuffer> commands = [self.queue commandBuffer];
    id<MTLRenderCommandEncoder> encoder = [commands renderCommandEncoderWithDescriptor:pass];
    [encoder setRenderPipelineState:self.pipeline];
    // A body without dents needs no more to hide its back. Others need the depth.
    [encoder setFrontFacingWinding:MTLWindingCounterClockwise];
    [encoder setCullMode:MTLCullModeBack];
    [encoder setVertexBytes:&view length:sizeof view atIndex:0];
    [encoder setFragmentBytes:&view length:sizeof view atIndex:0];
    [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:36];
    [encoder endEncoding];
    [commands presentDrawable:self.currentDrawable];
    [commands commit];
}
// end: drawing

// snippet: frames
// While it turns and is seen, the view asks for a picture with each of the screen, 60 a second
// at most (`preferredFramesPerSecond`). Else it draws when it is asked to.
- (void)changePace
{
    // In the Dock, macOS 26 still calls a window visible.
    BOOL isSeen = !self.isHiddenOrHasHiddenAncestor && !self.window.isMiniaturized
        && (self.window.occlusionState & NSWindowOcclusionStateVisible);
    BOOL isRunning = self.turns && isSeen;
    self.lastPicture = 0;
    self.enableSetNeedsDisplay = !isRunning;
    self.paused = !isRunning;
    self.needsDisplay = YES;
}

- (void)goOn
{
    NSTimeInterval now = NSProcessInfo.processInfo.systemUptime;
    double seconds = self.lastPicture == 0 ? 0 : now - self.lastPicture;
    self.lastPicture = now;
    [self turnBy:30 * seconds];
}

// Shows it, and then tells the application, whose state follows.
- (void)turnBy:(double)degrees
{
    double angle = fmod(self.angle + degrees, 360);
    self.angle = angle < 0 ? angle + 360 : angle;
    self.needsDisplay = YES;
    self.onTurn(self.data, self.angle);
}

- (void)viewDidHide
{
    [super viewDidHide];
    [self changePace];
}

- (void)viewDidUnhide
{
    [super viewDidUnhide];
    [self changePace];
}

- (void)viewDidMoveToWindow
{
    [super viewDidMoveToWindow];
    [self changePace];
}

// Another window may cover all of this one, or the user puts it into the Dock. AppKit tells it
// of every window, which costs nothing, and forgets it when it goes.
- (void)followWindows
{
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    for (NSNotificationName name in @[
             NSWindowDidChangeOcclusionStateNotification, NSWindowDidMiniaturizeNotification,
             NSWindowDidDeminiaturizeNotification
         ])
        [center addObserver:self selector:@selector(changePace) name:name object:nil];
}
// end: frames

- (BOOL)acceptsFirstResponder
{
    return YES;
}

- (NSRect)focusRingMaskBounds
{
    return self.bounds;
}

- (void)drawFocusRingMask
{
    NSRectFill(self.bounds);
}

- (void)mouseDown:(NSEvent *)event
{
    (void)event;
    [self.window makeFirstResponder:self];
}

- (void)mouseDragged:(NSEvent *)event
{
    [self turnBy:event.deltaX / 2];
}

- (void)keyDown:(NSEvent *)event
{
    if (event.keyCode == 123)
        [self turnBy:-5];
    else if (event.keyCode == 124)
        [self turnBy:5];
    else
        [super keyDown:event];
}

@end

// Until the event that it is made in is over. By then the host has it.
static void *kept(NSView *view) { return (void *)CFAutorelease(CFBridgingRetain(view)); }

// snippet: device
void *solid_new(const char *name, void (*on_turn)(void *data, double angle), void *data,
    void (*free_data)(void *data))
{
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    OwnSolid *solid = [[OwnSolid alloc] initWithFrame:NSZeroRect device:device];
    NSError *error = nil;
    solid.color = NSColor.blackColor;
    solid.onTurn = on_turn, solid.data = data, solid.freeData = free_data;
    if (device == nil || ![solid prepare:&error]) {
        // Such as in a virtual machine.
        NSString *text = error.localizedDescription ?: @"This Mac has no Metal.";
        return kept([NSTextField wrappingLabelWithString:text]);
    }
    solid.accessibilityElement = YES;
    solid.accessibilityRole = NSAccessibilityImageRole;
    solid.accessibilityLabel = @(name);
    [solid followWindows];
    [solid changePace];
    return kept(solid);
}
// end: device

// Nothing, if a text is there in its place.
static OwnSolid *own(void *solid)
{
    NSView *view = (__bridge NSView *)solid;
    return [view isKindOfClass:OwnSolid.class] ? (OwnSolid *)view : nil;
}

void solid_show(void *solid, double angle)
{
    own(solid).angle = angle;
    own(solid).needsDisplay = YES;
}

void solid_paint(void *solid, float red, float green, float blue)
{
    own(solid).color = [NSColor colorWithSRGBRed:red green:green blue:blue alpha:1];
    own(solid).needsDisplay = YES;
}

void solid_turn(void *solid, int is_on)
{
    own(solid).turns = is_on != 0;
    [own(solid) changePace];
}
