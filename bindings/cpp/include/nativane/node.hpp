// What the handles of all widget kinds have in common, and what makes them.
// Part of nativane.hpp, which has the documentation.
#ifndef NATIVANE_NODE_HPP
#define NATIVANE_NODE_HPP

#include <concepts>
#include <cstddef>
#include <exception>
#include <initializer_list>
#include <memory>
#include <ranges>
#include <source_location>
#include <string>
#include <type_traits>
#include <utility>
#include <vector>

#include "error.hpp"
#include "property.hpp"
#include "records.hpp"
#include "signal.hpp"
#include "sorted.hpp"

namespace nativane {

namespace detail {

/// A node: a number, which holds nothing.
class node {
public:
    /// The node in the library, for tools and tests that work below this API. 0
    /// if it could not be made, which is an error of its own.
    nva_node handle() const noexcept { return handle_; }

    /// Whether both are the same node.
    friend bool operator==(const node& a, const node& b) noexcept
    {
        return a.handle_ == b.handle_;
    }

protected:
    explicit node(nva_node handle) noexcept : handle_(handle) {}

    /// Does something with the node, unless it could not be made. That was
    /// reported, so whatever is done with it is not.
    void change(nva_status (*function)(nva_node), const call& from) const
    {
        if (handle_ != 0)
            check(function(handle_), from);
    }

private:
    nva_node handle_;
};

template <class F>
void run_event(void* user_data, nva_node) noexcept
{
    auto& handler = *static_cast<kept<F>*>(user_data);
    guard(handler.from, [&] { handler.function(); });
}

template <class F>
void run_bool_event(void* user_data, nva_node, nva_bool value) noexcept
{
    auto& handler = *static_cast<kept<F>*>(user_data);
    guard(handler.from, [&] { handler.function(value != 0); });
}

template <class F>
void run_f64_event(void* user_data, nva_node, double value) noexcept
{
    auto& handler = *static_cast<kept<F>*>(user_data);
    guard(handler.from, [&] { handler.function(value); });
}

template <class F>
void run_string_event(void* user_data, nva_node, const char* value, std::size_t size) noexcept
{
    auto& handler = *static_cast<kept<F>*>(user_data);
    guard(handler.from, [&] { handler.function(std::string(value, size)); });
}

template <class F>
void run_strings_event(void* user_data, nva_node, const char* const* texts,
    const std::size_t* lengths, std::size_t count) noexcept
{
    auto& handler = *static_cast<kept<F>*>(user_data);
    guard(handler.from, [&] {
        std::vector<std::string> all;
        all.reserve(count);
        for (std::size_t i = 0; i < count; ++i)
            all.emplace_back(texts[i], lengths[i]);
        handler.function(std::move(all));
    });
}

template <class F>
void run_task(void* user_data) noexcept
{
    auto& task = *static_cast<kept<F>*>(user_data);
    guard(task.from, [&] { task.function(); });
}

template <class F>
void run_text(void* user_data, const char* text, std::size_t size) noexcept
{
    auto& handler = *static_cast<kept<F>*>(user_data);
    guard(handler.from, [&] { handler.function(std::string(text, size)); });
}

/// Gives a node a handler for an event, with the function for it and `run` for
/// its payload.
template <class Run, class F>
void handle(nva_node node, nva_status (*on)(nva_node, Run, void*, nva_release_fn),
    std::type_identity_t<Run> run, F&& handler, const call& from)
{
    using kept = detail::kept<std::decay_t<F>>;
    if (node == 0)
        return;
    // The click on a header may sort records as well, which the column keeps.
    if constexpr (std::is_same_v<Run, nva_event_fn>) {
        if (on == &nva_table_column_on_click) {
            if (const auto click = column_click_of(node, from)) {
                click->heard = std::shared_ptr<void>(
                    new kept{from, std::forward<F>(handler)}, &release<kept>);
                click->run_heard = run;
            }
            return;
        }
    }
    check(on(node, run, new kept{from, std::forward<F>(handler)}, &release<kept>), from);
}

} // namespace detail

/// A node that can be in another one, of whatever kind: every kind but
/// `window`, `dialog` and `message` converts to it. A function that makes a part of an interface can
/// return it.
class child : public detail::node {
protected:
    explicit child(nva_node handle) noexcept : node(handle) {}
};

/// What a `dialog` or a `message` can be opened over: a `window` or a `dialog`
/// converts to it.
class owner : public detail::node {
protected:
    explicit owner(nva_node handle) noexcept : node(handle) {}
};

/// A place in the widget of a `native_host`, in logical pixels from its corner at the top
/// left.
struct rect {
    double x = 0;
    double y = 0;
    double width = 0;
    double height = 0;
};

/// A place in the widget of a `native_host` that has a name, such as a bar of a chart.
struct part {
    /// By which it is clicked. No other part of the host has it.
    std::string name;
    /// What it shows or means, for people, such as "Jan: 40".
    std::string text;
    /// Where it is in the host.
    rect frame;
};

namespace detail {

template <class F>
concept tells_parts = callable<F> && requires(F& tell) {
    requires std::ranges::input_range<decltype(tell())>;
    requires std::convertible_to<std::ranges::range_reference_t<decltype(tell())>, const part&>;
};

template <class F>
void run_parts(void* user_data, nva_value out) noexcept
{
    const in_computation now;
    auto& tell = *static_cast<kept<F>*>(user_data);
    guard(tell.from, [&] {
        for (const part& one : tell.function()) {
            const auto& [name, text, at] = one;
            check(nva_value_add_part(out, name.data(), name.size(), text.data(), text.size(),
                      at.x, at.y, at.width, at.height),
                tell.from);
        }
    });
}

template <class F>
void set_parts(nva_node host, F&& tell, const call& from)
{
    using kept = detail::kept<std::decay_t<F>>;
    if (host != 0)
        check(nva_native_host_set_parts(host, &run_parts<std::decay_t<F>>,
                  new kept{from, std::forward<F>(tell)}, &release<kept>),
            from);
}

inline void open(nva_node dialog, const owner& owner, const call& from)
{
    if (dialog != 0 && owner.handle() != 0)
        check(nva_node_open(dialog, owner.handle()), from);
}

inline void context_menu(nva_node node, const child& menu, const call& from)
{
    if (node != 0 && menu.handle() != 0)
        check(nva_node_set_context_menu(node, menu.handle()), from);
}

/// Sets a property whose value is another node.
inline void refer(nva_status (*set)(nva_node, nva_node), nva_node node, const child& other,
    const call& from)
{
    if (node != 0 && other.handle() != 0)
        check(set(node, other.handle()), from);
}

inline void append(nva_node parent, const child& child, const call& from)
{
    if (parent != 0 && child.handle() != 0)
        check(nva_node_append(parent, child.handle()), from);
}

inline void insert(nva_node parent, std::size_t index, const child& child, const call& from)
{
    if (parent != 0 && child.handle() != 0)
        check(nva_node_insert(parent, child.handle(), index), from);
}

/// Something with nodes to go through.
template <class R>
concept children = requires(const R& range) {
    range.begin() != range.end();
    static_cast<const child&>(*range.begin());
};

/// Completed by the header for the platform, such as <nativane/gtk.hpp>: the
/// type of its widgets, and the functions for them.
struct include_the_header_of_the_platform;

/// What makes nodes and states, without the methods for the widget kinds.
class ui_base {
public:
    /// Makes a value that changes over time. A property that is given the state,
    /// or a signal derived from it, follows it.
    ///
    ///     auto name = ui.state("");                  // of std::string
    ///     auto width = ui.state<double>(200);
    ///     auto second = ui.state<std::optional<nativane::window>>({});
    ///
    /// A null pointer in place of text is an error, and the state then has an
    /// empty text.
    template <class T>
    nativane::state<stored_t<T>> state(
        T value, std::source_location where = std::source_location::current()) const
    {
        using stored = stored_t<T>;
        if constexpr (std::is_same_v<stored, std::string> && c_string<T>)
            return text_state(value, where);
        else
            return new_state(std::make_shared<const stored>(std::move(value)), where);
    }

