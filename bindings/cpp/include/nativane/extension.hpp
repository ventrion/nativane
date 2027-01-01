// What the binding of an extension is made with: a library of its own in C that makes a
// widget, whose handle is a type of its own and is used like those of Nativane.
//
// `nativane-bindgen` writes such a binding from the description of the extension, so an
// application needs nothing of this header. It looks like this, for the functions in
// acme_gauge.h:
//
//     struct gauge_library {
//         static constexpr auto version = &acme_gauge_version;
//         static constexpr std::uint32_t needs = ACME_GAUGE_VERSION;
//         static constexpr auto last_error = &acme_gauge_last_error;
//         static constexpr auto make = &acme_gauge_gauge_new;
//         static constexpr auto widget = &acme_gauge_gauge_widget;
//         static constexpr auto free = &acme_gauge_gauge_free;
//         // NULL without the header of a platform.
//         static constexpr nva_status (*show)(nva_node, void*) = &nativane::show_widget<>;
//     };
//
//     class gauge : public nativane::extension<gauge, gauge_library> {
//     public:
//         static constexpr const char* kind_name = "gauge";
//         static constexpr const char* described_name = "Gauge";
//
//         explicit gauge(const nativane::ui& ui,
//             std::source_location where = std::source_location::current())
//             : extension(ui, where)
//         {
//         }
//
//         gauge level(const nativane::property<double>& level,
//             std::source_location where = std::source_location::current()) const
//         {
//             return set("level", level, &acme_gauge_gauge_set_level, where);
//         }
//     };
//
// `on` is for an event, `hear` for one that only the package hears, `call` for a call, and `value`, `edits` and `parts` in the
// constructor are for what agents do and for events that tell of a property.
#ifndef NATIVANE_EXTENSION_HPP
#define NATIVANE_EXTENSION_HPP

#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <type_traits>
#include <utility>
#include <vector>

#include "../nativane.hpp"

namespace nativane {

/// For an event without a value.
struct nothing {};

/// Shows the widget of an instance in its host. For the platform whose header is there:
/// <nativane/gtk.hpp>, <nativane/win32.hpp> or <nativane/appkit.hpp>.
template <class Platform = detail::include_the_header_of_the_platform>
nva_status show_widget(nva_node host, void* widget)
{
    return Platform::set_content(host, Platform::of(widget));
}

namespace detail {

/// How a value of type T goes to the library of an extension and comes from it: `put` calls
/// a function that takes it, and `told` is the one that the library calls.
template <class T>
struct foreign;

template <>
struct foreign<double> {
    using told = void (*)(void*, double);

    template <class I>
    static std::int32_t put(std::int32_t (*to)(I*, double), I* instance, double value)
    {
        return to(instance, value);
    }
    /// As C and most languages write it, whatever the language of the user is.
    static std::string text(double value)
    {
        char digits[40];
        for (int precision = 15; precision <= 17; ++precision) {
            std::snprintf(digits, sizeof digits, "%.*g", precision, value);
            if (std::strtod(digits, nullptr) == value)
                break;
        }
        std::string text = digits;
        std::replace(text.begin(), text.end(), ',', '.');
        return text;
    }
};

template <>
struct foreign<bool> {
    using told = void (*)(void*, std::int32_t);

    template <class I>
    static std::int32_t put(std::int32_t (*to)(I*, std::int32_t), I* instance, bool value)
    {
        return to(instance, value ? 1 : 0);
    }
    static std::string text(bool value) { return value ? "true" : "false"; }
};

/// The generated code has a function `name_of` for each enum, which returns the name in the
/// description, and null for a value that the enum does not have.
template <class T>
    requires std::is_enum_v<T>
struct foreign<T> {
    using told = void (*)(void*, std::int32_t);

    template <class I>
    static std::int32_t put(std::int32_t (*to)(I*, std::int32_t), I* instance, T value)
    {
        return to(instance, static_cast<std::int32_t>(value));
    }
    /// The number of a value that the binding does not know, which a newer library may
    /// tell of.
    static std::string text(T value)
    {
        const char* const name = name_of(value);
        return name != nullptr ? name : std::to_string(static_cast<std::int32_t>(value));
    }
};

template <>
struct foreign<std::string> {
    using told = void (*)(void*, const char*, std::size_t);

