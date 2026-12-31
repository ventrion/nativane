// Signals with values. The library orders the updates, and the values live here.
// Part of nativane.hpp, which has the documentation.
//
// Three objects, so that nothing keeps itself alive through the library: a
// `cell` has a value and nothing else; the `signal_handle` that the application
// gets has the cell and the number of the signal, which it releases; and what
// computes a signal holds the cells that it reads and the one that it writes.
#ifndef NATIVANE_SIGNAL_HPP
#define NATIVANE_SIGNAL_HPP

#include <memory>
#include <new>
#include <string>
#include <string_view>
#include <tuple>
#include <type_traits>
#include <utility>

#include "error.hpp"

namespace nativane {

template <class T>
class property;
template <class T>
class signal;
template <class T>
class state;
template <class T>
class records;
template <class T>
class computed;

namespace detail {

class ui_base;

/// Whether two values can be compared. That of a container exists also if its
/// elements have none, so this looks at the elements.
template <class T>
struct has_equality : std::bool_constant<requires(const T& a) { static_cast<bool>(a == a); }> {};

template <class T>
    requires requires { typename T::value_type; }
struct has_equality<T>
    : std::bool_constant<requires(const T& a) { static_cast<bool>(a == a); }
          && (std::is_same_v<T, typename T::value_type>
              || has_equality<std::remove_cv_t<typename T::value_type>>::value)> {};

template <class A, class B>
struct has_equality<std::pair<A, B>>
    : std::bool_constant<has_equality<std::remove_cv_t<A>>::value
          && has_equality<std::remove_cv_t<B>>::value> {};

template <class... Parts>
struct has_equality<std::tuple<Parts...>>
    : std::bool_constant<(has_equality<std::remove_cv_t<Parts>>::value && ...)> {};

/// Without `==`, every value counts as another one.
template <class T>
bool is_same_value(const T& a, const T& b)
{
    if constexpr (has_equality<T>::value)
        return static_cast<bool>(a == b);
    else
        return false;
}

/// The type in which a signal keeps a value. Text that belongs to somebody else
/// is copied.
template <class T>
struct stored {
    using type = std::decay_t<T>;
};

template <class T>
    requires std::is_same_v<std::decay_t<T>, const char*> || std::is_same_v<std::decay_t<T>, char*>
    || std::is_same_v<std::decay_t<T>, std::string_view>
struct stored<T> {
    using type = std::string;
};

template <class T>
using stored_t = typename stored<T>::type;

/// What a signal keeps of what its function has returned: nothing for a null
/// pointer in place of text, which `is_null` then says.
template <class U, class R>
std::shared_ptr<const U> keep(R&& result, bool& is_null)
{
    if constexpr (std::is_same_v<U, std::string> && c_string<R>) {
        const char* const text = result;
        is_null = text == nullptr;
        return is_null ? nullptr : std::make_shared<const U>(text);
    } else {
        return std::make_shared<const U>(std::forward<R>(result));
    }
}

/// The place for a value. The value itself is never changed, but replaced, so
/// whoever holds it can go on reading while application code runs. Empty only if
/// the function that computes it has failed the first time.
template <class T>
struct cell {
    std::shared_ptr<const T> value;
};

inline void release_signal_task(void* id) noexcept
{
    nva_signal_release(*static_cast<nva_signal*>(id));
}

/// Gives up the number of a signal, on whatever thread its last user was.
inline void release_signal(nva_app app, nva_signal id) noexcept
{
    if (id == 0 || nva_signal_release(id) != NVA_ERROR_THREAD)
        return;
    // The last copy was in a function that another thread has dropped.
    if (auto* const late = new (std::nothrow) nva_signal(id))
        nva_app_post(app, &release_signal_task, late, &release<nva_signal>);
}

/// What the application holds of a signal.
template <class T>
struct signal_handle {
    signal_handle(
        nva_app in, nva_signal signal, std::shared_ptr<cell<T>> place, bool is_set = false)
        : app(in), id(signal), value(std::move(place)), is_state(is_set)
    {
    }
    signal_handle(const signal_handle&) = delete;
    signal_handle& operator=(const signal_handle&) = delete;
    ~signal_handle() { release_signal(app, id); }