    /// The same for text that ends with a NUL, where the type is named:
    /// `ui.state<std::string>(text)`.
    template <class T, class V>
        requires(std::is_same_v<stored_t<T>, std::string> && !c_string<T> && c_string<const V&>)
    nativane::state<std::string> state(
        const V& value, std::source_location where = std::source_location::current()) const
    {
        return text_state(value, where);
    }

    /// A number or `nullptr` is no text.
    template <class T, class V>
        requires(std::is_same_v<stored_t<T>, std::string> && never_text<V>)
    nativane::state<std::string> state(
        V&&, std::source_location = std::source_location::current()) const = delete;

    /// Makes records of the elements of a range, such as a `std::vector`, which a
    /// `table` shows. `key` returns the key of one, a text that no other one has and
    /// that stays the same, or is a pointer to the member that has it:
    ///
    ///     auto files = ui.records(read_folder(), &file::path);
    ///     auto none = ui.records<file>({}, &file::path);
    template <std::ranges::input_range R, class K>
        requires detail::record<std::ranges::range_value_t<R>>
        && detail::key_of<K, std::ranges::range_value_t<R>>
    auto records(R&& all, K key,
        std::source_location where = std::source_location::current()) const
    {
        using T = std::ranges::range_value_t<R>;
        return new_records<T>(detail::list_of<T>(std::forward<R>(all)), std::move(key), where);
    }

