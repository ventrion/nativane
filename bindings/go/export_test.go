package nativane

import "unsafe"

// ShowWith has the widgets of extensions shown by this function of C, until the function
// that it returns is called.
func ShowWith(show unsafe.Pointer) (restore func()) {
	before := setContent
	setContent = func() unsafe.Pointer { return show }
	return func() { setContent = before }
}
