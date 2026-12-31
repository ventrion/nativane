// What is generated for C++ from the awkward description has to compile, also the templates,
// which only a call compiles.
#include <gauge2.hpp>

#include <string>

void check_awkward(const nativane::ui& ui)
{
    const gauge2::gauge2 gauge(ui);
    gauge.very_long_name(2.0)
        .url("a")
        .is_very_bright(false)
        .which_of_three(gauge2::three_word_enum::one_two_three)
        .on_very_big_change([](double) {})
        .on_url_change([](const std::string&) {})
        .on_bright_light_change([](bool) {})
        .on_which_one_change([](gauge2::three_word_enum) {})
        .on_nothing_to_tell([] {})
        .do_nothing_at_all()
        .take_all_of_them(1.0, "a", true, gauge2::three_word_enum::url_of_id);
    gauge2::small_round_thing(ui).very_long_name(3.0);
}