    const nva_app app;
    /// 0 if it could not be made. That was reported, so what is done with it is
    /// not.
    const nva_signal id;
    const std::shared_ptr<cell<T>> value;
    const bool is_state;
};

/// How a derived signal is computed. `compute` returns the new value, or
/// nothing if an input has none or the function has returned no text.
template <class U, class Compute>
struct computation {
    nva_app app;
    call from;
    /// 0 for one that could not be made, or that there is not.
    nva_signal inputs[2];
    Compute compute;
    std::shared_ptr<cell<U>> output;
    /// Whether a value leaves the signal as it is.
    bool (*is_same)(const U&, const U&);
    bool has_run = false;
    /// Whether the function has read something that is no input.
    bool is_told = false;

    /// Whether the value has changed.
    bool run(bool& is_null)
    {
        has_run = true;
        std::shared_ptr<const U> next;
        {
            const computes_signal now(app, from, inputs, is_told);
            next = compute(is_null);
        }
        if (next == nullptr)
            return false;
        if (output->value != nullptr && is_same(*output->value, *next))
            return false;
        // The old value goes at the end, when the new one is there.
        output->value.swap(next);
        return true;
    }
};

template <class C>
nva_bool recompute(void* user_data) noexcept
{
    auto& computation = **static_cast<std::shared_ptr<C>*>(user_data);
    bool has_changed = false;
    bool is_null = false;
    const in_computation now;
    guard(computation.from, [&] { has_changed = computation.run(is_null); });
    if (is_null)
        fail(computation.from, null_text);
    return has_changed ? 1 : 0;
}

/// A function of the application that follows a signal. It has the place of the value
/// and not the signal, so that the signal can be released.
template <class T, class F>
struct follower {
    std::shared_ptr<const cell<T>> input;
    F function;
};

template <class T, class F>
void show_value(void* user_data) noexcept
{
    auto& follows = *static_cast<kept<follower<T, F>>*>(user_data);
    guard(follows.from, [&] {
        // Kept, as the function may set another one.
        const std::shared_ptr<const T> value = follows.function.input->value;
        if (value != nullptr)
            follows.function.function(*value);
    });
}

/// Brings the inputs of a signal that could not be made up to date. False if one
/// belongs to another thread, which may be replacing its value at any moment.
inline bool refresh_inputs(const nva_signal* inputs, std::size_t count) noexcept
{
    bool is_of_this_thread = true;
    for (std::size_t i = 0; i < count; ++i)
        if (nva_signal_refresh(inputs[i]) == NVA_ERROR_THREAD)
            is_of_this_thread = false;
    // Whatever else was wrong, the application need not hear of it again.
    this_thread.told = nullptr;
    return is_of_this_thread;
}

/// Makes a signal that is computed from `inputs`. Those that are 0 never change.
template <class U, class Compute>
signal<U> derive(nva_app app, const nva_signal (&inputs)[2], Compute compute, const call& from,
    bool (*is_same)(const U&, const U&) = &is_same_value<U>)
{
    using work = computation<U, Compute>;
    nva_signal live[2];
    std::size_t count = 0;
    for (const nva_signal input : inputs)
        if (input != 0)
            live[count++] = input;
    auto output = std::make_shared<cell<U>>();
    // Shared, to have it still if the library refuses the signal.
    const std::shared_ptr<work> shared(
        new work{app, from, {inputs[0], inputs[1]}, std::move(compute), output, is_same});
    const nva_signal id = nva_derived_new(app, live, count, &recompute<work>,
        new std::shared_ptr<work>(shared), &release<std::shared_ptr<work>>);
    if (id == 0) {
        const nva_status why = nva_last_error();
        reporter* const told = report(why, from);
        // It was refused before it was computed, so it gets the value that it
        // would have now. Unless this thread must not look at the inputs, or run
        // functions of the application: then it has none.
        if (!shared->has_run && why != NVA_ERROR_THREAD && refresh_inputs(live, count)) {
            const auto tell = [&](const std::string& message) {
                if (told != nullptr)
                    told->report(from, message);
                else
                    print(error(from, message).what());
            };
            bool is_null = false;
            NATIVANE_TRY
            {
                const in_computation now;
                shared->run(is_null);
            }
            NATIVANE_CATCH
            {
                tell(message_of_exception());
            }
            if (is_null)
                tell(null_text);
        }
    }
    return signal<U>(std::make_shared<const signal_handle<U>>(app, id, std::move(output)));
}

} // namespace detail

/// A value that changes over time, to be read and bound to properties: a
/// `state`, or what `map` and `combine` derive from one.
///
/// Copies refer to the same signal. It lives as long as a copy, another signal or
/// a property needs it. It does not keep the application alive.
template <class T>
class signal {
public:
    using value_type = T;