    template <detail::record T, detail::key_of<T> K>
    nativane::records<T> records(std::initializer_list<T> all, K key,
        std::source_location where = std::source_location::current()) const
    {
        return new_records<T>(std::vector<T>(all), std::move(key), where);
    }

    /// Only for a key that is no text: the compiler says so in one sentence.
    template <std::ranges::input_range R, class K>
        requires detail::record<std::ranges::range_value_t<R>>
        && detail::key_of_no_text<K, std::ranges::range_value_t<R>>
    nativane::records<std::ranges::range_value_t<R>> records(
        R&&, K, std::source_location = std::source_location::current()) const
    {
        static_assert(detail::key_of<K, std::ranges::range_value_t<R>>,
            "the key of a record is a text: return a std::string, such as "
            "std::to_string(number), or name a member that is one");
        std::terminate();
    }

    template <detail::record T, detail::key_of_no_text<T> K>
    nativane::records<T> records(std::initializer_list<T>, K,
        std::source_location = std::source_location::current()) const
    {
        static_assert(detail::key_of<K, T>,
            "the key of a record is a text: return a std::string, such as "
            "std::to_string(number), or name a member that is one");
        std::terminate();
    }

    /// Runs a function on the thread of the application, in its next turn. This
    /// is how another thread, one that downloads something for example, brings
    /// its result into the interface. It may be called on any thread:
    ///
    ///     std::thread([=] {
    ///         std::string text = download();
    ///         ui.post([=] { result.set(text); });
    ///     }).detach();
    ///
    /// States and nodes may travel through the other thread like this, but only
    /// the function uses them. Whoever drops the last copy of a state destroys its
    /// value, which may be the other thread. Functions run in the order of the calls. If the
    /// application ends first, the function is destroyed without having run.
    /// Returns whether it is on the way; false once the application has ended, so
    /// that a thread can stop.
    ///
    /// The window goes on to react, however much is posted: a turn has 8 ms for it
    /// and leaves the rest to the next. Nothing tells a thread that it posts faster
    /// than the application gets the functions done, so one that reports its progress
    /// should do so no more often than the screen changes.
    template <class F>
        requires handler_of<F>
    bool post(F&& function, std::source_location where = std::source_location::current()) const
    {
        using kept = detail::kept<std::decay_t<F>>;
        auto* const task = new kept{{"ui", "post", where}, std::forward<F>(function)};
        return nva_app_post(handle_, &run_task<std::decay_t<F>>, task, &release<kept>) == NVA_OK;
    }

