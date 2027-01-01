// The rules of the pen in C++, as section 11 of the architecture document has them, with the
// library in stand_in.c. The argument is the directory with glide.txt.
#include <nativane_canvas.hpp>

#include "stand_in.h"

#include <clocale>
#include <fstream>
#include <limits>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

#include "../../../bindings/cpp/tests/support.hpp"

namespace {

using nativane_canvas::brush;
using nativane_canvas::canvas;
using nativane_canvas::color;
using nativane_canvas::pen;
using nativane_canvas::rect;

std::string directory;

std::vector<double> numbers()
{
    const double* first = nullptr;
    const std::size_t count = nativane_canvas_test_numbers(&first);
    return {first, first + count};
}

std::string text()
{
    const char* first = nullptr;
    const std::size_t size = nativane_canvas_test_text(&first);
    return first == nullptr ? "" : std::string(first, size);
}

/// How often it was drawn and tried since the last question.
bool was(int drawn, int tried)
{
    const int now_drawn = nativane_canvas_test_drawn(), now_tried = nativane_canvas_test_tried();
    if (now_drawn == drawn && now_tried == tried)
        return true;
    std::fprintf(stderr, "drawn %d and tried %d\n", now_drawn, now_tried);
    return false;
}

/// Counts from now on.
void count_anew()
{
    nativane_canvas_test_drawn();
    nativane_canvas_test_tried();
    nativane_canvas_test_animated();
}

/// Runs an interface, whose errors come as "line type.method: message", all in this file.
template <class F>
std::vector<std::string> errors(F build)
{
    nativane_canvas_test_view(300, 150, 0, 0);
    count_anew();
    std::vector<std::string> told;
    nativane::app app("org.example.Test");
    app.on_error([&](const nativane::error& error) {
        CHECK(std::string(error.where().file_name()).ends_with("pen.cpp"));
        told.push_back(std::to_string(error.where().line()) + " " + error.type() + "."
            + error.method() + ": " + error.message());
    });
    CHECK(app.run(build) == 0);
    return told;
}

void it_draws_when_something_has_changed_and_not_else()
{
    const auto told = errors([](nativane::ui ui) {
        const auto value = ui.state(1.0), other = ui.state(1.0);
        const auto chosen = ui.state(std::string("a"));
        const auto node = canvas(ui, value, [](pen& pen, double now) {
            const bool is_chosen = pen.part("a", "", {});
            pen.fill(color::text).circle(is_chosen ? 1 : 0, pen.width(), now);
        });
        ui.window().child(node.value(chosen).on_change([=](std::string name) { chosen.set(name); }));
        const auto shown = [] {
            const auto all = numbers();
            return std::vector<double>(all.end() - 3, all.end());
        };
        run_steps(ui, {
            [=] {
                CHECK((shown() == std::vector<double>{1, 300, 1}));
                // The value, and then the chosen part, which is a signal too.
                CHECK(was(2, 0));
                value.set(1);
                other.set(2);
                chosen.set("a");
                nativane_canvas_test_frame(0);
            },
            [=] {
                CHECK(was(0, 0));
                value.set(5);
                value.set(2);
            },
            [=] {
                CHECK(was(1, 0) && shown()[2] == 2);
                // The size is another one, and it is drawn before the picture comes.
                nativane_canvas_test_view(200, 100, 0, 0);
                nativane_canvas_test_frame(1);
                CHECK(was(1, 0) && shown()[1] == 200);
                // The user chooses, which is seen before the application knows.
                nativane_canvas_test_choose("b");
                CHECK(shown()[0] == 0 && chosen.get() == "a");
            },
            [=] {
                CHECK(was(1, 0) && chosen.get() == "b");
                chosen.set("a");
            },
            [=] {
                CHECK(was(1, 0) && shown()[0] == 1);
                node.destroy();
                value.set(3);
            },
            [] { CHECK(was(0, 0)); },
        });
    });
    CHECK(told.empty());
}

// A role cannot be built by hand, so that there is no colour that is none.
static_assert(!std::is_default_constructible_v<color>);
static_assert(!std::is_constructible_v<color, double, std::uint32_t, std::uint32_t>);
static_assert(!std::is_aggregate_v<color>);

void a_brush_that_is_kept_does_nothing_in_a_later_drawing()
{
    const auto told = errors([](nativane::ui ui) {
        const auto value = ui.state(0);
        const auto kept = std::make_shared<std::optional<brush>>();
        ui.window().child(canvas(ui, value, [kept](pen& pen, int now) {
            if (now == 0) {
                kept->emplace(pen.fill(color::text));
                return;
            }
            (*kept)->circle(1, 1, 1);
            (*kept)->circle(std::nan(""), 1, 1);
        }));
        run_steps(ui, {
            [=] {
                count_anew();
                value.set(1);
            },
            [] { CHECK(was(1, 0) && numbers().empty()); },
        });
    });
    CHECK(told.empty());
}

void a_drawing_has_every_shape_with_its_paint()
{
    const auto told = errors([](nativane::ui ui) {
        const auto node = canvas(ui, ui.state(0), [](pen& pen, int) {
            pen.fill(color::accent).rect({1, 2, 3, 4});
            pen.stroke(color::own(0x1c71d8, 0xffffff).opacity(0.5), 2).round_rect({1, 2, 3, 4}, 5);
            pen.stroke(color::muted, -1).polyline({{1, 2}, {3, 4}});
            pen.fill(color::background).polygon({{1, 2}});
            pen.fill(color::separator).text(1, 2, "\u00e4");
            pen.text_size(20);
            CHECK(pen.measure("two").width == 60 && pen.measure("two").height == 20);
            // The size of the pen within the call of a shape.
            pen.fill(color::text).text(pen.width() - 10, pen.height(), "b");
            pen.part("name", "words", {1, 2, 3, 4});
            // What comes of itself in a small window shows nothing.
            pen.fill(color::text.opacity(7)).round_rect({0, 0, -8, -1}, -1);
            pen.fill(color::text).circle(16777216, 0, -1);
            // Of any size, as it is no place.
            CHECK(pen.glide("sold", 1e300, 0.2) == 1e300);
        });
        ui.window().child(node);
        run_steps(ui, {[] {
            const double blue = 0x1c71d8ff, white = 0xffffffff;
            const std::vector<double> expected{
                1, -1, -1, 1, -1, 1, 2, 3, 4,          //
                2, blue, white, 0.5, 2, 1, 2, 3, 4, 5, //
                4, -3, -3, 1, 0, 2, 1, 2, 3, 4,        //
                5, -4, -4, 1, -1, 1, 1, 2,             //
                6, -5, -5, 1, -1, 1, 2, 0, 2,          //
                6, -2, -2, 1, -1, 290, 150, 20, 1,     //
                7, 4, 5, 1, 2, 3, 4,                   //
                2, -2, -2, 7, -1, 0, 0, -8, -1, -1,    //
                3, -2, -2, 1, -1, 16777216, 0, -1,
            };
            CHECK(numbers() == expected);
            CHECK_EQUAL(text(), "\u00e4bnamewords");
        }});
    });
    CHECK(told.empty());
}

/// What an error says of a drawing that is wrong unless the state is 0. The one before stays.
template <class F>
void refuses(int line, const std::string& message, F draw)
{
    const auto told = errors([=](nativane::ui ui) {
        const auto value = ui.state(0);
        ui.window().child(canvas(ui, value, [=](pen& pen, int now) {
            pen.part(now == 0 ? "before" : "after", "", {});
            if (now != 0)
                draw(pen);
        }));
        run_steps(ui, {
            [=] {
                count_anew();
                value.set(1);
            },
            [] {
                CHECK(was(0, 1) && text() == "before");
                // It is not tried again without a reason, but with one.
                nativane_canvas_test_frame(0);
                CHECK(was(0, 0));
                nativane_canvas_test_frame(1);
                CHECK(was(0, 1));
            },
            [=] { value.set(0); },
            [] { CHECK(was(1, 0) && nativane_canvas_test_animated() == 0); },
        });
    });
    CHECK(told.size() == 2);
    const std::string expected = std::to_string(line) + " " + message;
    CHECK_EQUAL(told[0], expected);
    CHECK_EQUAL(told[1], expected);
}

void an_error_in_a_drawing_names_the_line_and_the_drawing_before_stays()
{
    const double nan = std::numeric_limits<double>::quiet_NaN();
    refuses(__LINE__ + 1, "pen.circle: nan is no number to draw with",
        [=](pen& pen) { pen.fill(color::text).circle(1, nan, 1); });
    // The first of them alone, as others often follow from it.
    refuses(__LINE__ + 1, "pen.glide: inf is no number to draw with", [](pen& pen) {
        const double high = pen.glide("high", std::numeric_limits<double>::infinity(), 1);
        pen.fill(color::text).rect({0, 0, 1, high});
    });
    refuses(__LINE__ + 2, "pen.glide: the name \"high\" has two values in this drawing", [](pen& pen) {
        pen.glide("high", 1, 0.2);
        pen.glide("high", 2, 0.2);
    });
    refuses(__LINE__ + 1, "pen.text: 0xff0000ff is no colour of the form 0xRRGGBB",
        [](pen& pen) { pen.stroke(color::own(0xff, 0xff0000ff), 1).text(0, 0, ""); });
    refuses(__LINE__ + 1, "pen.text_size: a font cannot have the size -1",
        [](pen& pen) { pen.text_size(-1); });
    refuses(__LINE__ + 1, "pen.text_size: a font cannot have the size 8193: it is at most 8192",
        [](pen& pen) { pen.text_size(8193); });
    const std::string most = " is too large to draw with: a place or a size is at most 16777216";
    refuses(__LINE__ + 1, "pen.part: -16777218" + most,
        [](pen& pen) { pen.part("a", "", {-16777218, 0, 1, 1}); });
    refuses(__LINE__ + 1, "pen.polyline: 100000000" + most,
        [](pen& pen) { pen.stroke(color::text, 1e8).polyline({}); });
    refuses(__LINE__ + 1, "pen.rect: inf is no number to draw with",
        [](pen& pen) { pen.fill(color::text.opacity(HUGE_VAL)).rect({}); });
    refuses(__LINE__ + 1, "pen.measure: the text is not UTF-8: \"\\xff\"",
        [](pen& pen) { pen.measure("\xff"); });
}

void a_number_in_an_error_has_a_point_whatever_the_language_of_the_user_is()
{
    // Skipped where there is no such language.
    if (std::setlocale(LC_NUMERIC, "de_AT.UTF-8") == nullptr
        && std::setlocale(LC_NUMERIC, "de_DE.UTF-8") == nullptr) {
        std::fprintf(stderr, "no language with a decimal comma\n");
        return;
    }
    refuses(__LINE__ + 1, "pen.text_size: a font cannot have the size -1.5",
        [](pen& pen) { pen.text_size(-1.5); });
    std::setlocale(LC_NUMERIC, "C");
}

void a_value_glides_as_in_every_language()
{
    std::ifstream file(directory + "/glide.txt");
    std::string line;
    struct step {
        double time, value, seconds, is_animated, shown, is_moving;
    };
    std::vector<step> steps;
    while (std::getline(file, line)) {
        std::replace(line.begin(), line.end(), ' ', '\t');
        step one{};
        double* const all[]
            = {&one.time, &one.value, &one.seconds, &one.is_animated, &one.shown, &one.is_moving};
        const char* at = line.c_str();
        if (*at == '#')
            continue;
        for (double* const place : all) {
            char* end = nullptr;
            *place = std::strtod(at, &end);
            CHECK(end != at);
            at = end;
        }
        steps.push_back(one);
    }
    CHECK(steps.size() > 20);
    const auto told = errors([&](nativane::ui ui) {
        std::size_t at = 0;
        ui.window().child(canvas(ui, ui.state(0), [&steps, at](pen& pen, int) mutable {
            const step& now = steps[at++];
            pen.part("a", "", {});
            pen.fill(color::text).circle(0, 0, 0);
            const double shown = pen.glide("a", now.value, now.seconds);
            CHECK(shown == now.shown);
        }));
        nativane_canvas_test_view(300, 150, steps[0].time, 1);
        run_steps(ui, {[&] {
            CHECK(was(1, 0) && nativane_canvas_test_animated() == 0);
            for (std::size_t next = 1; next < steps.size(); ++next) {
                const step& now = steps[next];
                nativane_canvas_test_view(300, 150, now.time, now.is_animated != 0);
                // The pen draws by itself while something is on its way.
                nativane_canvas_test_frame(steps[next - 1].is_moving == 0);
                CHECK(was(1, 0));
                CHECK(nativane_canvas_test_animated() == now.is_moving);
            }
        }});
    });
    CHECK(told.empty());
}

void before_the_platform_has_laid_it_out_it_has_the_size_that_nativane_computed()
{
    const auto told = errors([](nativane::ui ui) {
        nativane_canvas_test_view(0, 0, 0, 0);
        const auto node = canvas(ui, ui.state(0),
            [](pen& pen, int) { pen.fill(color::text).circle(pen.width(), pen.height(), 0); });
        ui.window().child(ui.column().child(node));
        run_steps(ui, {
            [=] {
                // Without a size there is nothing to draw on.
                CHECK(was(0, 0));
                node.width(80).height(20);
            },
            [] {
                nativane_canvas_test_frame(1);
                CHECK(was(1, 0));
                const auto all = numbers();
                CHECK(all[5] == 80 && all[6] == 20);
            },
        });
    });
    CHECK(told.empty());
}

void a_drawing_only_draws()
{
    int line = 0;
    const std::vector<std::string> told = errors([&](nativane::ui ui) {
        const auto value = ui.state(0), second = ui.state(1);
        line = __LINE__ + 1;
        const auto node = canvas(ui, value, [=](pen& pen, int now) {
            pen.part("a", "", {});
            if (now == 0)
                return;
            CHECK(value.get() == now);
            second.get();
            second.set(5);
        });
        ui.window().child(node);
        run_steps(ui, {
            [=] { value.set(1); },
            [=] {
                CHECK(second.get() == 1);
                value.set(2);
            },
        });
    });
    const std::string set = std::to_string(line + 6)
        + " state.set: nothing can be changed while a signal, a text of a row or an order is "
          "computed";
    CHECK(told.size() == 3);
    CHECK_EQUAL(told[0],
        std::to_string(line)
            + " canvas.draw: this state is read but is no input: name it with `combine`");
    CHECK_EQUAL(told[1], set);
    CHECK_EQUAL(told[2], set);
}

void a_drawing_that_destroys_its_canvas_is_an_error_at_the_line_that_has_made_it()
{
    int line = 0;
    const auto told = errors([&](nativane::ui ui) {
        const auto value = ui.state(0);
        const auto around = ui.column();
        line = __LINE__ + 1;
        around.child(canvas(ui, value, [=](pen& pen, int now) {
            if (now == 0)
                return;
            around.destroy();
            // What the pen does after it is no other error.
            CHECK(!pen.part("a", "", {}) && pen.measure("a").width == 0);
            pen.fill(color::text).circle(0, 0, 1);
        }));
        ui.window().child(ui.column().child(around));
        run_steps(ui, {[=] { value.set(1); }, [=] { value.set(2); }});
    });
    CHECK(told.size() == 1);
    CHECK_EQUAL(
        told[0], std::to_string(line) + " canvas.draw: the drawing has destroyed its canvas");
}

/// The library draws from within its call, and nothing of the canvas is freed there.
void a_drawing_that_the_library_asks_for_may_destroy_its_canvas()
{
    int line = 0, drawings = 0;
    const auto told = errors([&](nativane::ui ui) {
        const auto around = ui.column();
        line = __LINE__ + 1;
        around.child(canvas(ui, ui.state(0), [&drawings, around](pen& pen, int) {
            if (++drawings == 1)
                return;
            around.destroy();
            CHECK(pen.width() == 300);
            pen.fill(color::text).circle(0, 0, 1);
        }));
        ui.window().child(ui.column().child(around));
        run_steps(ui, {
            [&] {
                CHECK(drawings == 1);
                nativane_canvas_test_frame(1);
                CHECK(drawings == 2);
            },
        });
    });
    CHECK(told.size() == 1);
    CHECK_EQUAL(
        told[0], std::to_string(line) + " canvas.draw: the drawing has destroyed its canvas");
}

#ifdef __cpp_exceptions
void an_exception_is_an_error_of_the_drawing()
{
    int line = 0;
    const auto told = errors([&](nativane::ui ui) {
        const auto value = ui.state(0);
        line = __LINE__ + 1;
        ui.window().child(canvas(ui, value, [](pen& pen, int now) {
            pen.part("a", "", {});
            pen.glide("a", now, 1);
            if (now == 1)
                throw std::runtime_error("no");
        }));
        nativane_canvas_test_view(300, 150, 0, 1);
        run_steps(ui, {
            [=] {
                count_anew();
                value.set(1);
            },
            [=] {
                CHECK(was(0, 1));
                nativane_canvas_test_frame(0);
                CHECK(was(0, 0));
                value.set(2);
            },
            [] { CHECK(was(1, 0)); },
        });
    });
    CHECK(told.size() == 1);
    CHECK_EQUAL(told[0], std::to_string(line) + " canvas.draw: no");
}

/// One call of the table below.
enum class step { wrong, other_wrong, end, fail };

/// What is told of the drawing with these calls.
enum class told_of { wrong, end, exception };

/// The same table as in the tests of the other languages.
void a_drawing_tells_the_first_error_only()
{
    using enum step;
    const std::pair<std::vector<step>, told_of> cases[] = {
        {{wrong}, told_of::wrong},
        {{wrong, other_wrong}, told_of::wrong},
        {{wrong, end}, told_of::wrong},
        {{end, wrong}, told_of::wrong},
        {{wrong, fail}, told_of::wrong},
        {{wrong, end, fail}, told_of::wrong},
        {{end, wrong, fail}, told_of::wrong},
        {{end}, told_of::end},
        {{end, fail}, told_of::exception},
        {{fail}, told_of::exception},
    };
    for (std::size_t at = 0; at < std::size(cases); ++at) {
        const auto& [steps, expected] = cases[at];
        int made = 0, wrong_at = 0;
        bool ends = false;
        const auto told = errors([&](nativane::ui ui) {
            const auto value = ui.state(0);
            const auto around = ui.column();
            made = __LINE__ + 1;
            around.child(canvas(ui, value, [&, around](pen& pen, int now) {
                if (now != 1)
                    return;
                for (const step next : steps) {
                    switch (next) {
                    case wrong:
                        wrong_at = __LINE__ + 1;
                        pen.text_size(-1);
                        break;
                    case other_wrong:
                        pen.fill(color::text).circle(0, 0, std::numeric_limits<double>::quiet_NaN());
                        break;
                    case end:
                        ends = true;
                        around.destroy();
                        break;
                    case fail:
                        throw std::runtime_error("no");
                    }
                }
            }));
            // One that draws well whatever became of the other one.
            ui.window().child(ui.column().child(around).child(
                canvas(ui, value, [](pen& pen, int now) { pen.fill(color::text).circle(now, 0, 1); })));
            run_steps(ui, {
                [=] {
                    count_anew();
                    value.set(1);
                },
                [=] {
                    count_anew();
                    value.set(2);
                },
                [&] { CHECK(was(ends ? 1 : 2, 0)); },
            });
        });
        const std::string line = std::to_string(expected == told_of::wrong ? wrong_at : made);
        if (told.size() != 1) {
            std::fprintf(stderr, "case %zu\n", at);
        }
        CHECK(told.size() == 1);
        CHECK_EQUAL(told[0],
            line
                + (expected == told_of::wrong ? " pen.text_size: a font cannot have the size -1"
                        : expected == told_of::end
                        ? " canvas.draw: the drawing has destroyed its canvas"
                        : " canvas.draw: no"));
    }
}

/// Only one error is told: that the canvas is destroyed only if the drawing has ended without
/// another.
void a_drawing_that_destroys_its_canvas_and_then_throws_tells_one_error()
{
    for (const bool is_wrong : {false, true}) {
        int line = 0;
        const auto told = errors([&](nativane::ui ui) {
            const auto value = ui.state(0);
            const auto around = ui.column();
            line = __LINE__ + 1;
            around.child(canvas(ui, value, [&line, around, is_wrong](pen& pen, int now) {
                if (now == 0)
                    return;
                if (is_wrong) {
                    line = __LINE__ + 1;
                    pen.text_size(-1);
                }
                around.destroy();
                throw std::runtime_error("no");
            }));
            ui.window().child(ui.column().child(around));
            run_steps(ui, {[=] { value.set(1); }, [] {}});
        });
        CHECK(told.size() == 1);
        CHECK_EQUAL(told[0],
            std::to_string(line)
                + (is_wrong ? " pen.text_size: a font cannot have the size -1" : " canvas.draw: no"));
    }
}

void a_wrong_call_of_the_pen_before_an_exception_is_the_one_that_is_told()
{
    refuses(__LINE__ + 1, "pen.text_size: a font cannot have the size -1", [](pen& pen) {
        pen.text_size(-1);
        throw std::runtime_error("no");
    });
}
#endif

} // namespace