    /// The present value, also right after a state that it depends on was set.
    /// After the end of the application, the last one that was computed.
    ///
    /// Throws an `error` if there is none: on another thread than that of the
    /// application, and if the signal could not be computed, because the function
    /// given to `map` or `combine` has thrown when it was called first, for
    /// example. Without exceptions it prints the error and ends the program.
    ///
    /// In a function that computes another signal it is an error, reported with the
    /// place of that, unless this one is an input of it: `map` says more.
    T get(std::source_location where = std::source_location::current()) const
        requires std::is_copy_constructible_v<T>
    {
        detail::reads(handle_->app, handle_->id,
            handle_->is_state ? "this state is read but is no input: name it with `combine`"
                              : "this signal is read but is no input: name it with `combine`");
        return *current({"signal", "get", where});
    }

    /// A signal whose value is `function` of this one's. The function only
    /// computes: it must not set a state.
    ///
    /// It runs again when its inputs have changed, and only then. So it is an error if it
    /// reads another state, signal or records with `get`: the signal would keep an old
    /// value. Name each with `combine`:
    ///
    ///     auto share = amount.combine(people, std::divides()).combine(tip, std::plus());
    ///
    /// The library holds the function for as long as the signal lives. So if it
    /// captures what holds the signal, such as a `shared_ptr` to the struct whose
    /// member gets the result, both stay until the application ends, and the
    /// function runs on each change: capture a copy of what it needs instead.
    /// The same holds for `combine`.
    ///
    /// On another thread than that of the application it is an error, the
    /// function does not run, and the signal has no value.
    template <class F>
        requires detail::callable<std::decay_t<F>, const T&>
    [[nodiscard]] auto map(
        F&& function, std::source_location where = std::source_location::current()) const
    {
        using U = detail::stored_t<decltype(std::declval<std::decay_t<F>&>()(std::declval<const T&>()))>;
        auto compute = [input = handle_->value, f = std::decay_t<F>(std::forward<F>(function))](
                           bool& is_null) mutable -> std::shared_ptr<const U> {
            const std::shared_ptr<const T> value = input->value;
            return value == nullptr ? nullptr : detail::keep<U>(f(*value), is_null);
        };
        return detail::derive<U>(
            handle_->app, {handle_->id, 0}, std::move(compute), {"signal", "map", where});
    }

    /// A signal whose value is `function` of this one's and another's, which must
    /// belong to the same application.
    template <class B, class F>
        requires detail::callable<std::decay_t<F>, const T&, const B&>
    [[nodiscard]] auto combine(const signal<B>& other, F&& function,
        std::source_location where = std::source_location::current()) const
    {
        using U = detail::stored_t<decltype(std::declval<std::decay_t<F>&>()(
            std::declval<const T&>(), std::declval<const B&>()))>;
        auto compute = [one = handle_->value, two = other.handle_->value,
                           f = std::decay_t<F>(std::forward<F>(function))](
                           bool& is_null) mutable -> std::shared_ptr<const U> {
            const std::shared_ptr<const T> a = one->value;
            const std::shared_ptr<const B> b = two->value;
            return a == nullptr || b == nullptr ? nullptr : detail::keep<U>(f(*a, *b), is_null);
        };
        return detail::derive<U>(handle_->app, {handle_->id, other.handle_->id},
            std::move(compute), {"signal", "combine", where});
    }

    /// The signal in the library, for tools and tests that work below this API.
    /// 0 if it could not be made, which is an error of its own.
    nva_signal handle() const noexcept { return handle_->id; }

    /// For the binding itself: gives the value to a function, in the next turn and
    /// whenever it has changed, until the node is destroyed.
    template <class F>
    void show_in(nva_node node, F&& function, const detail::call& from) const
    {
        if (node == 0)
            return;
        using function_type = std::decay_t<F>;
        using kept = detail::kept<detail::follower<T, function_type>>;
        // One that could not be made never changes, but may have a value.
        const nva_effect made = nva_effect_new(node, &handle_->id, handle_->id == 0 ? 0 : 1,
            &detail::show_value<T, function_type>,
            new kept{from, {handle_->value, std::forward<F>(function)}}, &detail::release<kept>);
        if (made == 0)
            detail::report(nva_last_error(), from);
    }

protected:
    explicit signal(std::shared_ptr<const detail::signal_handle<T>> handle)
        : handle_(std::move(handle))
    {
    }

