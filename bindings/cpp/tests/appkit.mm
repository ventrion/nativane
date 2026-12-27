// Views of AppKit in an interface: whose they are, and their errors. This is
// Objective-C++ with ARC.

#import <AppKit/AppKit.h>

#include <nativane.hpp>
#include <nativane/appkit.hpp>

#include <cstdio>
#include <cstdlib>
#include <optional>
#include <string>
#include <thread>
#include <vector>

#define CHECK(condition)                                                              \
    do {                                                                              \
        if (!(condition)) {                                                           \
            std::fprintf(stderr, "%s:%d: not true: %s\n", __FILE__, __LINE__, #condition); \
            std::exit(1);                                                             \
        }                                                                             \
    } while (false)

/// Brings the value of a slider into a state.
@interface Follower : NSObject
- (instancetype)initWithState:(nativane::state<double>)state;
- (void)moved:(NSSlider*)slider;
@end

@implementation Follower {
    std::optional<nativane::state<double>> _state;
}
- (instancetype)initWithState:(nativane::state<double>)state
{
    if ((self = [super init]) != nil)
        _state = state;
    return self;
}
- (void)moved:(NSSlider*)slider
{
    _state->set(slider.doubleValue);
}
@end

namespace {

void a_view_is_shown_and_let_go()
{
    __weak NSView* only_of_the_host = nil;
    NSSlider* slider = [NSSlider sliderWithValue:0 minValue:0 maxValue:10 target:nil action:nil];
    Follower* follower = nil;
    double value = 0;
    std::vector<std::string> errors;
    nativane::app app("org.example.Test");
    app.on_error([&](const nativane::error& error) { errors.emplace_back(error.what()); });
    int status = 1;
    @autoreleasepool {
        status = app.run([&](nativane::ui ui) {
            auto entered = ui.state(0.0);
            follower = [[Follower alloc] initWithState:entered];
            slider.target = follower;
            slider.action = @selector(moved:);
            NSView* first = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 80, 20)];
            only_of_the_host = first;
            auto host = ui.native_host().grow(1).content(first);
            auto unused = ui.native_host();
            ui.window().child(host);

            // Once the window is there, each in a turn of its own.
            ui.post([&, ui, host, unused, entered] {
                ui.post([&, ui, host, unused, entered] {
                    CHECK(only_of_the_host.window != nil);
                    host.content(slider);
                    CHECK(only_of_the_host.superview == nil && slider.window != nil);
                    slider.doubleValue = 4;
                    [slider sendAction:slider.action to:slider.target];
                    value = entered.get();
                    unused.content([[NSView alloc] init]).remove_content();
                    unused.destroy();
                    unused.content([[NSView alloc] init]);
                    // The host has it already.
                    ui.native_host().content(slider);
                    ui.quit();
                });
            });
        });
        // What it holds is of an application that is over.
        follower = nil;
    }
    CHECK(status == 0);
    CHECK(value == 4);
    CHECK(only_of_the_host == nil);
    CHECK(slider.superview == nil);
    CHECK(errors.size() == 2);
    CHECK(errors[0].find("native_host.content: the node was destroyed") != std::string::npos);
    CHECK(errors[1].find("native_host.content: ") != std::string::npos);
    CHECK(errors[1].find("it has a parent already") != std::string::npos);
}

void a_calendar_is_shown()
{
    const int status = nativane::app("dev.nativane.Reference").run([](nativane::ui ui) {
        // snippet: appkit
        // In a file with the ending .mm, with <AppKit/AppKit.h> and <nativane/appkit.hpp>.
        NSDatePicker* calendar = [[NSDatePicker alloc] init];
        calendar.datePickerStyle = NSDatePickerStyleClockAndCalendar;
        calendar.datePickerElements = NSDatePickerElementFlagYearMonthDay;
        auto host = ui.native_host().accessible_label("Calendar").content(calendar);
        // end: appkit
        ui.window().child(host);
        ui.post([=] { ui.quit(); });
    });
    CHECK(status == 0);
}

/// AppKit works on the first thread of the process only.
void an_application_on_another_thread_is_an_error()
{
    std::thread([] {
        nativane::run_error error;
        const int status = nativane::app("org.example.Test").run(
            [](nativane::ui ui) { ui.window(); }, error);
        CHECK(status != 0);
        CHECK(std::string(error.what()).find("main thread") != std::string::npos);
    }).join();
}

} // namespace

int main()
{
    a_view_is_shown_and_let_go();
    a_calendar_is_shown();
    an_application_on_another_thread_is_an_error();
}
