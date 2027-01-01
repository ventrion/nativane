// What an application draws with, written by hand on what is generated.
// nativane_canvas.hpp includes this at its end.
#ifndef NATIVANE_CANVAS_BY_HAND_HPP
#define NATIVANE_CANVAS_BY_HAND_HPP

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <functional>
#include <map>
#include <memory>
#include <optional>
#include <source_location>
#include <string>
#include <string_view>
#include <type_traits>
#include <utility>
#include <vector>

namespace nativane_canvas {

using nativane::rect;

struct point {
    double x = 0;
    double y = 0;
};

struct size {
    double width = 0;
    double height = 0;
};

class paint;
class pen;

namespace detail {
struct canvas_internals;
}

/// A colour by its role, which follows the look of the platform, light or dark, without
/// another drawing.
class color {
public:
    /// What is chosen or stands out.
    static const color accent;
    /// A text.
    static const color text;
    /// What steps back: a remark, or a bar that is not chosen.
    static const color muted;
    /// What is behind the canvas.
    static const color background;
    /// A thin line between things.
    static const color separator;

    /// One of your own, for a light and for a dark look, each as `0xRRGGBB`.
    static constexpr color own(std::uint32_t light, std::uint32_t dark)
    {
        return color(0, light, dark);
    }

    /// The colour, through which something is seen: 0 is nothing and 1 the whole colour.
    constexpr paint opacity(double opacity) const;

    friend constexpr bool operator==(const color&, const color&) = default;

private:
    friend class brush;
    constexpr color(double role, std::uint32_t light, std::uint32_t dark)
        : role_(role), light_(light), dark_(dark)
    {
    }

    /// Below 0, or 0 for one of the application.
    double role_;
    std::uint32_t light_;
    std::uint32_t dark_;
};

inline constexpr color color::accent{-1, 0, 0};
inline constexpr color color::text{-2, 0, 0};
inline constexpr color color::muted{-3, 0, 0};
inline constexpr color color::background{-4, 0, 0};
inline constexpr color color::separator{-5, 0, 0};

/// With what a shape is drawn: a `color`, or one with an `opacity`.
class paint {
public:
    constexpr paint(nativane_canvas::color of) : paint(of, 1) {}

private:
    friend class color;
    friend class brush;
    constexpr paint(nativane_canvas::color of, double opacity) : color_(of), opacity_(opacity) {}

    nativane_canvas::color color_;
    double opacity_;
};

constexpr paint color::opacity(double opacity) const { return paint(*this, opacity); }

namespace detail {

/// The largest place and size, on each side of 0, and the largest font, as the library has
/// them.
inline constexpr double most_place = 16777216;
inline constexpr double most_font = 8192;

inline std::string number_text(double number)
{
    char text[40];
    std::snprintf(text, sizeof text, "%.15g", number);
    // As C and most languages write it, whatever the language of the user is.
    std::string written = text;
    std::replace(written.begin(), written.end(), ',', '.');
    return written;
}

/// Each of these says why one cannot draw with it, or nothing.
inline std::string wrong_number(double number)
{
    return std::isfinite(number) ? "" : number_text(number) + " is no number to draw with";
}

template <class Numbers>
std::string wrong_place(const Numbers& numbers)
{
    for (const double number : numbers) {
        if (std::string why = wrong_number(number); !why.empty())
            return why;
        if (std::abs(number) > most_place)
            return number_text(number) + " is too large to draw with: a place or a size is at most "
                + number_text(most_place);
    }
    return "";
}

inline std::string wrong_font(double size)
{
    if (std::string why = wrong_number(size); !why.empty())
        return why;
    if (size >= 0 && size <= most_font)
        return "";
    std::string why = "a font cannot have the size " + number_text(size);
    return size < 0 ? why : why + ": it is at most " + number_text(most_font);
}

inline std::string wrong_text(std::string_view text)
{
    return nativane::detail::is_utf8(text)
        ? ""
        : "the text is not UTF-8: " + nativane::detail::escaped(text);
}

/// The values that glide, by their names.
class glides {
public:
    void begin(double now, bool is_animated)
    {
        ++drawing_;
        now_ = now;
        is_animated_ = is_animated;
        is_moving = false;
    }