int main(int count, char** arguments)
{
    directory = count > 1 ? arguments[1] : CANVAS_TESTS;
    RUN(it_draws_when_something_has_changed_and_not_else);
    RUN(a_drawing_has_every_shape_with_its_paint);
    RUN(an_error_in_a_drawing_names_the_line_and_the_drawing_before_stays);
    RUN(a_number_in_an_error_has_a_point_whatever_the_language_of_the_user_is);
    RUN(a_value_glides_as_in_every_language);
    RUN(before_the_platform_has_laid_it_out_it_has_the_size_that_nativane_computed);
    RUN(a_drawing_only_draws);
    RUN(a_drawing_that_destroys_its_canvas_is_an_error_at_the_line_that_has_made_it);
    RUN(a_drawing_that_the_library_asks_for_may_destroy_its_canvas);
    RUN(a_brush_that_is_kept_does_nothing_in_a_later_drawing);
#ifdef __cpp_exceptions
    RUN(a_drawing_that_destroys_its_canvas_and_then_throws_tells_one_error);
    RUN(a_drawing_tells_the_first_error_only);
#endif
#ifdef __cpp_exceptions
    RUN(an_exception_is_an_error_of_the_drawing);
    RUN(a_wrong_call_of_the_pen_before_an_exception_is_the_one_that_is_told);
#endif
}
