//go:build !(gtk && !windows && !darwin) && !(windows && win32) && !(appkit && darwin)

package main

import "errors"

func run() error {
	return errors.New("build it with -tags gtk, win32 or appkit: without a screen there is " +
		"nothing to embed")
}
