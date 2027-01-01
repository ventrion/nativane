// A page of an application that exists already: the window and what is around the page
// are the platform's own, and the page "Appearance" comes from Nativane. The programs
// around it are program_gtk.go (with cgo), program_win32.go (with syscall) and
// program_appkit.go (with cgo and Objective-C).
package main

import (
	"log"
	"runtime"
)

// The windows and the loop of a program are on its main thread.
func init() { runtime.LockOSThread() }

func main() {
	if err := run(); err != nil {
		log.Fatal(err)
	}
}