    /// Puts a text on the clipboard, in place of what is there, for a button such as
    /// "Copy link". Text fields copy by themselves.
    ///
    ///     ui.button().text("Copy link").on_click([=] { ui.copy_text(link); });
    ///
    /// It takes effect after the handler that is running, or when the application
    /// starts. If the platform refuses the text, the error handler is told.
    template <class V>
        requires(detail::transfer<std::string>::accepts<std::remove_cvref_t<V>>)
    void copy_text(const V& text, std::source_location where = std::source_location::current()) const
    {
        const call from{"ui", "copy_text", where};
        if (detail::computing::refuses(handle_, from))
            return;
        const auto raw = detail::transfer<std::string>::from(text);
        detail::check(nva_app_copy_text(handle_, raw.start, raw.size), from);
    }

    /// Reads the text on the clipboard and gives it to a function, with `\n` for each
    /// line break. Text fields paste by themselves.
    ///
    ///     ui.paste_text([=](const std::string& text) { address.set(text); });
    ///
    /// The function runs once and later, never inside this call: many platforms answer
    /// later, and may ask the user first. It gets an empty text if there is none, or if
    /// it is refused. If the application ends before the answer, the function is
    /// destroyed without having run.
    template <class F>
        requires detail::handler_of<F, std::string>
    void paste_text(F&& function, std::source_location where = std::source_location::current()) const
    {
        const call from{"ui", "paste_text", where};
        if (detail::computing::refuses(handle_, from))
            return;
        using kept = detail::kept<std::decay_t<F>>;
        auto* const handler = new kept{from, std::forward<F>(function)};
        detail::check(nva_app_paste_text(handle_, &detail::run_text<std::decay_t<F>>, handler,
                          &detail::release<kept>),
            from);
    }

    /// Ends the application, for a "Quit" in a menu: closes all windows without
    /// asking their `on_close_requested`, and runs their `on_closed`. A window
    /// that one of these handlers opens is not shown. `app::run` then returns.
    ///
    /// It takes effect after the handler that is running, and after the handlers for
    /// what the user has done before. It does not wait for posted functions: those
    /// that have not run do not run any more. To end after them, post a function that
    /// calls it. It may be called on any thread, and does nothing after the end.
    void quit() const { nva_app_quit(handle_); }

    /// The application in the library, for tools and tests that work below this
    /// API.
    nva_app handle() const noexcept { return handle_; }

    /// Whether both belong to the same application.
    friend bool operator==(const ui_base& a, const ui_base& b) noexcept
    {
        return a.handle_ == b.handle_;
    }

protected:
    explicit ui_base(nva_app handle) noexcept : handle_(handle) {}

    /// Makes a node with the function for its kind.
    nva_node make(nva_node (*function)(nva_app), const call& from) const
    {
        const nva_node made = function(handle_);
        if (made == 0)
            report(nva_last_error(), from);
        return made;
    }

private:
    template <class T>
    nativane::state<T> new_state(std::shared_ptr<const T> value, std::source_location where) const
    {
        auto place = std::make_shared<cell<T>>();
        place->value = std::move(value);
        const nva_signal id = nva_source_new(handle_);
        if (id == 0)
            report(nva_last_error(), {"ui", "state", where});
        return nativane::state<T>(
            std::make_shared<const signal_handle<T>>(handle_, id, std::move(place), true));
    }

    template <class T, class K>
    nativane::records<T> new_records(
        std::vector<T> all, K key, std::source_location where) const
    {
        const call from{"ui", "records", where};
        const nva_signal id = nva_source_new(handle_);
        if (id == 0) {
            report(nva_last_error(), from);
            // No function of the application runs then, as it may be another thread.
            all.clear();
        }
        return nativane::records<T>(handle_, id,
            std::make_unique<key_maker_of<T, K>>(std::move(key)), std::move(all), from);
    }

    nativane::state<std::string> text_state(const char* text, std::source_location where) const
    {
        auto made = new_state(
            std::make_shared<const std::string>(text == nullptr ? "" : text), where);
        // If it could not be made, that is said already.
        if (text == nullptr && made.handle() != 0)
            complain(handle_, {"ui", "state", where}, null_text);
        return made;
    }

    nva_app handle_;
};

} // namespace detail
} // namespace nativane

#endif
