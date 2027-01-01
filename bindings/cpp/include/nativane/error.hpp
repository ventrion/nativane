// What is wrong with a call, and how the errors of an application come together.
// Part of nativane.hpp, which has the documentation.
#ifndef NATIVANE_ERROR_HPP
#define NATIVANE_ERROR_HPP

#include <cstddef>
#include <cstdio>
#include <exception>
#include <memory>
#include <source_location>
#include <string>
#include <string_view>
#include <type_traits>
#include <utility>
#include <vector>

#include <nativane.h>

// With -fno-exceptions, functions of the application cannot fail, so there is
// nothing to catch.
#if defined(__cpp_exceptions) || defined(_CPPUNWIND)
#define NATIVANE_TRY try
#define NATIVANE_CATCH catch (...)
#define NATIVANE_THROW(what) throw what
#else
#define NATIVANE_TRY
#define NATIVANE_CATCH while (false)
#define NATIVANE_THROW(what) std::terminate()
#endif

namespace nativane {

namespace detail {

/// A call of the application, to name in its errors.
struct call {
    const char* type = "";
    const char* method = "";
    std::source_location where{};
};

} // namespace detail

/// A wrong call, or a function of the application that has failed.
///
/// `what()` has all of it in one line:
///
///     src/main.cpp:12: row.gap: property "gap" takes numbers >= 0, not -8
class error : public std::exception {
public:
    /// For the binding itself.
    error(const detail::call& from, std::string message)
        : from_(from), message_(std::move(message))
    {
        if (from_.where.line() != 0) {
            text_ = from_.where.file_name();
            text_ += ':';
            text_ += std::to_string(from_.where.line());
            text_ += ": ";
        }
        if (*from_.type != '\0') {
            text_ += from_.type;
            text_ += '.';
            text_ += from_.method;
            text_ += ": ";
        }
        text_ += message_;
    }

    const char* what() const noexcept override { return text_.c_str(); }

    /// The type whose method it is, such as "row", "ui" or "state". Empty if the
    /// error belongs to no call, as that of the platform.
    const char* type() const noexcept { return from_.type; }

    /// The method. An exception out of a handler has the method that was given
    /// the handler, and a wrong value of a signal the one that was given the
    /// signal.
    const char* method() const noexcept { return from_.method; }

    /// Where the application calls the method. The line is 0 if the error
    /// belongs to no call.
    const std::source_location& where() const noexcept { return from_.where; }

    /// What is wrong, without the place. For an exception its `what()`.
    const std::string& message() const noexcept { return message_; }

private:
    detail::call from_;
    std::string message_;
    std::string text_;
};

namespace detail {

/// Whether an lvalue of F can be called with these arguments.
template <class F, class... Arguments>
concept callable = requires(F& f, Arguments&&... arguments) {
    f(std::forward<Arguments>(arguments)...);
};

/// A function to keep, which takes these arguments and returns nothing. It need
/// not be copyable.
template <class F, class... Arguments>
concept handler_of
    = callable<std::decay_t<F>, Arguments...>
    && std::is_void_v<decltype(std::declval<std::decay_t<F>&>()(std::declval<Arguments>()...))>
    && std::is_constructible_v<std::decay_t<F>, F>;

/// A concept of pointers to text that ends with a NUL, which may be NULL.
template <class V>
concept c_string = std::is_convertible_v<V, const char*> && !std::is_null_pointer_v<std::remove_cvref_t<V>>;

/// What is certainly no text, although `std::string` can be made of 0 and `nullptr`.
template <class V>
concept never_text = std::is_arithmetic_v<std::remove_cvref_t<V>>
    || std::is_null_pointer_v<std::remove_cvref_t<V>>;

/// The message of the library for a null pointer in place of text.
inline constexpr const char* null_text = "the string is NULL";

/// The `what()` of the exception that is being handled.
inline std::string message_of_exception()
{
#if defined(__cpp_exceptions) || defined(_CPPUNWIND)
    try {
        throw;
    } catch (const std::exception& exception) {
        const char* const what = exception.what();
        return what != nullptr ? what : "an exception whose what() returns NULL";
    } catch (...) {
    }
#endif
    return "an exception that is not a std::exception";
}

inline void print(const char* text) noexcept
{
    std::fprintf(stderr, "nativane: %s\n", text);
}

struct error_handler {
    error_handler() = default;
    error_handler(const error_handler&) = delete;
    error_handler& operator=(const error_handler&) = delete;
    virtual ~error_handler() = default;
    virtual void tell(const error&) = 0;
};

template <class F>
struct error_handler_of final : error_handler {
    explicit error_handler_of(F given) : function(std::move(given)) {}
    void tell(const error& what) override { function(what); }
    F function;
};

class reporter;
struct computing;
struct computes_signal;

/// What the library and the binding tell each other on one thread.
struct thread_state {
    /// The application of the call that has failed last, set by the library
    /// before the call returns.
    reporter* told = nullptr;
    /// Whether the library is telling of an error that no call returns. It then
    /// prints those of calls that are made meanwhile.
    bool is_telling = false;
    /// The call that was given the function that has failed last.
    call failed{};
    /// Those of the applications of this thread, linked by `next_`.
    reporter* reporters = nullptr;
    /// How many callbacks of the binding are running, one inside the other.
    int callbacks = 0;
    /// How many callbacks are running with which the library computes something.
    int computed = 0;
    /// Whether the function that has failed last was one of those. The library then
    /// tells of it while it still computes.
    bool has_failed_computed = false;
    /// Those of the binding that only compute and are running, the innermost first.
    computing* computations = nullptr;
    /// The functions that compute a signal and are running, the innermost first.
    computes_signal* functions = nullptr;
};

inline constinit thread_local thread_state this_thread{};

/// Lives as long as a callback of the library runs, so that `run` knows of it.
struct in_callback {
    in_callback() noexcept { ++this_thread.callbacks; }
    in_callback(const in_callback&) = delete;
    in_callback& operator=(const in_callback&) = delete;
    ~in_callback() { --this_thread.callbacks; }
};

/// Lives as long as a callback runs with which the library computes something: a
/// row, texts or keys of records, or a signal. Errors wait until it has done so.
struct in_computation {
    in_computation() noexcept { ++this_thread.computed; }
    in_computation(const in_computation&) = delete;
    in_computation& operator=(const in_computation&) = delete;
    ~in_computation() { --this_thread.computed; }
};

/// Where all errors of one application arrive. The library owns it, so it lives
/// as long as the application.
class reporter {
public:
    reporter(nva_app app, std::shared_ptr<error_handler> handler)
        : app_(app), handler_(std::move(handler)), next_(std::exchange(this_thread.reporters, this))
    {
    }
    reporter(const reporter&) = delete;
    reporter& operator=(const reporter&) = delete;
    ~reporter();