    /// Nothing if this drawing has another value of this name already.
    std::optional<double> glide(std::string_view name, double value, double seconds)
    {
        auto found = all_.find(name);
        if (found == all_.end())
            found = all_.emplace(name, one{value, value, now_, value, 0}).first;
        one& glide = found->second;
        if (glide.to != value) {
            if (glide.drawing == drawing_)
                return std::nullopt;
            glide = {glide.shown, value, now_, glide.shown, 0};
        }
        glide.drawing = drawing_;
        const bool is_there = glide.shown == value || !is_animated_ || seconds <= 0
            || (now_ - glide.began) / seconds >= 1;
        if (is_there) {
            glide.shown = value;
        } else {
            is_moving = true;
            // In two steps, which no compiler makes one that is rounded once: the number is
            // the same in every language.
            const volatile double way
                = (value - glide.from) * std::max((now_ - glide.began) / seconds, 0.0);
            glide.shown = glide.from + way;
        }
        return glide.shown;
    }

    /// Forgets those that this drawing did not have.
    void end()
    {
        std::erase_if(all_, [this](const auto& all) { return all.second.drawing != drawing_; });
    }

    /// Whether one of them is on its way, so that another drawing is needed.
    bool is_moving = false;

private:
    struct one {
        double from;
        double to;
        double began;
        /// What was drawn last.
        double shown;
        /// The drawing that has asked for it last.
        std::uint64_t drawing;
    };
    std::map<std::string, one, std::less<>> all_{};
    std::uint64_t drawing_ = 0;
    double now_ = 0;
    bool is_animated_ = false;
};

} // namespace detail

/// Draws shapes with one paint. `pen::fill` and `pen::stroke` make it.
///
/// A shape that is less than nothing wide or high shows nothing, as it comes of itself in a
/// small window.
class brush {
    using where_t = std::source_location;

public:
    /// A rectangle.
    void rect(const nativane_canvas::rect& frame, where_t where = where_t::current()) const;

    /// A rectangle with round corners, whose radius is at most half of the shorter side.
    void round_rect(const nativane_canvas::rect& frame, double radius,
        where_t where = where_t::current()) const;

    /// A circle around a point.
    void circle(double x, double y, double radius, where_t where = where_t::current()) const;

    /// Lines from point to point, with round joints: `polyline({{0, 0}, {8, 4}})`. Filled,
    /// it is a `polygon`.
    void polyline(const std::vector<point>& points, where_t where = where_t::current()) const;

    /// Lines from point to point and back to the first, with round joints.
    void polygon(const std::vector<point>& points, where_t where = where_t::current()) const;

    /// A text, whose upper left corner is there. Its size is that of `pen::text_size`.
    void text(double x, double y, std::string_view text, where_t where = where_t::current()) const;

private:
    friend class pen;
    brush(nativane_canvas::pen& by, const paint& with, double line)
        : pen_(&by), paint_(with), line_(line), of_(drawing_of(by))
    {
    }

    /// The number of the drawing that the pen is at.
    static std::uint64_t drawing_of(const nativane_canvas::pen& by);

    /// Adds a shape, unless something is wrong with it, and `why` says what already.
    template <class Numbers, class Add>
    void shape(const char* method, const Numbers& numbers, std::string why, where_t where,
        Add add) const;

    nativane_canvas::pen* pen_;
    paint paint_;
    /// The width of the line, or below 0 to fill.
    double line_;
    /// The drawing that the brush is for.
    std::uint64_t of_;
};

/// Draws on a canvas, each shape on top of those before it. All places and sizes are in
/// logical pixels, from the upper left corner of the canvas. What lies beyond its edge is not
/// seen.
///
/// A `pen&` and a brush are only for the call of `draw` that has got them: what is kept of
/// them must not be used later. A brush that is kept does nothing in a later drawing, but it
/// must not outlive the canvas.
///
/// A number that is infinite or none is an error, which names the line, and the drawing
/// before stays. So it is with a place or a size of more than 16777216 on either side of 0,
/// a font of more than 8192, and a text that is not UTF-8.
class pen {
    using where_t = std::source_location;

public:
    pen(const pen&) = delete;
    pen& operator=(const pen&) = delete;