    template <class I>
    static std::int32_t put(std::int32_t (*to)(I*, const char*, std::size_t), I* instance,
        const std::string& value)
    {
        return to(instance, value.data(), value.size());
    }
    static std::string text(const std::string& value) { return value; }
};

template <>
struct foreign<nothing> {
    using told = void (*)(void*);
};

/// The status of a library whose widget has understood a value and keeps what it shows.
inline constexpr std::int32_t kept_status = 1;

/// What is known of a property.
struct tracked {
    const char* name;
    /// How many events wait that tell of a change of it.
    int queued = 0;
    /// What the last event said that the widget has, until it is given something else. Of
    /// the type of the property.
    std::shared_ptr<const void> has{};
    /// The effect with which it follows a signal, what that does, and the effect that did it
    /// once more after the last event.
    nva_effect follows = 0;
    std::function<void()> show{};
    nva_effect again = 0;
    /// Gives a value that waits for the last event.
    std::function<void()> waits{};
    /// Whether the handler of such an event runs.
    bool is_handled = false;
};

/// The handler of an event. The library is given a function once, with this.
struct slot_base {
    explicit slot_base(const char* method) : name(method) {}
    slot_base(const slot_base&) = delete;
    slot_base& operator=(const slot_base&) = delete;
    virtual ~slot_base() = default;

    const char* const name;
    /// The property that the event tells of, or null.
    tracked* property = nullptr;
};

template <class T>
struct handler_base {
    virtual ~handler_base() = default;
    virtual void run(const T& value) noexcept = 0;
    /// The call that has set it.
    virtual const call& from() const noexcept = 0;
};

template <class T, class F>
struct handler_with final : handler_base<T> {
    handler_with(const call& given, F with) : handler{given, std::move(with)} {}
    void run(const T& value) noexcept override
    {
        guard(handler.from, [&] {
            if constexpr (std::is_same_v<T, nothing>)
                handler.function();
            else
                handler.function(value);
        });
    }
    const call& from() const noexcept override { return handler.from; }
    kept<F> handler;
};

/// The function of an internal event. It only computes, and the library of the extension
/// has called it, not that of Nativane, which so has no part in what it throws.
template <class T, class F>
struct computing_with final : handler_base<T> {
    computing_with(nva_app in, const call& given, F with)
        : app(in), handler{given, std::move(with)}
    {
    }
    void run([[maybe_unused]] const T& value) noexcept override
    {
        const computing now(app);
        attempt(app, handler.from, [&] {
            if constexpr (std::is_same_v<T, nothing>)
                handler.function();
            else
                handler.function(value);
        });
    }
    const call& from() const noexcept override { return handler.from; }
    const nva_app app;
    kept<F> handler;
};

/// Has a function run in the next turn and then whenever a signal changes. 0 if that
/// fails, which is reported.
template <class F>
nva_effect make_effect(nva_node node, nva_signal signal, const call& from, F run)
{
    const nva_effect made = nva_effect_new(node, &signal, signal == 0 ? 0 : 1, &run_task<F>,
        new kept<F>{from, std::move(run)}, &release<kept<F>>);
    if (made == 0)
        report(nva_last_error(), from);
    return made;
}

/// The instances whose nodes have ended within an internal event.
inline thread_local std::vector<std::shared_ptr<const void>> ended_instances;
/// Whether one of them waits for a turn to be found for its end.
inline thread_local bool is_ending_later = false;

/// Frees these instances. Nobody looks at the list while their libraries end them.
inline void free_ended_instances() noexcept
{
    const auto all = std::exchange(ended_instances, {});
}

/// The same with a turn, or if that never comes, with the end of the application.
inline void release_ended_instances(void*) noexcept
{
    // At once if the application has ended, which is too early. Then the next extension
    // that is made on this thread frees them, or the end of the thread.
    if (!is_ending_later)
        free_ended_instances();
}

/// Keeps an instance while the library has called an internal event, whatever ends its node
/// meanwhile: the library goes on with it after that.
struct kept_instance {
    kept_instance(nva_app in, std::shared_ptr<const void> one) : app(in), held(std::move(one)) {}
    kept_instance(const kept_instance&) = delete;
    kept_instance& operator=(const kept_instance&) = delete;
    /// The function returns to the library next, so the instance is freed later, if this is
    /// the last one that has it.
    ~kept_instance()
    {
        if (held.use_count() != 1)
            return;
        ended_instances.push_back(std::move(held));
        is_ending_later = true;
        nva_app_post(app, [](void*) {}, nullptr, &release_ended_instances);
        is_ending_later = false;
    }