    /// Collects the error, tells the handler of the application, or prints it.
    /// `is_computed` says that it comes with something that the library computes.
    void report(const call& from, std::string message, bool is_computed = false)
    {
        error what(from, std::move(message));
        if (is_building_) {
            collected_.push_back(std::move(what));
            return;
        }
        // Those that the handler itself makes are printed.
        if (handler_ == nullptr || is_handling_) {
            print(what.what());
            return;
        }
        // While something is computed, the handler could not set a state, and what it
        // made for a row would go with that.
        if (is_computed || this_thread.computed > 0 || this_thread.computations != nullptr) {
            hold(std::move(what));
            return;
        }
        tell_held();
        tell(what);
    }

private:
    void tell(const error& what)
    {
        is_handling_ = true;
        NATIVANE_TRY
        {
            handler_->tell(what);
        }
        NATIVANE_CATCH
        {
            print(("the handler for errors has failed: " + message_of_exception()).c_str());
        }
        is_handling_ = false;
    }

    /// Keeps an error until nothing is computed any more. The handler gets it in the
    /// next turn, or before the next error.
    void hold(error what)
    {
        held_.push_back(std::move(what));
        // If the application ends before, the destructor prints them.
        if (held_.size() == 1)
            nva_app_post(app_, &run_held, this, nullptr);
    }

    static void run_held(void* user_data) noexcept;

    void tell_held()
    {
        // One that the handler makes itself does not call it again.
        while (!held_.empty() && !is_handling_) {
            const error what = std::move(held_.front());
            held_.erase(held_.begin());
            tell(what);
        }
    }

public:

    /// Whether no signal that is made in this place has read what is no input of it.
    bool is_first_at(const std::source_location& place)
    {
        for (const std::source_location& one : told_at_)
            if (one.line() == place.line() && one.column() == place.column()
                && std::string_view(one.file_name()) == place.file_name())
                return false;
        told_at_.push_back(place);
        return true;
    }

    /// The interface is built: returns the errors. Later ones go to the handler.
    std::vector<error> finish()
    {
        is_building_ = false;
        return std::exchange(collected_, {});
    }

    /// That of an application of this thread, or null.
    static reporter* of(nva_app app) noexcept
    {
        reporter* one = this_thread.reporters;
        while (one != nullptr && one->app_ != app)
            one = one->next_;
        return one;
    }

private:
    const nva_app app_;
    std::shared_ptr<error_handler> handler_;
    reporter* next_;
    std::vector<error> collected_;
    std::vector<error> held_;
    std::vector<std::source_location> told_at_;
    bool is_building_ = true;
    bool is_handling_ = false;
};

inline void reporter::run_held(void* user_data) noexcept
{
    // A function of the application is called.
    const in_callback running;
    static_cast<reporter*>(user_data)->tell_held();
}

inline reporter::~reporter()
{
    // The handler would have got these in a turn that has not come.
    for (const error& what : held_)
        print(what.what());
    if (this_thread.told == this)
        this_thread.told = nullptr;
    for (reporter** link = &this_thread.reporters; *link != nullptr; link = &(*link)->next_) {
        if (*link == this) {
            *link = next_;
            break;
        }
    }
}

/// An error that the binding itself has found, without a call of the library.
inline void complain(nva_app app, const call& from, const char* message)
{
    if (reporter* const to = reporter::of(app))
        to->report(from, message);
    else
        print(error(from, message).what());
}

/// Lives as long as functions of an application run that only compute and of which the
/// library does not know that: those that make a key or an order of records.
struct computing {
    explicit computing(nva_app in) noexcept
        : app(in), outer(std::exchange(this_thread.computations, this))
    {
    }
    computing(const computing&) = delete;
    computing& operator=(const computing&) = delete;
    ~computing() { this_thread.computations = outer; }

