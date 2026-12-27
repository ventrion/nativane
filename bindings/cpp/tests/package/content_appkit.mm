#import <AppKit/AppKit.h>

#include <nativane.hpp>
#include <nativane/appkit.hpp>

int main()
{
    return nativane::app("dev.nativane.Content").run([](nativane::ui ui) {
        ui.window().child(ui.native_host().grow(1).content([[NSDatePicker alloc] init]));
    });
}