    const nva_app app;
    std::shared_ptr<const void> held;
};

/// An instance of the library, with what the binding keeps for it. An effect of the node
/// owns it.
template <class Library>
struct instance_of : std::enable_shared_from_this<instance_of<Library>> {
    using instance = std::remove_pointer_t<decltype(Library::make())>;

    instance_of(nva_app of, nva_node in, const call& by, instance* made)
        : app(of), node(in), from(by), widget(made)
    {
    }
    instance_of(const instance_of&) = delete;
    instance_of& operator=(const instance_of&) = delete;
    /// What the library was given lives until this has returned.
    ~instance_of() { Library::free(widget); }

    tracked& property(const char* name)
    {
        for (const auto& one : properties)
            if (std::strcmp(one->name, name) == 0)
                return *one;
        properties.push_back(std::make_unique<tracked>(tracked{name}));
        return *properties.back();
    }

    bool is_value(const tracked& property) const
    {
        return shown_value != nullptr && std::strcmp(shown_value, property.name) == 0;
    }

    /// Reports the error of a call of the library, if it is one.
    bool succeeds(std::int32_t status, const call& of) const
    {
        if (status >= 0)
            return true;
        complain(app, of, Library::last_error());
        return false;
    }

    void tell_value(const std::string& text) const
    {
        check(nva_native_host_set_value(node, text.data(), text.size()), from);
    }

    template <class T, class Set>
    bool set(tracked& property, const T& to, Set setter, const call& of)
    {
        // The widget has something newer, and the last event of it compares.
        if (property.queued > 0)
            return true;
        if (property.has != nullptr && *static_cast<const T*>(property.has.get()) == to)
            return true;
        const std::int32_t status = foreign<T>::put(setter, widget, to);
        if (!succeeds(status, of))
            return false;
        // It has what the last event said, and an agent reads that already.
        if (status == kept_status)
            return true;
        property.has = nullptr;
        if (is_value(property))
            tell_value(foreign<T>::text(to));
        return true;
    }

    static void end(tracked& property)
    {
        for (nva_effect* const effect : {&property.again, &property.follows})
            if (const nva_effect one = std::exchange(*effect, 0); one != 0)
                nva_effect_release(one);
        property.show = nullptr;
        property.waits = nullptr;
    }

    /// Has a property that follows a signal look at it again, after all that the handler of
    /// the last event has caused: the signal may say something else than the widget.
    void compare(tracked& property)
    {
        if (const auto give = std::exchange(property.waits, nullptr); give != nullptr)
            give();
        if (property.follows == 0)
            return;
        const nva_effect before
            = std::exchange(property.again, make_effect(node, 0, from, property.show));
        if (before != 0)
            nva_effect_release(before);
    }

    template <class T>
    struct slot final : slot_base {
        using slot_base::slot_base;

        void run(instance_of& of, const T& told)
        {
            if constexpr (!std::is_same_v<T, nothing>) {
                if (property != nullptr) {
                    --property->queued;
                    property->is_handled = true;
                    property->has = std::make_shared<const T>(told);
                    if (of.is_value(*property))
                        of.tell_value(foreign<T>::text(told));
                }
            }
            // Kept while it runs, as it may set another one.
            const std::shared_ptr<handler_base<T>> now = handler;
            bool is_known = true;
            if constexpr (std::is_enum_v<T>) {
                is_known = name_of(told) != nullptr;
                if (!is_known) {
                    // As the handler that would have heard of it, or else the one who made
                    // the node.
                    const detail::call at = now != nullptr
                        ? now->from()
                        : detail::call{of.from.type, name, of.from.where};
                    const std::string message = "the library tells the value "
                        + std::to_string(static_cast<std::int32_t>(told))
                        + ", which this binding does not know";
                    complain(of.app, at, message.c_str());
                }
            }
            if (is_known && now != nullptr)
                now->run(told);
            if (property != nullptr)
                property->is_handled = false;
            // The place is still there, as `of` is held, but the node may have ended.
            if (property != nullptr && property->queued == 0 && !of.has_ended)
                of.compare(*property);
            if (heard != nullptr && !of.has_ended)
                post_heard(of);
        }

