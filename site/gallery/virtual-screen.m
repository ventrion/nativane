// A screen with two pixels for a point, made the main one, for as long as this
// program runs: the runners of GitHub have one pixel for a point. These are
// private classes of Core Graphics, which the tests of nativane-appkit and of
// browsers use for the same.
#import <AppKit/AppKit.h>

@interface CGVirtualDisplayDescriptor : NSObject
@property(retain) NSString *name;
@property unsigned int maxPixelsWide, maxPixelsHigh, productID, vendorID, serialNum;
@property CGSize sizeInMillimeters;
@end

@interface CGVirtualDisplayMode : NSObject
- (instancetype)initWithWidth:(NSUInteger)width height:(NSUInteger)height refreshRate:(double)rate;
@end

@interface CGVirtualDisplaySettings : NSObject
@property unsigned int hiDPI;
@property(retain) NSArray *modes;
@end

@interface CGVirtualDisplay : NSObject
- (instancetype)initWithDescriptor:(CGVirtualDisplayDescriptor *)descriptor;
- (BOOL)applySettings:(CGVirtualDisplaySettings *)settings;
@property(readonly) CGDirectDisplayID displayID;
@end

int main(void) {
    @autoreleasepool {
        CGVirtualDisplayDescriptor *descriptor = [CGVirtualDisplayDescriptor new];
        [descriptor setValue:dispatch_get_main_queue() forKey:@"dispatchQueue"];
        descriptor.name = @"Nativane pictures";
        descriptor.maxPixelsWide = 2560;
        descriptor.maxPixelsHigh = 1600;
        descriptor.sizeInMillimeters = CGSizeMake(300, 190);
        descriptor.productID = descriptor.vendorID = descriptor.serialNum = 1;
        CGVirtualDisplay *screen = [[CGVirtualDisplay alloc] initWithDescriptor:descriptor];
        CGVirtualDisplaySettings *settings = [CGVirtualDisplaySettings new];
        settings.hiDPI = 1;
        settings.modes = @[ [[CGVirtualDisplayMode alloc] initWithWidth:1280 height:800 refreshRate:60] ];
        if (screen == nil || ![screen applySettings:settings]) {
            fprintf(stderr, "no virtual screen\n");
            return 1;
        }
        sleep(2);
        // The screen at (0, 0) is the main one; the others go beside it.
        CGDirectDisplayID real = CGMainDisplayID();
        CGDisplayConfigRef change;
        CGBeginDisplayConfiguration(&change);
        CGConfigureDisplayOrigin(change, screen.displayID, 0, 0);
        if (real != screen.displayID) CGConfigureDisplayOrigin(change, real, 1280, 0);
        CGError error = CGCompleteDisplayConfiguration(change, kCGConfigureForSession);
        fprintf(stderr, "virtual screen is main: %d (error %d)\n",
                CGMainDisplayID() == screen.displayID, error);
        CFRunLoopRun();
    }
    return 0;
}
