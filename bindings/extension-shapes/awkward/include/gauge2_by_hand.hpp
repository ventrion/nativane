// What uses the functions that an application does not see.
#ifndef GAUGE2_BY_HAND_HPP
#define GAUGE2_BY_HAND_HPP

#include <string_view>

namespace gauge2 {
namespace detail {

struct inner_picture_internals {
    static inner_picture make(const nativane::ui& ui, std::source_location where)
    {
        const inner_picture picture(ui, where);
        inner_picture_drawing drawing;
        const auto [width, is_cut_off] = picture.size_of_text("a");
        drawing
            .numbers({{width, 1}, {2, 3}}, "a", platform::flag, is_cut_off, {0, 0, 1, 1}, {-1, -1},
                {0, 0})
            .text("b")
            .nothing_at_all();
        return picture.draw(drawing).ask_for_more().on_drawing_wanted([] {});
    }
};

struct half_seen_internals {
    static void fill(const half_seen& seen)
    {
        half_seen_drawing drawing;
        seen.draw(drawing.text(std::get<1>(seen.size_of_text("a")) ? "a" : "b"));
    }
};

} // namespace detail

inline detail::inner_picture inner_picture(const nativane::ui& ui,
    std::source_location where = std::source_location::current())
{
    return detail::inner_picture_internals::make(ui, where);
}

} // namespace gauge2

#endif