        /// The turn settles all that the handler and the comparison have caused, however
        /// many rounds that takes, and what is posted in it has the next one.
        void post_heard(instance_of& of) const
        {
            auto run = [instance = of.weak_from_this(), function = heard,
                           at = call{of.from.type, heard_name, of.from.where}] {
                if (const auto alive = instance.lock(); alive != nullptr && !alive->has_ended)
                    alive->succeeds(function(alive->widget), at);
            };
            using task = kept<decltype(run)>;
            nva_app_post(of.app, &run_task<decltype(run)>, new task{of.from, std::move(run)},
                &release<task>);
        }

        void post(T value)
        {
            const std::weak_ptr<instance_of> held = owner->weak_from_this();
            // Within `free`, which the contract forbids: there is nothing left to tell.
            if (held.expired())
                return;
            if (property != nullptr)
                ++property->queued;
            auto run = [instance = held, this,
                           told = std::move(value)] {
                if (const auto alive = instance.lock(); alive != nullptr && !alive->has_ended)
                    this->run(*alive, told);
            };
            using task = kept<decltype(run)>;
            nva_app_post(owner->app, &run_task<decltype(run)>,
                new task{owner->from, std::move(run)}, &release<task>);
        }

        instance_of* owner = nullptr;
        std::shared_ptr<handler_base<T>> handler{};
        /// Tells the library that an event was handled, or null if it does not ask for that.
        std::int32_t (*heard)(instance*) = nullptr;
        const char* heard_name = nullptr;
    };

    /// An internal event, whose function runs at once, within the library.
    template <class T>
    struct hearing final : slot_base {
        using slot_base::slot_base;

        void post(T value)
        {
            std::shared_ptr<instance_of> held = owner->weak_from_this().lock();
            // Never within itself, whatever the library does.
            if (held == nullptr || held->has_ended || is_running)
                return;
            // Read before: the arguments of a call are made in no set order.
            const nva_app its_app = held->app;
            // Until everything else here is done.
            const kept_instance kept(its_app, std::move(held));
            // Kept while it runs, as it may set another one.
            const std::shared_ptr<handler_base<T>> now = handler;
            if (now == nullptr)
                return;
            is_running = true;
            now->run(value);
            is_running = false;
        }

        instance_of* owner = nullptr;
        std::shared_ptr<handler_base<T>> handler{};
        bool is_running = false;
    };

    /// The slot of an event. If it is new, the library is given a function for it. Null if
    /// it takes none, which is reported.
    template <class T, class Slot = slot<T>, class Tell>
    Slot* slot_for(const char* method, Tell tell, const call& of)
    {
        for (const auto& one : slots)
            if (std::strcmp(one->name, method) == 0)
                return static_cast<Slot*>(one.get());
        auto made = std::make_unique<Slot>(method);
        made->owner = this;
        typename foreign<T>::told function;
        if constexpr (std::is_same_v<T, nothing>)
            function = [](void* to) { static_cast<Slot*>(to)->post({}); };
        else if constexpr (std::is_same_v<T, std::string>)
            function = [](void* to, const char* text, std::size_t size) {
                static_cast<Slot*>(to)->post(std::string(text, size));
            };
        else if constexpr (std::is_same_v<T, bool>)
            function = [](void* to, std::int32_t value) {
                static_cast<Slot*>(to)->post(value != 0);
            };
        else if constexpr (std::is_enum_v<T>)
            function = [](void* to, std::int32_t value) {
                static_cast<Slot*>(to)->post(static_cast<T>(value));
            };
        else
            function = [](void* to, T value) { static_cast<Slot*>(to)->post(value); };
        // Before the call, as the library keeps the address.
        slots.push_back(std::move(made));
        Slot* const added = static_cast<Slot*>(slots.back().get());
        if (succeeds(tell(widget, function, added), of))
            return added;
        slots.pop_back();
        return nullptr;
    }

    const nva_app app;
    const nva_node node;
    /// The call that has made it, for what is wrong later without the application.
    const call from;
    instance* const widget;
    /// The property that is the value for an agent, or null.
    const char* shown_value = nullptr;
    /// The node is gone, and this only lives for as long as something of it runs.
    bool has_ended = false;
    std::vector<std::unique_ptr<tracked>> properties;
    std::vector<std::unique_ptr<slot_base>> slots;
};

} // namespace detail

/// A function of the application that computes something from the value of a signal, such as
/// a drawing, at times that the extension chooses.
///
/// What holds for `signal::map` holds for it: it is an error if it reads another state or
/// signal, at the place that is given here, or sets a state.
template <class T>
class computed {
public:
    /// One that errors know as this method of `type`, called by the application at `where`.
    computed(const char* type, const char* method, signal<T> of, std::source_location where)
        : from_{type, method, where}, signal_(std::move(of)), inputs_{signal_.handle(), 0}
    {
    }
    computed(const computed&) = delete;
    computed& operator=(const computed&) = delete;

