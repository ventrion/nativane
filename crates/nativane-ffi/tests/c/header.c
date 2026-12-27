/* The header alone, as the first and only one: compiled as C11 and as C++17. */
#include "nativane.h"

#ifdef __cplusplus
static_assert(sizeof(nva_node) == 8, "a handle has 64 bits");
#else
_Static_assert(sizeof(nva_node) == 8, "a handle has 64 bits");
#endif

int main(void)
{
    return nva_abi_version() == NVA_ABI_VERSION ? 0 : 1;
}