    /// The width of the canvas.
    double width() const { return width_; }

    /// The height of the canvas.
    double height() const { return height_; }

    /// Fills the next shape: `pen.fill(color::accent).rect(bar)`.
    brush fill(const paint& with) { return brush(*this, with, -1); }

    /// Draws the outline of the next shape, with a line of this width. Half of it is on each
    /// side of the edge.
    brush stroke(const paint& with, double width)
    {
        // Below 0 is what fills. A line that is less than nothing wide is none.
        return brush(*this, with, width < 0 ? 0 : width);
    }

    /// The size of the font of the texts that follow. At first it is that of a label, to which
    /// 0 returns.
    void text_size(double size, where_t where = where_t::current())
    {
        if (!refuses("text_size", detail::wrong_font(size), where))
            text_size_ = size;
    }

    /// The size that this text has.
    nativane_canvas::size measure(std::string_view text, where_t where = where_t::current());

    /// Makes a place in the drawing a part that the user can choose, with a click, the arrow
    /// keys or a screen reader, as an option of a radio group. The name is the value of the
    /// canvas then, and `text` is what people hear of the part.
    ///
    /// Returns whether it is the chosen one. It shows nothing by itself, but the ring of the
    /// focus.
    bool part(std::string_view name, std::string_view text, const rect& frame,
        where_t where = where_t::current());

    /// `value`, or a number on the way there: when a value of this name is another one than
    /// in the drawing before, it goes there evenly within so many seconds. It ends at the
    /// value exactly.
    ///
    /// The first value of a name is there at once, and so is each while nobody can see the
    /// canvas or the user has switched animations off.
    double glide(std::string_view name, double value, double seconds,
        where_t where = where_t::current())
    {
        std::string why = detail::wrong_number(value);
        if (why.empty())
            why = detail::wrong_number(seconds);
        if (why.empty())
            why = detail::wrong_text(name);
        if (refuses("glide", std::move(why), where))
            return value;
        if (const std::optional<double> now = glides_.glide(name, value, seconds))
            return *now;
        refuses("glide", "the name \"" + std::string(name) + "\" has two values in this drawing",
            where);
        return value;
    }

private:
    friend class brush;
    friend struct detail::canvas_internals;

    pen(const detail::canvas& node, where_t made) : node_(node), made_(made) {}

    /// The first call that was wrong.
    struct mistake {
        const char* method;
        where_t where;
        std::string why;
    };

    /// Keeps why a call cannot be done, if there is a reason. Whether there is one.
    bool refuses(const char* method, std::string why, where_t where)
    {
        if (why.empty())
            return false;
        if (!wrong_)
            wrong_ = mistake{method, where, std::move(why)};
        return true;
    }

    detail::canvas node_;
    /// The call that has made the canvas.
    where_t made_;
    double width_ = 0;
    double height_ = 0;
    double text_size_ = 0;
    /// Counts when a call of `draw` begins and when it ends.
    std::uint64_t drawing_no_ = 0;
    detail::canvas_drawing drawing_{};
    detail::glides glides_{};
    std::optional<mistake> wrong_{};
};

namespace detail {

/// What the pen needs of a canvas, and an application does not see.
struct canvas_internals {
    static bool is_there(const canvas& node) { return node.given_size().has_value(); }

    static bool is_chosen(const pen& by, std::string_view name)
    {
        return is_there(by.node_) && by.node_.is_chosen(name, by.made_);
    }

    static size measure(const pen& by, std::string_view text)
    {
        if (!is_there(by.node_))
            return {};
        const auto [width, height] = by.node_.measure(text, by.text_size_, by.made_);
        return {width, height};
    }