    /// Whether the signal has another value than when this was run last, or it never was.
    bool is_outdated() const
    {
        const std::shared_ptr<const T> now = present();
        return now != nullptr && now != seen_;
    }

    /// Runs `compute` with the present value. Whether it has come to its end: it does not
    /// without a value, as the signal could not be computed, nor if it throws, which is
    /// reported.
    template <class F>
    bool run(F&& compute)
    {
        // Kept, as the function may do anything.
        const std::shared_ptr<const T> value = seen_ = present();
        if (value == nullptr)
            return false;
        const nva_app app = signal_.handle_->app;
        const detail::computing now(app);
        return detail::attempt(app, from_, [&] {
            const detail::computes_signal follows(app, from_, inputs_, is_told_);
            compute(*value);
        });
    }

    /// Reports what is wrong with a method that the function has called, at its place.
    void complain(const char* type, const char* method, std::source_location where,
        const std::string& why) const
    {
        detail::complain(signal_.handle_->app, {type, method, where}, why.c_str());
    }

private:
    std::shared_ptr<const T> present() const
    {
        // One that depends on a state that has just been set is computed now. What is wrong
        // with that is told by the library.
        if (inputs_[0] != 0 && nva_signal_refresh(inputs_[0]) < 0)
            detail::this_thread.told = nullptr;
        return signal_.handle_->value->value;
    }

    const detail::call from_;
    const signal<T> signal_;
    const nva_signal inputs_[2];
    std::shared_ptr<const T> seen_{};
    bool is_told_ = false;
};

/// The base of the handle `Self` of an extension, whose functions are in `Library`. `Self`
/// has `kind_name`, its spelling in errors, and `described_name`, that of the description,
/// which an agent sees. It has what every `native_host` has. The instance is freed when its
/// node ends, whatever ends
/// that.
///
/// The methods report an error with the name that they are given and the place `where`,
/// which has to be that of the application.
template <class Self, class Library>
class extension : public host_of<Self> {
    using keeps = detail::instance_of<Library>;
    using instance = typename keeps::instance;
    using where_t = std::source_location;

protected:
    /// Makes the node and the instance. If there is an error, it is that of the method
    /// `new`, and the handle can be used without another one.
    explicit extension(const ui& ui, where_t where)
        : extension(make(ui.handle(), {Self::kind_name, "new", where}))
    {
    }

    /// Makes `property` the value for an agent, and has `enter` do what the user does to
    /// choose another one.
    void value(const char* property,
        std::int32_t (*enter)(instance*, const char*, std::size_t)) const
    {
        if (const auto held = held_.lock(); held != nullptr) {
            held->shown_value = property;
            act("enter", &nva_native_host_on_set_value, enter, held->from);
        }
    }

    /// Has the event with the method `method` tell of the changes of `property` that the
    /// widget shows already. While one of them waits for its turn, the widget is not given
    /// the value of a signal, which would be older than what the user sees.
    template <class T, class Tell>
    void edits(const char* property, const char* method, Tell tell) const
    {
        if (const auto held = held_.lock(); held != nullptr)
            if (auto* const slot = held->template slot_for<T>(method, tell, held->from))
                slot->property = &held->property(property);
    }

    /// Has the library learn, by `function` with the name `name`, when the application has
    /// handled an event of the method `method`: once for each, in their order, in the turn
    /// after that of the handler. So all that the handler has caused is done, and the widget
    /// has the value of a signal that says something else than the event. It does not learn
    /// of it once the node has ended.
    template <class T, class Tell>
    void heard(const char* method, Tell tell, const char* name,
        std::int32_t (*function)(instance*)) const
    {
        if (const auto held = held_.lock(); held != nullptr)
            if (auto* const slot = held->template slot_for<T>(method, tell, held->from)) {
                slot->heard = function;
                slot->heard_name = name;
            }
    }

