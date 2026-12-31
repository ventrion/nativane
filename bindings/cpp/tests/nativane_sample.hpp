// The binding for C++ of the extension `nativane-sample`, as the generator will write it.
#ifndef NATIVANE_SAMPLE_HPP
#define NATIVANE_SAMPLE_HPP

#include <nativane.hpp>
#ifdef SAMPLE_GTK
#include <nativane/gtk.hpp>
#endif
#include <nativane/extension.hpp>

#include <string_view>

#include "nativane_sample.h"

namespace nativane_sample {

namespace detail {

struct stepper_library {
    static constexpr auto version = &nativane_sample_version;
    static constexpr std::uint32_t needs = NATIVANE_SAMPLE_VERSION;
    static constexpr auto last_error = &nativane_sample_last_error;
    static constexpr auto make = &nativane_sample_stepper_new;
    static constexpr auto widget = &nativane_sample_stepper_widget;
    static constexpr auto free = &nativane_sample_stepper_free;
#ifdef SAMPLE_GTK
    static constexpr auto show = &nativane::show_widget<>;
#else
    // The stand-in has no widget.
    static nva_status show(nva_node, void*) { return NVA_OK; }
#endif
};

} // namespace detail

/// How the number looks.
enum class tone : std::int32_t { plain, strong };

inline const char* name_of(tone of)
{
    switch (of) {
    case tone::plain:
        return "plain";
    case tone::strong:
        return "strong";
    }
    return nullptr;
}

/// A number that the user changes with two buttons.
class stepper : public nativane::extension<stepper, detail::stepper_library> {
public:
    static constexpr const char* kind_name = "stepper";
    static constexpr const char* described_name = "Stepper";

    explicit stepper(const nativane::ui& ui,
        std::source_location where = std::source_location::current())
        : extension(ui, where)
    {
        value("amount", &nativane_sample_stepper_enter);
        edits<double>("amount", "on_change", &nativane_sample_stepper_on_change);
        edits<bool>("wraps", "on_wraps_change", &nativane_sample_stepper_on_wraps_change);
        edits<std::string>("unit", "on_unit_change", &nativane_sample_stepper_on_unit_change);
        edits<nativane_sample::tone>("tone", "on_tone_change", &nativane_sample_stepper_on_tone_change);
        parts(&nativane_sample_stepper_parts, &nativane_sample_stepper_click_part);
    }

    /// The number.
    stepper amount(const nativane::property<double>& amount,
        std::source_location where = std::source_location::current()) const
    {
        return set("amount", amount, &nativane_sample_stepper_set_amount, where);
    }

    /// The user has changed the number.
    template <class F>
        requires nativane::detail::handler_of<F, double>
    stepper on_change(
        F&& handler, std::source_location where = std::source_location::current()) const
    {
        return on<double>("on_change", std::forward<F>(handler),
            &nativane_sample_stepper_on_change, where);
    }

    /// Whether it goes on from the other end.
    stepper wraps(const nativane::property<bool>& wraps,
        std::source_location where = std::source_location::current()) const
    {
        return set("wraps", wraps, &nativane_sample_stepper_set_wraps, where);
    }

    template <class F>
        requires nativane::detail::handler_of<F, bool>
    stepper on_wraps_change(
        F&& handler, std::source_location where = std::source_location::current()) const
    {
        return on<bool>("on_wraps_change", std::forward<F>(handler),
            &nativane_sample_stepper_on_wraps_change, where);
    }

    stepper wrap(bool wraps, std::source_location where = std::source_location::current()) const
    {
        return call("wrap", &nativane_sample_stepper_wrap, where, wraps ? 1 : 0);
    }

    /// What stands behind the number.
    stepper unit(const nativane::property<std::string>& unit,
        std::source_location where = std::source_location::current()) const
    {
        return set("unit", unit, &nativane_sample_stepper_set_unit, where);
    }

    template <class F>
        requires nativane::detail::handler_of<F, const std::string&>
    stepper on_unit_change(
        F&& handler, std::source_location where = std::source_location::current()) const
    {
        return on<std::string>("on_unit_change", std::forward<F>(handler),
            &nativane_sample_stepper_on_unit_change, where);
    }

    stepper rename(std::string_view unit,
        std::source_location where = std::source_location::current()) const
    {
        return call("rename", &nativane_sample_stepper_rename, where, unit.data(), unit.size());
    }

    stepper tone(const nativane::property<nativane_sample::tone>& tone,
        std::source_location where = std::source_location::current()) const
    {
        return set("tone", tone, &nativane_sample_stepper_set_tone, where);
    }

    template <class F>
        requires nativane::detail::handler_of<F, nativane_sample::tone>
    stepper on_tone_change(
        F&& handler, std::source_location where = std::source_location::current()) const
    {
        return on<nativane_sample::tone>("on_tone_change", std::forward<F>(handler),
            &nativane_sample_stepper_on_tone_change, where);
    }

    stepper paint(nativane_sample::tone tone,
        std::source_location where = std::source_location::current()) const
    {
        return call("paint", &nativane_sample_stepper_paint, where,
            static_cast<std::int32_t>(tone));
    }

    /// Goes back to the number that it began with.
    stepper reset(std::source_location where = std::source_location::current()) const
    {
        return call("reset", &nativane_sample_stepper_reset, where);
    }
};

} // namespace nativane_sample

#endif
