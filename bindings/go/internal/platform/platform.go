// Package platform is what the packages for one platform, such as gtk, use of
// package nativane. That sets the functions when it is initialized.
package platform

import "unsafe"

// Call calls a function of the C ABI, given by its address, that takes the node
// of a nativane.NativeHost and returns a status. An error is that of the function
// method in the package for the platform.
var Call func(host any, method string, function unsafe.Pointer)

// CallWith does the same with a function that takes a pointer as well.
var CallWith func(host any, method string, function unsafe.Pointer, argument uintptr)
