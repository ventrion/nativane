#include <nativane.hpp>
#include <nativane/win32.hpp>

int main()
{
    return nativane::app("dev.nativane.Content").run([](nativane::ui ui) {
        ui.window().child(ui.native_host().content(
            nativane::win32::control(ui, "SysMonthCal32", "", 0, 230, 165)));
    });
}