    std::shared_ptr<const T> current(const detail::call& from) const
    {
        if (handle_->id != 0) {
            const nva_status status = nva_signal_refresh(handle_->id);
            if (status == NVA_ERROR_THREAD) {
                // That thread may be replacing the value, so there is none here.
                const std::string why = nva_last_error_message();
                detail::report(status, from);
                NATIVANE_THROW(error(from, why));
            }
            if (status < 0 && status != NVA_ERROR_ENDED)
                detail::report(status, from);
        }
        std::shared_ptr<const T> value = handle_->value->value;
        if (value == nullptr)
            NATIVANE_THROW(error(from, "there is no value, as the signal could not be computed"));
        return value;
    }

    std::shared_ptr<const detail::signal_handle<T>> handle_;

private:
    template <class>
    friend class signal;
    template <class>
    friend class property;
    template <class>
    friend class records;
    template <class>
    friend class computed;
    template <class U, class Compute>
    friend signal<U> detail::derive(nva_app, const nva_signal (&)[2], Compute,
        const detail::call&, bool (*)(const U&, const U&));
};

/// A signal whose value the application sets. `ui::state` makes it.
///
/// The value can be of any type that can be moved; `get` and `update` need a copy.
/// Setting a value that is equal to the present one does nothing. Without `==`,
/// every `set` counts as a change.
template <class T>
class state : public signal<T> {
public:
    /// Changes the value. Properties follow in the next turn. An error, which
    /// changes nothing, after the end of the application, on another thread, and
    /// inside a function given to `map` or `combine`.
    void set(T value, std::source_location where = std::source_location::current()) const
    {
        const detail::call from{"state", "set", where};
        if (is_usable(from))
            store(std::move(value), from);
    }

    /// The same for text that ends with a NUL. A null pointer is an error, which
    /// changes nothing.
    template <class V>
        requires(std::is_same_v<T, std::string> && detail::c_string<const V&>)
    void set(const V& value, std::source_location where = std::source_location::current()) const
    {
        const detail::call from{"state", "set", where};
        if (!is_usable(from))
            return;
        const char* const text = value;
        if (text == nullptr)
            detail::complain(this->handle_->app, from, detail::null_text);
        else
            store(std::string(text), from);
    }

    /// A number or `nullptr` is no text.
    template <class V>
        requires(std::is_same_v<T, std::string> && detail::never_text<V>)
    void set(V&&, std::source_location = std::source_location::current()) const = delete;

    /// A pointer or a number is no truth value.
    template <class V>
        requires(std::is_same_v<T, bool> && !std::is_same_v<std::remove_cvref_t<V>, bool>)
    void set(V&&, std::source_location = std::source_location::current()) const = delete;

    /// Sets what `change` makes of a copy of the present value. It gets that copy
    /// by reference and returns nothing: `[](int& n) { n += 1; }`.
    template <class F>
        requires detail::handler_of<F, T&> && (!detail::callable<std::decay_t<F>, T>)
        && std::is_copy_constructible_v<T>
    void update(F&& change, std::source_location where = std::source_location::current()) const
    {
        const detail::call from{"state", "update", where};
        if (!is_usable(from))
            return;
        T value(*this->handle_->value->value);
        change(value);
        store(std::move(value), from);
    }

private:
    friend class detail::ui_base;
    explicit state(std::shared_ptr<const detail::signal_handle<T>> handle)
        : signal<T>(std::move(handle))
    {
    }

    /// Before the value is looked at, which another thread must not do.
    bool is_usable(const detail::call& from) const
    {
        const nva_signal id = this->handle_->id;
        return id != 0 && detail::check(nva_signal_refresh(id), from);
    }

    void store(T&& value, const detail::call& from) const
    {
        std::shared_ptr<const T>& present = this->handle_->value->value;
        if (detail::is_same_value(*std::shared_ptr<const T>(present), value))
            return;
        if (detail::computing::refuses(this->handle_->app, from))
            return;
        auto next = std::make_shared<const T>(std::move(value));
        // Nothing runs inside this call, so the value may be stored after it. The
        // old one goes at the end.
        if (detail::check(nva_source_changed(this->handle_->id), from))
            present.swap(next);
    }
};

} // namespace nativane

#endif