    /// Draws, if there is a reason to.
    template <class T, class F>
    static void show(pen& with, nativane::computed<T>& value, F& draw)
    {
        const canvas& node = with.node_;
        auto [width, height, time, is_animated, is_outdated] = node.view(with.made_);
        if (!is_outdated && !with.glides_.is_moving && !value.is_outdated())
            return;
        if (width <= 0 || height <= 0) {
            // The platform may not have laid it out yet, but the parts are asked for: the
            // layout of Nativane is done by then.
            const auto given = node.given_size().value_or(std::array<double, 2>{});
            width = given[0];
            height = given[1];
        }
        if (width <= 0 || height <= 0)
            return;
        with.width_ = width;
        with.height_ = height;
        with.text_size_ = 0;
        with.drawing_ = {};
        with.wrong_.reset();
        with.glides_.begin(time, is_animated);
        ++with.drawing_no_;
        // Whether there was an exception that is not told, as a call of the pen was wrong
        // before it.
        bool has_thrown = false;
        const bool is_done = value.run([&](const T& now) {
#if defined(__cpp_exceptions) || defined(_CPPUNWIND)
            try {
                draw(with, now);
            } catch (...) {
                // Only the first error is told, and that of the pen was before this one.
                if (!with.wrong_)
                    throw;
                has_thrown = true;
            }
#else
            draw(with, now);
#endif
        });
        ++with.drawing_no_;
        if (!is_there(node)) {
            // Only the first error is told.
            if (const auto wrong = std::exchange(with.wrong_, std::nullopt); wrong && has_thrown)
                value.complain("pen", wrong->method, wrong->where, wrong->why);
            else if (is_done)
                value.complain(
                    "canvas", "draw", with.made_, "the drawing has destroyed its canvas");
            return;
        }
        with.glides_.end();
        if (!is_done || with.wrong_) {
            // The drawing before stays, until there is another reason to draw.
            with.glides_.is_moving = false;
            node.tried(width, height, with.made_);
            if (const auto wrong = std::exchange(with.wrong_, std::nullopt))
                value.complain("pen", wrong->method, wrong->where, wrong->why);
            return;
        }
        node.draw(with.drawing_, with.made_);
        if (with.glides_.is_moving)
            node.animate(with.made_);
    }

