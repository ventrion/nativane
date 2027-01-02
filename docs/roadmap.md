# What comes next

The order in which the gaps of [the state of Nativane](state.md) are closed. The owner has agreed to it on 2027-01-01. Each version begins with a proposal in [docs/proposals](proposals/), which says what the API looks like in every language, what each platform has for it, and what the owner has to decide; nothing is built before that. What a version finds out may change the next ones. There are no dates.

## 0.3.0: what is in work

- **The browser view,** experimental, with GTK4 and on macOS.
- **Input for a NativeHost:** an agent tries a control that it has written with the mouse and the keys.
- **TypeScript** for Node.
- **C#,** experimental at first: in this repository and outside of the required checks, until it meets the conditions of the [proposal](proposals/csharp-binding.md#where-it-stands). The binding, its packages and its documentation are written; its first release on NuGet is a decision of the owner.
- **The texts of menu entries** such as Copy and Quit in the language of the user, with GTK4.
- **C++:** all ways to install it are described in one place: the archive of a release with CMake or pkg-config, CMake's FetchContent, and the library built from the source. Recipes for vcpkg and Conan are in the repository, tried by our checks, for whoever wants them. They are not published there.

## Alongside, from now on: trying it for real

Everything was tried on virtual screens so far. These trials come early, as they can change what follows:

- **Desktops:** GNOME and KDE with Wayland, with their window managers, scales and dark mode.
- **Screen readers:** Orca, NVDA and VoiceOver, each with the same small program: what is said, in which order, and what is missing. VoiceOver needs the Mac of a person.
- **Input methods on Linux:** IBus and Fcitx.

## 0.4.0: whole forms

Nearly every application has a form, and these gaps are met first: a **password field**, a **field for a number** with its steps, a **field for a text with suggestions**, a **field for a date**, **tooltips**, and **timers**.

To be decided first: whether a password is a kind of its own or a property of TextInput, what an agent may see of it (nothing of the text), what a date is in each language without a dependency, and how a timer ends with what it belongs to.

**A status that screen readers announce,** such as "Welcome, Bo!" after a form was sent, and the error at a field while one types. *Open: the owner decides on the [proposal](proposals/announce.md).*

## 0.5.0: pictures and data

**Icons** in Buttons, Menus, Tabs and Tables, **check boxes and editing in the cells of a Table**, and **the place of a ScrollView,** to read and to set.

To be decided first: where icons come from. Each platform has its own, and they do not match.

Here belongs also how much an application may say of the look. Free fonts, colors and borders are not planned, as the native look is the heart of it. The proposal is a few **meanings** that each platform draws in its own way, such as the main button, a dangerous one, or a text that warns. *Open: the owner has not decided this yet.*

## 0.6.0: moving things

A **tree view**, **drag and drop,** first of files into a window and then between controls, **pictures and files on the clipboard**, and **the browser view on Windows**.

To be decided first: one contract for data that moves, which drag and drop and the clipboard share.

## 0.7.0: installed applications

**An application that one can install,** with its icon and name, on each platform; then **notifications,** which most systems give only to installed applications, and **the chooser for colors**.

To be decided first: whether Nativane makes the packages itself, or describes how the tools of each platform do it.

## Not planned

- **Other languages than Rust in the browser.** The owner decides about it after TypeScript for Node: one groundwork serves all languages.
- **Publishing to vcpkg or Conan.**
