# Acceptance of the third milestone

The third milestone of Nativane adds the controls of Windows (Win32) and of macOS (AppKit) to those of Linux (GTK4) and the web. This page says whether applications that were written for one system work on the others without a change, and what an application costs there. Taken on 2026-12-27.

## What was asked

- The three applications of [the second milestone](acceptance-m2.md) pass the same judge on macOS and Windows, unchanged. Each is a window for the expenses of a trip, in Python, C++ and Go, written by a small language model from the [skill](../skills/nativane/SKILL.md) alone, on Linux with GTK4. The [judge](acceptance-m2/judge.py) operates an application through the command `nativane` and checks 73 things.
- Startup, memory and size are measured as in the earlier milestones, on each system against an empty window of that system.

## The applications

| Checks of the judge that passed | Linux, GTK4 | Windows, Win32 | macOS, AppKit |
|---|---|---|---|
| [Python](acceptance-m2/app.py) | 73 of 73 | 73 of 73 | 73 of 73 |
| [C++](acceptance-m2/main.cpp) | 73 of 73 | 73 of 73 | 73 of 73 |
| [Go](acceptance-m2/main.go) | 73 of 73 | 73 of 73 | 73 of 73 |

The column for Linux is that of the second milestone.

The files of the applications are the same, byte for byte, and so are the checks of the judge and the values that they expect. What differs is how an application is built, started and stopped, which [run.py](acceptance-m3/run.py) does on Windows and macOS. The judge got one variable for it, `NATIVANE_JUDGE_APP`, which takes the place of the script that started the applications in the second milestone. `run.py` also fails if an application ends with an error, which the judge does not see; all of them ended without one.

These checks found no fault of Nativane on either system.

