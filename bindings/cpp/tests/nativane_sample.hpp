// The binding for C++ of the extension `nativane-sample`, as the generator will write it.
#ifndef NATIVANE_SAMPLE_HPP
#define NATIVANE_SAMPLE_HPP

#include <nativane.hpp>
#ifdef SAMPLE_GTK
#include <nativane/gtk.hpp>
#endif
#include <nativane/extension.hpp>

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

/// A number that the user changes with two buttons.
class stepper : public nativane::extension<stepper, detail::stepper_library> {
public:
    static constexpr const char* kind_name = "stepper";

    explicit stepper(const nativane::ui& ui,
        std::source_location where = std::source_location::current())
        : extension(ui, where)
    {
        value("amount", &nativane_sample_stepper_enter);
        edits<double>("amount", "on_change", &nativane_sample_stepper_on_change);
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

    /// Goes back to the number that it began with.
    stepper reset(std::source_location where = std::source_location::current()) const
    {
        return call("reset", &nativane_sample_stepper_reset, where);
    }
};

} // namespace nativane_sample

#endif
