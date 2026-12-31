// How an application starts and ends.
// Part of nativane.hpp, which has the documentation.
#ifndef NATIVANE_APP_HPP
#define NATIVANE_APP_HPP

#include <cstdlib>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include "error.hpp"
#include "generated.hpp"

namespace nativane {

/// Why an application did not start, or has not run well. As a truth value,
/// whether there is an error at all, like a `std::error_code`.
class run_error : public std::exception {
public:
    enum class reason {
        /// There is no error.
        none,
        /// The platform cannot run the application, for lack of a display for
        /// example, or has failed, or the id of the application is not valid, or
        /// `run` was called in a callback, or `start` with the library without a screen.
        start,
        /// The function that builds the interface has made wrong calls, which
        /// `errors` has, or has thrown an exception, or both.
        build,
        /// It has not made a window, so that the application would never end.
        no_window,
        /// A turn has failed while the application was running. The handler for
        /// errors has got all of them; this is the first one.
        turn,
    };

    /// No error, for `app::run` and `app::start` to change.
    run_error() = default;

    explicit operator bool() const noexcept { return why_ != reason::none; }
    reason why() const noexcept { return why_; }
    const char* what() const noexcept override { return text_.c_str(); }

    /// The wrong calls, in their order.
    const std::vector<error>& errors() const noexcept { return errors_; }

    /// What the function that builds the interface has thrown, if it has.
    std::exception_ptr thrown() const noexcept { return thrown_; }

private:
    friend class app;

    reason why_ = reason::none;
    std::string text_;
    std::vector<error> errors_;
    std::exception_ptr thrown_;
};

/// An application that `app::start` has started within a program that has the loop.
/// The end of this handle ends the application, as `quit` does, so the program keeps
/// it for as long as the page is to be there. It can be moved, but not copied.
class running {
public:
    /// None.
    running() noexcept = default;
    running(running&& other) noexcept : handle_(std::exchange(other.handle_, 0)) {}
    running& operator=(running&& other) noexcept
    {
        if (this != &other) {
            quit();
            handle_ = std::exchange(other.handle_, 0);
        }
        return *this;
    }
    ~running() { quit(); }

    /// Whether it has not ended yet, which it also does when its last window has
    /// closed. Only the thread of the application is told.
    bool is_running() const noexcept { return detail::reporter::of(handle_) != nullptr; }
    explicit operator bool() const noexcept { return is_running(); }

    /// Ends the application as `ui::quit` does, and at once: the handlers of
    /// `on_closed` have run when this returns. In a handler of the application, or on
    /// another thread, that happens a little later. A program that ends its loop itself
    /// calls it before that, or lets go of the handle, as nothing runs after the loop.
    /// Not for an event of a widget in one of its native hosts, where `ui::quit` does.
    /// Does nothing after the end.
    void quit() noexcept
    {
        if (handle_ != 0 && nva_app_quit_now(handle_) == NVA_ERROR_THREAD)
            nva_app_quit(handle_);
    }

    /// Lets the application go on without this handle, until its last window has
    /// closed, as after the end of the window around it.
    void detach() noexcept { handle_ = 0; }

private:
    friend class app;
    explicit running(nva_app handle) noexcept : handle_(handle) {}

    nva_app handle_ = 0;
};

/// An application: its id, and what it does with errors. `run` shows its
/// interface, and `start` does so within a program that has the loop.
class app {
public:
    /// An application with an id such as "org.example.Notes", by which the
    /// platform knows it. The id has at least two parts with a "." between them.
    /// Each consists of ASCII letters, digits, "_" and "-", and does not begin
    /// with a digit.
    explicit app(std::string id) : id_(std::move(id)) {}

    /// Calls `handler` for each error that arises after the interface was built,
    /// for example to write it to a log: wrong calls, exceptions out of handlers,
    /// and failures of the platform. It may set states and open a `message`.
    ///
    /// An error that arises while a signal, a row of a list, the texts of a table or
    /// a key or order of records is made waits until that is done, as the handler
    /// could not set a state before. It gets it in the next turn, or before the next
    /// error that arises otherwise. The order of errors stays.
    ///
    /// Without a handler they go to stderr. So do those that `handler` itself makes,
    /// also in what it computes, those after the end, and those that still wait then.
    template <class F>
        requires detail::handler_of<F, const error&>
    app& on_error(F&& handler)
    {
        on_error_ = std::make_shared<detail::error_handler_of<std::decay_t<F>>>(
            std::forward<F>(handler));
        return *this;
    }

    /// Builds the interface with `build`, which gets a `ui`, shows it, and runs
    /// until the last window has closed. Returns what `main` returns: 0, or 1 if
    /// the application could not start or has not run well, which it has then
    /// said on stderr.
    ///
    /// Nothing is shown if the interface could not be built. The error lists
    /// every wrong call that `build` has made, and the exception that has left it.
    ///
    /// Code after `run` is not portable: where the platform owns the loop, as a
    /// browser does, `run` returns at once and the application goes on. What
    /// belongs to the end belongs in `on_closed` of the window.
    ///
    /// It cannot be called in a handler, a posted function, or another function
    /// that the application has given to the binding and that runs from the loop
    /// or from a call, such as that of `map`. Then `build` does not run.
    template <class F>
        requires detail::callable<F, ui>
    [[nodiscard]] int run(F&& build)
    {
        run_error error;
        const int status = run(std::forward<F>(build), error);
        // The handler for errors was told of that of a turn.
        if (error && error.why() != run_error::reason::turn)
            detail::print(error.what());
        return status;
    }