    /// Has an agent know the parts of the widget, and click them.
    template <class Tell>
    void parts(Tell tell, std::int32_t (*click)(instance*, const char*, std::size_t)) const
    {
        const auto held = held_.lock();
        if (held == nullptr)
            return;
        auto all = [weak = held_, tell] {
            std::vector<part> parts;
            const auto add = [](void* to, const char* name, std::size_t name_size,
                                 const char* text, std::size_t text_size, double x, double y,
                                 double width, double height) {
                static_cast<std::vector<part>*>(to)->push_back({std::string(name, name_size),
                    std::string(text, text_size), {x, y, width, height}});
            };
            if (const auto alive = weak.lock(); alive != nullptr)
                alive->succeeds(tell(alive->widget, add, &parts), alive->from);
            return parts;
        };
        detail::set_parts(this->handle(), std::move(all), held->from);
        act("click_part", &nva_native_host_on_click_part, click, held->from);
    }

    /// Sets a property to a value at once, or has it follow a signal, in place of what it
    /// was given before. While an event waits that tells of a change of it, a value waits too,
    /// and is dropped if the handler of an older one has given it.
    template <class T, class Set>
    const Self& set(const char* name, const property<T>& value, Set setter, where_t where) const
    {
        const detail::call from{Self::kind_name, name, where};
        const auto held = reach(from);
        if (held == nullptr)
            return self();
        detail::tracked& property = held->property(name);
        if (!value.is_followed()) {
            if (!value.is_text()) {
                detail::complain(held->app, from, "the text is NULL");
            } else if (property.queued > 0 && !property.is_handled) {
                property.waits = [weak = held_, &property, to = value.value(), setter, from] {
                    // One that the library refuses changes nothing, so the signal is still
                    // followed.
                    if (const auto alive = weak.lock();
                        alive != nullptr && alive->set(property, to, setter, from))
                        alive->end(property);
                };
            // Also while a handler runs with events waiting: what it says of an edit, the next
            // edit makes out of date, so it is dropped.
            } else if (held->set(property, value.value(), setter, from)) {
                held->end(property);
            }
            return self();
        }
        std::function<void()> show = [weak = held_, &property, read = value.read(), setter, from] {
            const auto alive = weak.lock();
            if (alive == nullptr || alive->has_ended)
                return;
            T now{};
            if (read(now))
                alive->set(property, now, setter, from);
        };
        const nva_effect follows
            = detail::make_effect(this->handle(), value.signal(), from, show);
        if (follows != 0) {
            held->end(property);
            property.follows = follows;
            property.show = std::move(show);
        }
        return self();
    }

    /// Sets the handler of an event with a value of type T, or `nothing`, in place of the
    /// one before. It runs in the turn after the event.
    template <class T, class F, class Tell>
    const Self& on(const char* method, F&& handler, Tell tell, where_t where) const
    {
        const detail::call from{Self::kind_name, method, where};
        if (const auto held = reach(from); held != nullptr)
            if (auto* const slot = held->template slot_for<T>(method, tell, from))
                slot->handler = std::make_shared<detail::handler_with<T, std::decay_t<F>>>(
                    from, std::forward<F>(handler));
        return self();
    }

    /// Sets the function for an event that only the package of the extension hears, such as
    /// that for the next picture. It runs at once, within the library, which
    /// waits for it, so the function may call the library again. It only computes: what it
    /// sets is an error, and its errors are told of in the next turn. If the node ends within
    /// it, the instance is freed after it has returned to the library.
    template <class T, class F, class Tell>
    const Self& hear(const char* method, F&& handler, Tell tell, where_t where) const
    {
        const detail::call from{Self::kind_name, method, where};
        if (const auto held = reach(from); held != nullptr) {
            using hearing = typename keeps::template hearing<T>;
            using function = detail::computing_with<T, std::decay_t<F>>;
            auto now = std::make_shared<function>(held->app, from, std::forward<F>(handler));
            if (auto* const slot = held->template slot_for<T, hearing>(method, tell, from))
                slot->handler = std::move(now);
        }
        return self();
    }

    /// The width and the height that the layout of Nativane has given the node, or 0 before
    /// that. None if the node has ended.
    std::optional<std::array<double, 2>> given_size() const
    {
        std::array<double, 2> size{};
        if (nva_node_computed_size(this->handle(), &size[0], &size[1]) >= 0)
            return size;
        // It is no error to ask.
        detail::this_thread.told = nullptr;
        return std::nullopt;
    }

