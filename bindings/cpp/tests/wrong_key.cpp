// A key that is a number, which does not compile: the compiler says why, in one
// error. scripts/binding-tests.sh checks that.

#include <nativane.hpp>

#include <vector>

void show(nativane::ui ui, const std::vector<int>& numbers)
{
    ui.records(numbers, [](int number) { return number; });
}
