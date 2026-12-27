#include <nativane.hpp>
#include <nativane/gtk.hpp>

int main()
{
    return nativane::app("dev.nativane.Content").run([](nativane::ui ui) {
        ui.window().child(ui.native_host().grow(1).content(gtk_drawing_area_new()));
    });
}