    /// Calls the library at once.
    template <class... Arguments>
    const Self& call(const char* method, std::int32_t (*function)(instance*, Arguments...),
        where_t where, std::type_identity_t<Arguments>... arguments) const
    {
        const detail::call from{Self::kind_name, method, where};
        if (const auto held = reach(from); held != nullptr)
            held->succeeds(function(held->widget, arguments...), from);
        return self();
    }

private:
    struct made_node {
        nva_node node = 0;
        std::weak_ptr<keeps> instance{};
    };

    explicit extension(made_node all) : host_of<Self>(all.node), held_(std::move(all.instance)) {}

    const Self& self() const { return static_cast<const Self&>(*this); }

    /// The instance, unless the node has ended or belongs to another thread, which is
    /// reported.
    std::shared_ptr<keeps> reach(const detail::call& from) const
    {
        // It has the name already, so this only asks.
        if (this->handle() == 0
            || !detail::check(nva_native_host_set_kind_name(
                                  this->handle(), Self::described_name, NVA_STRLEN),
                from))
            return nullptr;
        return held_.lock();
    }

    /// Has the library do what an agent does.
    template <class On>
    void act(const char* method, On subscribe,
        std::int32_t (*function)(instance*, const char*, std::size_t),
        const detail::call& made) const
    {
        const detail::call from{Self::kind_name, method, made.where};
        const auto run = [weak = held_, function, from](const std::string& text) {
            if (const auto alive = weak.lock(); alive != nullptr)
                alive->succeeds(function(alive->widget, text.data(), text.size()), from);
        };
        detail::handle(this->handle(), subscribe, &detail::run_string_event<std::decay_t<decltype(run)>>,
            run, from);
    }

    static made_node make(nva_app app, const detail::call& from)
    {
        made_node all{nva_native_host_new(app)};
        if (all.node == 0) {
            detail::report(nva_last_error(), from);
        } else if (!fill(app, all.node, from, all.instance)) {
            nva_node_destroy(all.node);
            return {};
        }
        return all;
    }

    static bool fill(
        nva_app app, nva_node node, const detail::call& from, std::weak_ptr<keeps>& known)
    {
        // Those that no application is left for.
        detail::free_ended_instances();
        const std::uint32_t version = Library::version(), needs = Library::needs;
        const std::uint32_t major = needs >> 16;
        // Before 1.0 nothing is promised, as in the C ABI.
        if (version >> 16 != major || (major == 0 ? version != needs : version < needs)) {
            const auto text = [](std::uint32_t of) {
                return std::to_string(of >> 16) + "." + std::to_string(of & 0xFFFF);
            };
            detail::complain(app, from,
                ("the library has the version " + text(version) + ", and this needs "
                    + text(needs))
                    .c_str());
            return false;
        }
        instance* const widget = Library::make();
        if (widget == nullptr) {
            detail::complain(app, from, Library::last_error());
            return false;
        }
        const auto owned = std::make_shared<keeps>(app, node, from, widget);
        // A stand-in without a screen has none.
        void* const content = Library::widget(widget);
        nva_status (*show)(nva_node, void*) = Library::show;
        if (content != nullptr && show == nullptr) {
            detail::complain(app, from,
                "include the header of the platform, such as <nativane/gtk.hpp>, before that of "
                "the extension");
            return false;
        }
        const nva_status shown = content == nullptr ? NVA_OK : show(node, content);
        if (shown == NVA_ERROR_CAPABILITY)
            // There is no screen, so the widget is not shown.
            detail::this_thread.told = nullptr;
        else if (!detail::check(shown, from))
            return false;
        known = owned;
        // Runs once and does nothing. It ends with the node, and the instance with it.
        return detail::check(
                   nva_native_host_set_kind_name(node, Self::described_name, NVA_STRLEN), from)
            && detail::make_effect(node, 0, from, owner{owned}) != 0;
    }

    struct owner {
        explicit owner(std::shared_ptr<keeps> of) : owned(std::move(of)) {}
        owner(owner&&) noexcept = default;
        owner(const owner&) = delete;
        owner& operator=(const owner&) = delete;
        ~owner()
        {
            if (owned != nullptr)
                owned->has_ended = true;
        }
        void operator()() const {}
        std::shared_ptr<keeps> owned;
    };

    std::weak_ptr<keeps> held_{};
};

} // namespace nativane

#endif
