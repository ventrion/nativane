// What the tests of the binding share.
#ifndef NATIVANE_TEST_SUPPORT_HPP
#define NATIVANE_TEST_SUPPORT_HPP

#include <nativane.hpp>

#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <unistd.h>

extern "C" {
// Does what a user does, such as "click". See crates/nativane-ffi/tests/c/support.h.
nva_status nva_test_perform(nva_node node, const char* action);
const char* nva_test_property(nva_node node, const char* name);
const char* nva_test_rows(nva_node table);
nva_bool nva_test_is_unfinished(nva_node node);
}

#define CHECK(condition)                                                              \
    do {                                                                              \
        if (!(condition)) {                                                           \
            std::fprintf(stderr, "%s:%d: not true: %s\n", __FILE__, __LINE__, #condition); \
            std::exit(1);                                                             \
        }                                                                             \
    } while (false)

#define CHECK_EQUAL(found, expected) check_equal(found, expected, __FILE__, __LINE__)

inline void check_equal(const std::string& found, const std::string& expected, const char* file,
    int line)
{
    if (found == expected)
        return;
    std::fprintf(stderr, "%s:%d:\nfound:    %s\nexpected: %s\n", file, line, found.c_str(),
        expected.c_str());
    std::exit(1);
}

inline std::string text_of(nativane::label label)
{
    const std::string shown = nva_test_property(label.handle(), "text");
    // String("...")
    return shown.substr(8, shown.size() - 10);
}

inline void perform(nva_node node, const char* action)
{
    if (nva_test_perform(node, action) != NVA_OK) {
        std::fprintf(stderr, "no %s: %s\n", action, nva_last_error_message());
        std::exit(1);
    }
}

inline void click(nativane::button button)
{
    perform(button.handle(), "click");
}

using steps = std::vector<std::function<void()>>;

/// Runs one step in each turn, so that the effect of one is there for the next,
/// and then ends the application, also after one that throws.
inline void run_from(nativane::ui ui, std::shared_ptr<steps> all, std::size_t next)
{
    ui.post([=] {
        if (next == all->size())
            return ui.quit();
        // Afterwards, as the user can do nothing while work is waiting.
        const std::shared_ptr<void> then(nullptr, [=](void*) { run_from(ui, all, next + 1); });
        (*all)[next]();
    });
}

inline void run_steps(nativane::ui ui, steps all)
{
    // The user can act only on what the first turn has shown.
    all.insert(all.begin(), [] {});
    run_from(ui, std::make_shared<steps>(std::move(all)), 0);
}

/// "column.gap: ..." and so on, without the places.
using messages = std::shared_ptr<std::vector<std::string>>;

/// Runs an interface. All later errors go to the list that is returned.
template <class F>
messages run(F build)
{
    auto told = std::make_shared<std::vector<std::string>>();
    nativane::app app("org.example.Test");
    app.on_error([=](const nativane::error& error) {
        told->push_back(std::string(error.type()) + "." + error.method() + ": " + error.message());
    });
    CHECK(app.run(build) == 0);
    return told;
}

/// What `work` writes to stderr.
template <class F>
std::string printed(F work)
{
    std::fflush(stderr);
    std::FILE* const file = std::tmpfile();
    CHECK(file != nullptr);
    const int before = dup(STDERR_FILENO);
    dup2(fileno(file), STDERR_FILENO);
    work();
    std::fflush(stderr);
    dup2(before, STDERR_FILENO);
    close(before);
    std::rewind(file);
    std::string all;
    for (int c = std::fgetc(file); c != EOF; c = std::fgetc(file))
        all += static_cast<char>(c);
    std::fclose(file);
    return all;
}

/// Counts the copies of what a function has captured. On the heap, so that a use
/// after the release is found.
struct token {
    explicit token(std::shared_ptr<int> count) : live(std::move(count)), own(new int(1)) { ++*live; }
    token(const token& other) : live(other.live), own(new int(1)) { ++*live; }
    token(token&& other) noexcept : live(std::move(other.live)), own(std::move(other.own)) {}
    token& operator=(token other) noexcept
    {
        live.swap(other.live);
        own.swap(other.own);
        return *this;
    }
    ~token()
    {
        if (live)
            --*live;
    }
    void use() const { CHECK(*own == 1); }

    std::shared_ptr<int> live;
    std::unique_ptr<int> own;
};

#define RUN(test)                     \
    do {                              \
        std::puts("  " #test);        \
        std::fflush(stdout);          \
        test();                       \
    } while (false)

#endif
