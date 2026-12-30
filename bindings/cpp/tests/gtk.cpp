// Widgets of GTK in an interface: who owns them, and their errors.

#include <nativane.hpp>
#include <nativane/gtk.hpp>

#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

namespace {

#define CHECK(condition)                                                              \
    do {                                                                              \
        if (!(condition)) {                                                           \
            std::fprintf(stderr, "%s:%d: not true: %s\n", __FILE__, __LINE__, #condition); \
            std::exit(1);                                                             \
        }                                                                             \
    } while (false)

/// A widget that sets it to null when it is finalized.
GtkWidget* watched(GtkWidget*& widget)
{
    widget = gtk_drawing_area_new();
    g_object_add_weak_pointer(G_OBJECT(widget), reinterpret_cast<gpointer*>(&widget));
    return widget;
}

} // namespace

int main()
{
    GtkWidget* first = nullptr;
    GtkWidget* second = nullptr;
    GtkWidget* kept = nullptr;
    GtkWidget* refused = nullptr;
    std::vector<std::string> errors;
    nativane::app app("org.example.Test");
    app.on_error([&](const nativane::error& error) { errors.emplace_back(error.what()); });
    const int status = app.run([&](nativane::ui ui) {
        auto host = ui.native_host().grow(1).content(watched(first));
        host.content(watched(second));
        // Nobody else owns it.
        CHECK(first == nullptr && second != nullptr);
        auto column = ui.column().child(host);
        ui.window().child(column);

        auto unused = ui.native_host();
        g_object_ref_sink(watched(kept));
        unused.content(kept).remove_content();
        CHECK(kept != nullptr);
        unused.destroy();

        // Before the widget is there, and after a change from elsewhere.
        auto level = ui.state(3.0);
        auto slides = ui.native_host();
        GtkWidget* const scale = gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, 0, 10, 1);
        slides.follow(level, [scale](double value) { gtk_range_set_value(GTK_RANGE(scale), value); });
        column.child(slides.content(scale));
        ui.post([=] {
            // What was posted while the interface was built may come before it.
            ui.post([=] {
                CHECK(gtk_range_get_value(GTK_RANGE(scale)) == 3);
                level.set(7);
                ui.post([=] {
                    CHECK(gtk_range_get_value(GTK_RANGE(scale)) == 7);
                    ui.quit();
                });
            });
        });
        ui.post([&, unused] {
            unused.content(watched(refused));
            CHECK(g_object_is_floating(refused));
            g_object_unref(g_object_ref_sink(refused));
            CHECK(refused == nullptr);
        });
    });
    CHECK(status == 0);
    CHECK(second == nullptr);
    CHECK(kept != nullptr);
    g_object_unref(kept);
    CHECK(kept == nullptr);
    CHECK(errors.size() == 1);
    CHECK(errors[0].find("native_host.content: the node was destroyed") != std::string::npos);
}
