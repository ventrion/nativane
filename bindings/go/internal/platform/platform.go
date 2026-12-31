// Package platform is what the packages for one platform, such as gtk and win32, use of
// package nativane. That sets the functions when it is initialized.
package platform

import "unsafe"

// Call calls a function of the C ABI, given by its address, that takes the node
// of a nativane.NativeHost and returns a status. An error is that of the function
// method in the package of, that for the platform.
var Call func(host any, of, method string, function unsafe.Pointer)

// CallWith does the same with a function that takes a pointer as well.
var CallWith func(host any, of, method string, function unsafe.Pointer, argument uintptr)

// Widget calls a function of the C ABI that returns the widget of a nativane.Window.
// nil if there is none, which is an error like those above.
var Widget func(window any, of, method string, function unsafe.Pointer) unsafe.Pointer

// Control calls nva_win32_control for a nativane.UI, given by its address too.
var Control func(ui any, of, method string, function unsafe.Pointer, class, text string,
	style uint32, width, height float64) uintptr