    /// The same, but instead of writing to stderr it gives the error to a program
    /// that shows it in another way.
    template <class F>
        requires detail::callable<F, ui>
    int run(F&& build, run_error& error)
    {
        error = {};
        // The library would refuse to run it there, and then to release it.
        if (detail::this_thread.callbacks > 0)
            return fail(error, run_error::reason::start,
                "run was called in a callback, such as a handler or a posted function");
        const nva_app handle = nva_app_new(NVA_ABI_VERSION, id_.data(), id_.size());
        return is_built(handle, build, error) ? show(handle, &nva_app_run, error) : EXIT_FAILURE;
    }

    /// Builds the interface within a program that has windows and a loop of its own,
    /// and returns. The program gets the widget of a window with `window::widget`, for
    /// which it includes the header of the platform, such as <nativane/gtk.hpp>, and puts
    /// it where it likes:
    ///
    ///     auto settings = nativane::app("org.example.Files").start([=](nativane::ui ui) {
    ///         auto window = ui.window().child(ui.checkbox().text("Show hidden files"));
    ///         gtk_stack_add_child(stack, window.widget());
    ///     });
    ///
    /// The loop of the program runs the application, until its last window has closed, as
    /// after the end of the window around it, or until the handle that this returns
    /// ends. So keep that, or call its `detach`.
    ///
    /// The errors are those of `run`, and are written to stderr. The handle is empty
    /// then. Those of turns go to the handler for errors alone. It may be called in a
    /// handler of another application.
    template <class F>
        requires detail::callable<F, ui>
    [[nodiscard]] running start(F&& build)
    {
        run_error error;
        running started = start(std::forward<F>(build), error);
        if (error)
            detail::print(error.what());
        return started;
    }

    /// The same, but instead of writing to stderr it gives the error to a program
    /// that shows it in another way.
    template <class F>
        requires detail::callable<F, ui>
    [[nodiscard]] running start(F&& build, run_error& error)
    {
        error = {};
        const nva_app handle = nva_app_new_within(NVA_ABI_VERSION, id_.data(), id_.size());
        if (is_built(handle, build, error) && show(handle, &nva_app_start, error) == EXIT_SUCCESS)
            return running(handle);
        return running();
    }

private:
    /// Whether `build` has built the interface of a new application, which else has
    /// ended.
    template <class F>
    bool is_built(nva_app handle, F& build, run_error& error)
    {
        if (handle == 0) {
            fail(error, run_error::reason::start, nva_last_error_message());
            return false;
        }
        // The library owns it from here on.
        auto* const reporter = new detail::reporter(handle, on_error_);
        nva_app_on_error(handle, &detail::on_error, reporter, &detail::release<detail::reporter>);
#ifdef __OBJC__
        // With ARC, `window::widget` puts a reference to the view into the pool. That of the
        // program may last until the end of `main`, and the page would last with it.
        @autoreleasepool {
#endif
        NATIVANE_TRY
        {
            build(ui(handle));
        }
        NATIVANE_CATCH
        {
            error.thrown_ = std::current_exception();
            error.text_ = "\n  " + detail::message_of_exception();
        }
#ifdef __OBJC__
        }
#endif
        std::vector<nativane::error> errors = reporter->finish();
        if (errors.empty() && error.thrown_ == nullptr)
            return true;
        nva_app_destroy(handle);
        std::string lines;
        for (const auto& one : errors)
            lines.append("\n  ").append(one.what());
        lines += error.text_;
        error.errors_ = std::move(errors);
        fail(error, run_error::reason::build, lines.c_str());
        return false;
    }

    static int fail(run_error& error, run_error::reason why, const char* message)
    {
        error.why_ = why;
        switch (why) {
        case run_error::reason::start:
            error.text_ = "the application cannot start: ";
            break;
        case run_error::reason::turn:
            error.text_ = "the application has failed: ";
            break;
        default:
            error.text_ = "the interface cannot be built:";
        }
        error.text_ += message;
        return EXIT_FAILURE;
    }

    static int show(nva_app handle, nva_status (*function)(nva_app), run_error& error)
    {
        switch (function(handle)) {
        case NVA_OK:
            return EXIT_SUCCESS;
        case NVA_ERROR_INTERFACE:
            return fail(error, run_error::reason::no_window,
                " it has no window: make one with ui.window()");
        case NVA_ERROR_TURN:
            return fail(error, run_error::reason::turn, nva_last_error_message());
        default:
            return fail(error, run_error::reason::start, nva_last_error_message());
        }
    }

    std::string id_;
    std::shared_ptr<detail::error_handler> on_error_;
};

} // namespace nativane

#endif
