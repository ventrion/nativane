//go:build gtk

package sample

/*
#include <stdint.h>

// From nativane_gtk.h, which needs the headers of GTK.
extern int32_t nva_gtk_native_host_set_content(uint64_t node, void *widget);
*/
import "C"

import "unsafe"

var setContent = unsafe.Pointer(C.nva_gtk_native_host_set_content)