    template <class T, class F>
    static canvas make(
        const nativane::ui& ui, const nativane::signal<T>& value, F draw, std::source_location where)
    {
        struct picture {
            picture(const canvas& node, const nativane::signal<T>& of, F function,
                std::source_location made)
                : with(node, made), value("canvas", "draw", of, made), draw(std::move(function))
            {
            }
            void show()
            {
                // Never within itself, as nothing runs while something is only computed.
                if (is_drawing)
                    return;
                is_drawing = true;
                canvas_internals::show(with, value, draw);
                is_drawing = false;
            }
            pen with;
            nativane::computed<T> value;
            F draw;
            bool is_drawing = false;
        };
        const canvas node(ui, where);
        const auto shared = std::make_shared<picture>(node, value, std::move(draw), where);
        node.on_frame([shared] { shared->show(); }, where);
        node.follow(value, [shared](const T&) { shared->show(); }, where);
        return node;
    }
};

} // namespace detail

inline std::uint64_t brush::drawing_of(const nativane_canvas::pen& by)
{
    return by.drawing_no_;
}

inline size pen::measure(std::string_view text, where_t where)
{
    if (refuses("measure", detail::wrong_text(text), where))
        return {};
    return detail::canvas_internals::measure(*this, text);
}

inline bool pen::part(
    std::string_view name, std::string_view text, const rect& frame, where_t where)
{
    const std::array<double, 4> numbers{frame.x, frame.y, frame.width, frame.height};
    std::string why = detail::wrong_place(numbers);
    if (why.empty())
        why = detail::wrong_text(name);
    if (why.empty())
        why = detail::wrong_text(text);
    if (refuses("part", std::move(why), where))
        return false;
    drawing_.part(name, text, numbers);
    return detail::canvas_internals::is_chosen(*this, name);
}

template <class Numbers, class Add>
void brush::shape(
    const char* method, const Numbers& numbers, std::string why, where_t where, Add add) const
{
    // What is kept from another drawing does nothing.
    if (of_ != pen_->drawing_no_)
        return;
    const color& of = paint_.color_;
    if (why.empty())
        why = detail::wrong_place(numbers);
    if (why.empty())
        why = detail::wrong_number(paint_.opacity_);
    if (why.empty())
        why = detail::wrong_place(std::array{line_});
    for (const std::uint32_t one : {of.light_, of.dark_}) {
        if (why.empty() && one > 0xFFFFFF) {
            char text[80];
            std::snprintf(text, sizeof text, "0x%lx is no colour of the form 0xRRGGBB",
                static_cast<unsigned long>(one));
            why = text;
        }
    }
    if (pen_->refuses(method, std::move(why), where))
        return;
    const auto code = [&](std::uint32_t own) { return of.role_ < 0 ? of.role_ : own * 256.0 + 255; };
    add(pen_->drawing_, std::array{code(of.light_), code(of.dark_)}, paint_.opacity_, line_);
}

inline void brush::rect(const nativane_canvas::rect& frame, where_t where) const
{
    const std::array<double, 4> numbers{frame.x, frame.y, frame.width, frame.height};
    shape("rect", numbers, "", where, [&](auto& drawing, auto color, double opacity, double line) {
        drawing.rect(color, opacity, line, numbers);
    });
}

inline void brush::round_rect(
    const nativane_canvas::rect& frame, double radius, where_t where) const
{
    const std::array<double, 4> of{frame.x, frame.y, frame.width, frame.height};
    const std::array<double, 5> numbers{of[0], of[1], of[2], of[3], radius};
    shape("round_rect", numbers, "", where,
        [&](auto& drawing, auto color, double opacity, double line) {
            drawing.round_rect(color, opacity, line, of, radius);
        });
}

inline void brush::circle(double x, double y, double radius, where_t where) const
{
    shape("circle", std::array{x, y, radius}, "", where,
        [&](auto& drawing, auto color, double opacity, double line) {
            drawing.circle(color, opacity, line, {x, y}, radius);
        });
}

namespace detail {

/// The points one after the other, and each as the drawing takes it.
struct places {
    explicit places(const std::vector<point>& points)
    {
        for (const point& one : points) {
            numbers.insert(numbers.end(), {one.x, one.y});
            pairs.push_back({one.x, one.y});
        }
    }
    std::vector<double> numbers{};
    std::vector<std::array<double, 2>> pairs{};
};

} // namespace detail

inline void brush::polyline(const std::vector<point>& points, where_t where) const
{
    const detail::places of(points);
    shape("polyline", of.numbers, "", where,
        [&](auto& drawing, auto color, double opacity, double line) {
            drawing.polyline(color, opacity, line, of.pairs);
        });
}

inline void brush::polygon(const std::vector<point>& points, where_t where) const
{
    const detail::places of(points);
    shape("polygon", of.numbers, "", where,
        [&](auto& drawing, auto color, double opacity, double line) {
            drawing.polygon(color, opacity, line, of.pairs);
        });
}

inline void brush::text(double x, double y, std::string_view text, where_t where) const
{
    shape("text", std::array{x, y}, detail::wrong_text(text), where,
        [&](auto& drawing, auto color, double opacity, double line) {
            drawing.text(color, opacity, line, {x, y}, pen_->text_size_, text);
        });
}

/// Makes a canvas, which shows what `draw` draws of the value of a state or a signal: a
/// function that takes a `pen&` and the value, and returns nothing.
///
/// `draw` runs when the value has changed, the size, or which part is chosen, and with each
/// picture while a `pen::glide` is on its way: right before the picture that shows it, so it
/// only draws and does not wait for anything. It begins with an empty drawing each time. What
/// holds for the function of `signal::map` holds for it: it changes no state and reads no
/// other one, so `combine` several. Nor does it destroy the canvas. An exception in it is an
/// error of the drawing.
///
/// A canvas has no size by itself, so give it one, or let it `grow`.
///
///     auto level = ui.state(0.3);
///     auto gauge = canvas(ui, level, [](pen& pen, double level) {
///         const double middle = pen.width() / 2, radius = pen.height() / 2;
///         pen.fill(color::separator).circle(middle, radius, radius);
///         pen.fill(color::accent).circle(middle, radius, radius * level);
///     });
///     ui.window().child(gauge.width(80).height(80));
template <class T, class F>
    requires nativane::detail::handler_of<F, pen&, const T&>
[[nodiscard]] detail::canvas canvas(const nativane::ui& ui, const nativane::signal<T>& value,
    F&& draw, std::source_location where = std::source_location::current())
{
    return detail::canvas_internals::make<T, std::decay_t<F>>(
        ui, value, std::forward<F>(draw), where);
}

} // namespace nativane_canvas

#endif