    /// Whether a change is not possible for that reason, which is reported then, in the
    /// words of the library.
    static bool refuses(nva_app app, const call& from)
    {
        const computing* one = this_thread.computations;
        while (one != nullptr && one->app != app)
            one = one->outer;
        if (one == nullptr)
            return false;
        complain(app, from,
            "nothing can be changed while a signal, a text of a row or an order is computed");
        return true;
    }

    const nva_app app;
    computing* const outer;
};

/// Lives as long as a function of the application computes a signal. What it reads
/// besides the inputs, the signal does not follow.
struct computes_signal {
    computes_signal(nva_app in, const call& given, const nva_signal (&of)[2], bool& told) noexcept
        : app(in), from(given), inputs(of), is_told(told),
          outer(std::exchange(this_thread.functions, this))
    {
    }
    computes_signal(const computes_signal&) = delete;
    computes_signal& operator=(const computes_signal&) = delete;
    ~computes_signal() { this_thread.functions = outer; }

    const nva_app app;
    const call& from;
    const nva_signal (&inputs)[2];
    /// Whether this signal has read something else before.
    bool& is_told;
    computes_signal* const outer;
};

/// Called when the application reads a signal, or records with this one. Reports it if
/// the function of another signal does it that has not got it as an input. Each place that
/// makes signals is told of once.
inline void reads(nva_app app, nva_signal id, const char* wrong)
{
    computes_signal* const by = this_thread.functions;
    if (by == nullptr || by->app != app || by->is_told || id == 0 || id == by->inputs[0]
        || id == by->inputs[1])
        return;
    by->is_told = true;
    // After the end nothing changes, so nothing gets out of date.
    if (reporter* const to = reporter::of(app); to != nullptr && to->is_first_at(by->from.where))
        to->report(by->from, wrong);
}

/// The handler for errors that the library gets.
inline void on_error(void* user_data, nva_status status, nva_bool is_returned) noexcept
{
    auto* const to = static_cast<reporter*>(user_data);
    if (is_returned != 0) {
        // The call that has failed reports it when the library has returned, as
        // it knows its place, and may then make further calls.
        this_thread.told = to;
        return;
    }
    // A function of the application has failed, or a turn.
    const in_callback running;
    const bool was_telling = std::exchange(this_thread.is_telling, true);
    const bool has_failed = status == NVA_ERROR_CALLBACK;
    // A list with too many rows for their height is told of while its rows are
    // computed.
    const bool is_computed
        = has_failed ? this_thread.has_failed_computed : status == NVA_ERROR_LIMIT;
    to->report(has_failed ? this_thread.failed : call{}, nva_last_error_message(), is_computed);
    this_thread.is_telling = was_telling;
}

/// Reports what is wrong with a call that has just failed, to the application
/// if it still can be told. Returns that.
inline reporter* report(nva_status status, const call& from)
{
    reporter* const to = std::exchange(this_thread.told, nullptr);
    if (to != nullptr)
        to->report(from, nva_last_error_message());
    // The library tells nobody of a call on another thread or after the end.
    else if (!this_thread.is_telling || status == NVA_ERROR_THREAD || status == NVA_ERROR_ENDED)
        print(error(from, nva_last_error_message()).what());
    return to;
}

/// Reports the error of a call, if it is one. Whether it is none.
inline bool check(nva_status status, const call& from)
{
    if (status >= 0)
        return true;
    report(status, from);
    return false;
}

/// Says that the callback which is running has failed.
inline void fail(const call& from, std::string_view message) noexcept
{
    this_thread.failed = from;
    this_thread.has_failed_computed = this_thread.computed > 0;
    nva_callback_fail(message.data(), message.size());
}

/// Runs a function of the application inside a callback of the library, which no
/// exception may leave.
template <class F>
void guard(const call& from, F&& run) noexcept
{
    const in_callback running;
    NATIVANE_TRY
    {
        run();
    }
    NATIVANE_CATCH
    {
        fail(from, message_of_exception());
    }
}

/// The same for one that the library of an extension has called, or nobody: the exception
/// is an error of the application. Whether there was none.
template <class F>
bool attempt(nva_app app, const call& from, F&& run) noexcept
{
    const in_callback running;
    // One `return`: without exceptions a second one could not be reached.
    bool is_done = false;
    NATIVANE_TRY
    {
        run();
        is_done = true;
    }
    NATIVANE_CATCH
    {
        complain(app, from, message_of_exception().c_str());
    }
    return is_done;
}

/// A function of the application that the library calls and releases.
template <class F>
struct kept {
    call from;
    F function;
};

template <class T>
void release(void* user_data) noexcept
{
    // Destructors of what the application has given are its code too.
    const in_callback running;
    delete static_cast<T*>(user_data);
}

} // namespace detail
} // namespace nativane

#endif
