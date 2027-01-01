// What is generated for C++ from the bare description has to compile, also the templates,
// which only a call compiles.
#include <bare.hpp>

void check_bare(const nativane::ui& ui)
{
    const bare::dial dial(ui);
    dial.level(1.0);
    static_cast<void>(bare::name_of(bare::only::single));
}