The run on Windows was on a runner of GitHub with Windows Server 2025 (10.0.26100), with MSVC 19.52, Python 3.12.10, Go 1.26.12 with the GCC of the runner, and rustc 1.98.1: [run 52154411394](https://github.com/ventrion/nativane/actions/runs/52154411394), one run per language. The library of Nativane was a release build.

The run on macOS was on a MacBook Pro with an M2 Pro and macOS 27.3, with AppleClang 21, Python 3.14.3, Go 1.26.3 and rustc 1.94.1, also one run per language, with the windows behind those of other applications and the screen locked.

On 2026-12-27 the owner of the project looked at the examples `progress`, `dots`, `counter` and `form` on their own Mac with macOS 27.3 and found all good.

## Measurements

The example `counter` in each language, all release builds with inspection, started with `NATIVANE_INSPECT=1`; the library of the C ABI has its default features.

- **Startup** is the median of 10 runs (minimum–maximum) after one that is not counted, from the start of the process to the first answer of `tree`. The empty window has no inspection: it ends when it has painted its window and printed a line.
- **Memory** is read 2 s after that. On Windows it is the private working set, which is the memory in RAM that no other process shares, and the private bytes, which is all memory that is committed to the process alone, also what is not in RAM.
- The five programs were started in turns, one after the other in each of the 11 rounds, so that a slow moment of the machine does not fall on one of them only.

### Windows

A runner of GitHub, which is a virtual machine: AMD EPYC 7763, 4 logical processors, Windows Server 2025. The processors were 5 % busy before the first start and 6 % after the last one. The numbers are those of such a machine, not of a desktop computer.

| `counter` in | Startup (ms) | Private working set (MiB) | Private bytes (MiB) | Program (bytes) | Program, without symbols |
|---|---|---|---|---|---|
| Rust | 72 (69–83) | 1.7 | 2.2 | 1,411,584 | |
| C++ | 71 (64–75) | 1.7 | 2.3 | 47,104 | |
| Python | 117 (107–132) | 8.1 | 10.2 | 810 (the script) | |
| Go | 74 (70–87) | 2.5 | 13.4 | 3,920,386 | 1,934,848 |
| empty window ([Win32](../scripts/measure/baseline/win32.c)) | 47 (41–57) | 1.1 | 1.5 | 11,776 | |

C++, Python and Go need `nativane_ffi.dll` besides their program: 1,972,224 bytes. The Python package, its `.py` files and `py.typed`, is 174,701 bytes. The sizes do not include the libraries of Windows, the runtime of Visual C++ or the interpreter of Python. MSVC and cargo put the symbols into a file of their own, so only the program of Go has a second size, built with `-ldflags="-s -w"`.

The memory is not comparable with that of the [first](acceptance-m1.md#measurements) and [second](acceptance-m2.md#measurements) milestone: those were on Linux, on another machine, and count other things.

### macOS

The same MacBook Pro: M2 Pro, 10 logical processors, macOS 27.3, with the screen locked. The memory is the physical footprint, which is what the Activity Monitor shows. The builds that went before had left a 1-minute load of 17 at the first start, which was 5 after the last one. A measurement a few minutes earlier gave the same within 13 ms and 0.1 MiB.

| `counter` in | Startup (ms) | Physical footprint (MiB) | Program (bytes) | Program, without symbols |
|---|---|---|---|---|
| Rust | 366 (350–384) | 19.1 | 1,787,536 | 1,414,800 |
| C++ | 369 (363–405) | 19.0 | 91,080 | 74,408 |
| Python | 384 (378–518) | 22.4 | 810 (the script) | |
| Go | 371 (364–398) | 20.8 | 2,852,930 | 2,704,584 |
| empty window ([AppKit](../scripts/measure/baseline/appkit.m)) | 342 (327–542) | 15.1 | 52,488 | 51,464 |

Most of the startup is that of any application with a window there. C++, Python and Go need `libnativane_ffi.dylib` besides their program: 2,101,504 bytes, 1,689,288 without symbols. The Python package is 176,110 bytes.

## To repeat it

On Windows or macOS with Rust, Python 3.11 or later, CMake, Go and a C++ compiler (Visual Studio, or that of Xcode), on Windows also a GCC for Go such as MinGW-w64, from the root of a checkout:

```sh
python docs/acceptance-m3/run.py          # the applications and the judge
python scripts/measure/native.py          # the measurements
```

On macOS the windows stay behind those of other applications (`NATIVANE_BACKGROUND=1`).

On a runner of GitHub, the two commands were added as steps to the job `windows-bindings` of [check.yml](../.github/workflows/check.yml) for the time of the run, in place of its tests, on a branch:

```yaml
      - name: Acceptance of the third milestone
        run: python docs/acceptance-m3/run.py
      - name: Measure
        if: "!cancelled()"
        run: python scripts/measure/native.py
```

and started with `gh workflow run check.yml --ref <branch> -f part=windows-bindings`.

## What was not tried

- **A look at the windows.** The judge operates the applications through `nativane`, not with a mouse and a keyboard, and no picture of these three was looked at on Windows or macOS. It does not judge the width of the window.
- **Real screen readers** such as Narrator, NVDA or VoiceOver: only what the controls tell of themselves is tested.
- **Other versions and machines:** this acceptance ran on Windows Server 2025 with x86-64 only, not on Windows 10, Windows 11 or ARM, and on macOS 27 with an Apple processor only. The tests of the backend also ran on macOS 15 and 26, not before that or on Intel processors.
- **Screens:** several monitors with different scales, the setting "Text size" of Windows, touch, and on macOS 26 a screen with two pixels for each point.
- **Input methods.** None was used on these applications. The tests of the backends type with those for Chinese and Korean on Windows, and with those for Chinese, Japanese and Korean on macOS.
- **Installed packages.** The applications used the library and the bindings of the checkout. No installer, wheel, application bundle, package of the Microsoft Store or signed program was made or tried.
- **A `WebView2`** or a view of SwiftUI in a NativeHost.
- **Agents on these systems.** The applications were written on Linux. Whether an agent can write one on Windows or macOS from the skill was not tried.

What the backends themselves leave untried is in [ADR 0016](adr/0016-inspection-on-windows.md), [ADR 0017](adr/0017-win32-backend.md#what-was-not-tried) and [ADR 0018](adr/0018-appkit-backend.md#what-was-not-tried).
