// What does not compile, checked by the compiler: each line says whether an
// expression is possible. Next to each that is not stands one that is, so that a
// name that is gone cannot make a check pass. When it runs it does nothing.

#include <nativane.hpp>

#include <array>
#include <cstddef>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

using namespace std::string_literals;
using namespace std::string_view_literals;

namespace {

#define POSSIBLE(...) static_assert([](auto u) { return requires { __VA_ARGS__; }; }(any_ui{}))
#define IMPOSSIBLE(...) static_assert([](auto u) { return !requires { __VA_ARGS__; }; }(any_ui{}))

// `requires` only asks inside a template, so `u.ui()` depends on a parameter.
struct any_ui {
    static nativane::ui ui();
};

struct text_like {
    operator std::string_view() const { return "x"; } // NOLINT
};
struct truth_like {
    explicit operator bool() const { return true; }
};
enum class other { start = 101 };
struct no_equality {
    int n;
};
struct file {
    std::string name;
    int size = 0;
    no_equality unordered{0};
};

void test()
{
    // Names.
    POSSIBLE(u.ui().label().text("a"));
    IMPOSSIBLE(u.ui().label().title("a"));
    IMPOSSIBLE(u.ui().gauge());

    // Events, and what their handlers get and return.
    POSSIBLE(u.ui().button().on_click([] {}));
    IMPOSSIBLE(u.ui().label().on_click([] {}));
    IMPOSSIBLE(u.ui().button().on_click([](int) {}));
    IMPOSSIBLE(u.ui().button().on_click([] { return true; }));
    IMPOSSIBLE(u.ui().button().on_click(nullptr));
    POSSIBLE(u.ui().text_input().on_change([](std::string) {}));
    POSSIBLE(u.ui().text_input().on_change([](const std::string&) {}));
    POSSIBLE(u.ui().text_input().on_change([](std::string_view) {}));
    IMPOSSIBLE(u.ui().text_input().on_change([](std::string&) {}));
    IMPOSSIBLE(u.ui().text_input().on_change([](int) {}));
    IMPOSSIBLE(u.ui().text_input().on_change([] {}));
    POSSIBLE(u.ui().checkbox().on_change([](bool) {}));
    IMPOSSIBLE(u.ui().checkbox().on_change([](std::string) {}));
    POSSIBLE(u.ui().button().on_click([p = std::make_unique<int>(1)] {}));

    // Children.
    POSSIBLE(u.ui().column().child(u.ui().label()));
    IMPOSSIBLE(u.ui().column().child(u.ui().window()));
    IMPOSSIBLE(u.ui().button().child(u.ui().label()));
    IMPOSSIBLE(u.ui().column().child("text"));
    IMPOSSIBLE(u.ui().column().child(1));
    POSSIBLE(u.ui().column().children({u.ui().label(), u.ui().button()}));
    POSSIBLE(u.ui().column().children(std::vector<nativane::label>()));
    IMPOSSIBLE(u.ui().column().children(std::vector<nativane::window>()));
    IMPOSSIBLE(u.ui().window().children({u.ui().label(), u.ui().button()}));
    POSSIBLE(u.ui().label().detach());
    IMPOSSIBLE(u.ui().window().detach());
    POSSIBLE(u.ui().window().close());
    IMPOSSIBLE(u.ui().label().close());
    POSSIBLE(u.ui().button().focus());
    IMPOSSIBLE(u.ui().label().focus());
    POSSIBLE(u.ui().label().scroll_into_view());
    IMPOSSIBLE(u.ui().window().scroll_into_view());
    POSSIBLE(u.ui().label().context_menu(u.ui().menu()));
    POSSIBLE(u.ui().label().remove_context_menu());
    IMPOSSIBLE(u.ui().label().context_menu(u.ui().menu_item()));
    IMPOSSIBLE(u.ui().window().context_menu(u.ui().menu()));
    IMPOSSIBLE(u.ui().menu_item().context_menu(u.ui().menu()));
    POSSIBLE(u.ui().label().names(u.ui().text_input()));
    IMPOSSIBLE(u.ui().label().names(u.ui().window()));
    IMPOSSIBLE(u.ui().label().names("city"));
    IMPOSSIBLE(u.ui().button().names(u.ui().text_input()));
    IMPOSSIBLE(u.ui().scroll_view().children({u.ui().label(), u.ui().button()}));

    // Owners: a window and a dialog, but no message.
    POSSIBLE(u.ui().dialog().open(u.ui().window()));
    POSSIBLE(u.ui().message().open(u.ui().dialog()));
    IMPOSSIBLE(u.ui().dialog().open(u.ui().message()));
    IMPOSSIBLE(u.ui().message().open(u.ui().message()));

    // Text.
    POSSIBLE(u.ui().label().text("a"s));
    POSSIBLE(u.ui().label().text("a"sv));
    POSSIBLE(u.ui().label().text(text_like()));
    IMPOSSIBLE(u.ui().label().text(12));
    IMPOSSIBLE(u.ui().label().text(0));
    IMPOSSIBLE(u.ui().label().text('a'));
    IMPOSSIBLE(u.ui().label().text(true));
    IMPOSSIBLE(u.ui().label().text(nullptr));
    IMPOSSIBLE(u.ui().label().text(L"a"));

    // Truth values.
    POSSIBLE(u.ui().label().visible(true));
    IMPOSSIBLE(u.ui().label().visible("false"));
    IMPOSSIBLE(u.ui().label().visible(1));
    IMPOSSIBLE(u.ui().label().visible(nullptr));
    IMPOSSIBLE(u.ui().label().visible(truth_like()));
    IMPOSSIBLE(u.ui().label().visible(std::make_unique<int>(1)));

    // Numbers.
    POSSIBLE(u.ui().row().gap(8));
    POSSIBLE(u.ui().row().gap(8.5F));
    POSSIBLE(u.ui().row().gap(std::size_t(8)));
    IMPOSSIBLE(u.ui().row().gap("8"));
    IMPOSSIBLE(u.ui().row().gap(true));
    IMPOSSIBLE(u.ui().row().gap('8'));
    IMPOSSIBLE(u.ui().row().gap(nativane::length::auto_));
    POSSIBLE(u.ui().row().width(nativane::length::auto_));
    POSSIBLE(u.ui().row().width(8));
    IMPOSSIBLE(u.ui().row().width(false));
    IMPOSSIBLE(u.ui().row().width(nativane::insets{}));
    POSSIBLE(u.ui().row().padding(8));
    POSSIBLE(u.ui().row().padding(nativane::insets{1, 2, 3, 4}));
    POSSIBLE(u.ui().row().padding(nativane::insets{.left = 8}));
    IMPOSSIBLE(u.ui().row().padding("8"));

    // Enums.
    POSSIBLE(u.ui().row().align(nativane::align::start));
    IMPOSSIBLE(u.ui().row().align(nativane::justify::start));
    IMPOSSIBLE(u.ui().row().align(other::start));
    IMPOSSIBLE(u.ui().row().align(101));
    POSSIBLE(u.ui().row().align_self(nativane::align_self::auto_));

    // Lists of texts.
    POSSIBLE(u.ui().select().options({"A4", "Letter"}));
    POSSIBLE(u.ui().select().options({"A4"}));
    POSSIBLE(u.ui().select().options({}));
    POSSIBLE(u.ui().select().options({std::string("A4"), static_cast<const char*>("Letter")}));
    POSSIBLE(u.ui().select().options({std::vector<std::string>{"A4"}}));
    POSSIBLE(u.ui().select().options(std::vector<std::string>{"A4"}));
    POSSIBLE(u.ui().select().options(std::vector<const char*>{"A4"}));
    POSSIBLE(u.ui().select().options(std::array<std::string_view, 1>{"A4"}));
    POSSIBLE(u.ui().select().options(u.ui().state(std::vector<std::string>{"A4"})));
    IMPOSSIBLE(u.ui().select().options("A4"));
    IMPOSSIBLE(u.ui().select().options(std::string("A4")));
    IMPOSSIBLE(u.ui().select().options(std::vector<int>{1}));
    IMPOSSIBLE(u.ui().select().options({1, 2}));
    IMPOSSIBLE(u.ui().select().options({nullptr}));
    IMPOSSIBLE(u.ui().select().options(u.ui().state("A4")));
    IMPOSSIBLE(u.ui().label().text({"A4", "Letter", "Legal"}));

    // Signals.
    POSSIBLE(u.ui().label().text(u.ui().state("a")));
    POSSIBLE(u.ui().label().visible(u.ui().state(true)));
    POSSIBLE(u.ui().row().width(u.ui().state(8)));
    IMPOSSIBLE(u.ui().label().text(u.ui().state(12)));
    IMPOSSIBLE(u.ui().label().visible(u.ui().state("a")));
    IMPOSSIBLE(u.ui().label().visible(u.ui().state(1)));
    IMPOSSIBLE(u.ui().row().gap(u.ui().state(true)));
    IMPOSSIBLE(u.ui().label().text(std::optional("a"s)));
    POSSIBLE(u.ui().state(1).map([](int n) { return n; }).get());
    IMPOSSIBLE(u.ui().state(1).map([](std::string s) { return s; }));
    IMPOSSIBLE(u.ui().state(1).map([](int n) { return n; }).set(1));
    POSSIBLE(u.ui().state(1).combine(u.ui().state("a"), [](int n, const std::string&) { return n; }));
    IMPOSSIBLE(u.ui().state(1).combine(u.ui().state("a"), [](int n, int) { return n; }));

    // States.
    POSSIBLE(u.ui().state(true).set(false));
    IMPOSSIBLE(u.ui().state(true).set("false"));
    IMPOSSIBLE(u.ui().state(true).set(0));
    IMPOSSIBLE(u.ui().state(1).set("1"));
    POSSIBLE(u.ui().state("a").set("b"));
    // A number is no text, and `nullptr` is none.
    POSSIBLE(u.ui().state("a").set("b"s));
    POSSIBLE(u.ui().state("a").set({}));
    // Only when it runs can a null pointer of this type be noticed.
    POSSIBLE(u.ui().state("a").set(static_cast<const char*>(nullptr)));
    IMPOSSIBLE(u.ui().state("a").set(0));
    IMPOSSIBLE(u.ui().state("a").set(NULL));
    IMPOSSIBLE(u.ui().state("a").set(nullptr));
    IMPOSSIBLE(u.ui().state("a").set(1.5));
    IMPOSSIBLE(u.ui().state("a").set(true));
    POSSIBLE(u.ui().template state<std::string>("a"));
    POSSIBLE(u.ui().template state<std::string>("a"s));
    POSSIBLE(u.ui().template state<std::string>({}));
    POSSIBLE(u.ui().template state<double>(0));
    IMPOSSIBLE(u.ui().template state<std::string>(0));
    IMPOSSIBLE(u.ui().template state<std::string>(NULL));
    IMPOSSIBLE(u.ui().template state<std::string>(nullptr));
    IMPOSSIBLE(u.ui().template state<const char*>(0));
    IMPOSSIBLE(u.ui().template state<const char*>(nullptr));
    POSSIBLE(u.ui().state(1).update([](int& n) { ++n; }));
    POSSIBLE(u.ui().state(1).update([](auto& n) { ++n; }));
    // These would change a copy.
    IMPOSSIBLE(u.ui().state(1).update([](int n) { ++n; (void)n; }));
    IMPOSSIBLE(u.ui().state(1).update([](int n) { return n + 1; }));
    POSSIBLE(u.ui().state(std::make_unique<int>(1)).set(nullptr));
    IMPOSSIBLE(u.ui().state(std::make_unique<int>(1)).get());

    // Records: a key that is a text, and a text for each column.
    const auto same = [](int) { return "key"; };
    const auto words = [](const auto& all) { return std::to_string(all.size()); };
    POSSIBLE(u.ui().records({1, 2}, same));
    POSSIBLE(u.ui().template records<int>({}, same));
    POSSIBLE(u.ui().records(std::vector{1, 2}, same));
    POSSIBLE(u.ui().records(std::array{1, 2}, same));
    POSSIBLE(u.ui().records(std::vector<file>{}, &file::name));
    // A key that is no text has an overload of its own, which only says so: the
    // call is possible here, and tests/wrong_key.cpp is what does not compile.
    static_assert(nativane::detail::key_of_no_text<int file::*, file>);
    static_assert(nativane::detail::key_of_no_text<int (*)(int), int>);
    static_assert(!nativane::detail::key_of_no_text<std::string file::*, file>);
    static_assert(!nativane::detail::key_of_no_text<const char* (*)(int), int>);
    static_assert(!nativane::detail::key_of_no_text<std::string_view (*)(int), int>);
    IMPOSSIBLE(u.ui().records({1, 2}, [](std::string) { return "key"; }));
    IMPOSSIBLE(u.ui().records(1, same));
    IMPOSSIBLE(u.ui().records({true, false}, [](bool) { return "key"; }));
    POSSIBLE(u.ui().records({1, 2}, same).get("1"));
    POSSIBLE(u.ui().records({1, 2}, same).get("1"s));
    POSSIBLE(u.ui().records({1, 2}, same).get("1"sv));
    IMPOSSIBLE(u.ui().records({1, 2}, same).get(1));
    IMPOSSIBLE(u.ui().records({1, 2}, same).get(nullptr));
    POSSIBLE(u.ui().records({1, 2}, same).put(1));
    IMPOSSIBLE(u.ui().records({1, 2}, same).put("1"));
    POSSIBLE(u.ui().records({1, 2}, same).update("1", [](int& n) { ++n; }));
    // These would change a copy.
    IMPOSSIBLE(u.ui().records({1, 2}, same).update("1", [](int n) { ++n; (void)n; }));
    IMPOSSIBLE(u.ui().records({1, 2}, same).update("1", [](int n) { return n + 1; }));
    POSSIBLE(u.ui().records({file{}}, &file::name).sort_by(&file::size));
    POSSIBLE(u.ui().records({file{}}, &file::name).sort_by([](const file& f) { return f.size; }));
    POSSIBLE(u.ui().records({file{}}, &file::name).sort_by(
        [](const file& a, const file& b) { return a.size < b.size; }));
    IMPOSSIBLE(u.ui().records({file{}}, &file::name).sort_by(&file::unordered));
    IMPOSSIBLE(u.ui().records({file{}}, &file::name).sort_by([] { return 1; }));
    POSSIBLE(u.ui().label().text(u.ui().records({1, 2}, same).map(words)));
    IMPOSSIBLE(u.ui().label().text(u.ui().records({1, 2}, same)));
    IMPOSSIBLE(u.ui().records({1, 2}, same).map([](std::vector<int>& all) { return all.size(); }));
    // The keys as a Table gives them.
    POSSIBLE(u.ui().label().text(
        u.ui().records({1, 2}, same).selected(u.ui().state(std::vector<std::string>{})).map(words)));
    IMPOSSIBLE(u.ui().records({1, 2}, same).selected(u.ui().state("a"s)));
    IMPOSSIBLE(u.ui().records({1, 2}, same).selected(std::vector<std::string>{}));
    POSSIBLE(u.ui().table().records(
        u.ui().records({1, 2}, same), [](int) { return std::vector{"a", "b"}; }));
    POSSIBLE(u.ui().table().records(
        u.ui().records({1, 2}, same), [](int) { return std::array{"a"s, "b"s}; }));
    IMPOSSIBLE(u.ui().table().records(u.ui().records({1, 2}, same), [](int) { return "a"; }));
    IMPOSSIBLE(u.ui().table().records(
        u.ui().records({1, 2}, same), [](int n) { return std::vector{n}; }));
    IMPOSSIBLE(u.ui().table().records(std::vector{1, 2}, [](int) { return std::vector{"a"}; }));
    IMPOSSIBLE(u.ui().column().records(
        u.ui().records({1, 2}, same), [](int) { return std::vector{"a"}; }));
    POSSIBLE(u.ui().table().scroll_to("a"));
    IMPOSSIBLE(u.ui().table().scroll_to(1));
    // Without a copy there is no `get`, `selected` or `update`.
    const auto held = [](const std::unique_ptr<int>&) { return "key"; };
    POSSIBLE(u.ui().template records<std::unique_ptr<int>>({}, held).put(nullptr));
    IMPOSSIBLE(u.ui().template records<std::unique_ptr<int>>({}, held).get("a"));
    IMPOSSIBLE(u.ui().template records<std::unique_ptr<int>>({}, held).selected(
        u.ui().state(std::vector<std::string>{})));
    IMPOSSIBLE(u.ui().template records<std::unique_ptr<int>>({}, held).update(
        "a", [](std::unique_ptr<int>&) {}));

    // Work for the thread of the application.
    POSSIBLE(u.ui().post([] {}));
    IMPOSSIBLE(u.ui().post([] { return 1; }));
    IMPOSSIBLE(u.ui().post(1));
    POSSIBLE(u.ui().copy_text("a"sv));
    IMPOSSIBLE(u.ui().copy_text(1));
    IMPOSSIBLE(u.ui().copy_text(nullptr));
    POSSIBLE(u.ui().paste_text([](const std::string&) {}));
    IMPOSSIBLE(u.ui().paste_text([] {}));
    IMPOSSIBLE(u.ui().paste_text([](int) {}));

    // A row of a list: a function of the signal of its record, which returns a node
    // that can be in another one.
    const auto records = [](auto ui) { return ui.records({1, 2}, [](int) { return "key"; }); };
    POSSIBLE(u.ui().list().records(records(u.ui()),
        [](nativane::signal<int>) -> nativane::label { throw 1; }));
    POSSIBLE(u.ui().list().records(records(u.ui()),
        [](const nativane::signal<int>&) -> nativane::child { throw 1; }));
    POSSIBLE(u.ui().list().records(records(u.ui()), [](auto) -> nativane::row { throw 1; }));
    // Not the record itself, nor the signal of another type of record.
    IMPOSSIBLE(u.ui().list().records(records(u.ui()), [](int) -> nativane::label { throw 1; }));
    IMPOSSIBLE(u.ui().list().records(records(u.ui()),
        [](nativane::signal<std::string>) -> nativane::label { throw 1; }));
    // A row is one node, and no window.
    IMPOSSIBLE(u.ui().list().records(records(u.ui()), [](nativane::signal<int>) {}));
    IMPOSSIBLE(u.ui().list().records(records(u.ui()), [](auto) -> nativane::window { throw 1; }));
    IMPOSSIBLE(u.ui().list().records(records(u.ui()), [](auto) -> std::string { throw 1; }));
    // The signal of a row has a copy of its record.
    IMPOSSIBLE(u.ui().list().records(
        u.ui().records(std::vector<std::unique_ptr<int>>{}, [](const auto&) { return "key"; }),
        [](auto) -> nativane::label { throw 1; }));
    IMPOSSIBLE(u.ui().table().records(records(u.ui()), [](auto) -> nativane::label { throw 1; }));
    // A widget of the platform needs the header for it. tests/gtk.cpp has it.
    POSSIBLE(u.ui().native_host().grow(1));
    IMPOSSIBLE(u.ui().native_host().content(nullptr));
    // It gets the value, as a handler does, and gives nothing back.
    POSSIBLE(u.ui().native_host().follow(u.ui().state(1), [](double) {}));
    POSSIBLE(u.ui().native_host().follow(u.ui().state("a"), [](const std::string&) {}).grow(1));
    IMPOSSIBLE(u.ui().native_host().follow(1, [](int) {}));
    IMPOSSIBLE(u.ui().native_host().follow(u.ui().state(1), [] {}));
    IMPOSSIBLE(u.ui().native_host().follow(u.ui().state(1), [](const std::string&) {}));
    IMPOSSIBLE(u.ui().native_host().follow(u.ui().state(1), [](int& n) { n = 2; }));
    IMPOSSIBLE(u.ui().native_host().follow(u.ui().state(1), [](int n) { return n; }));
    IMPOSSIBLE(u.ui().label().follow(u.ui().state(1), [](int) {}));
}

using nativane::detail::has_equality;
using nativane::detail::stored_t;

// Text is kept, not pointed to.
static_assert(std::is_same_v<stored_t<const char*>, std::string>);
static_assert(std::is_same_v<stored_t<std::string_view>, std::string>);
static_assert(std::is_same_v<stored_t<const std::string&>, std::string>);
static_assert(std::is_same_v<stored_t<const int&>, int>);

// A container has == only if its elements have.
static_assert(has_equality<std::vector<int>>::value);
static_assert(has_equality<std::optional<nativane::window>>::value);
static_assert(!has_equality<no_equality>::value);
static_assert(!has_equality<std::vector<no_equality>>::value);
static_assert(!has_equality<std::vector<std::pair<int, no_equality>>>::value);
static_assert(!has_equality<std::vector<std::tuple<no_equality>>>::value);

} // namespace

/// Part of the program `behaviour`, so that two files with the headers are linked
/// into one program.
void types();
void types()
{
    test();
}
