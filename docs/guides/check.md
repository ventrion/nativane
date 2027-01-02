# Check an application

<!-- summary: Find and repair faults with the command `nativane`, in a test and with a coding agent. -->

At the end you have checked a small program that splits a bill, found two faults in it and repaired them. You have a test that would find them again. And you know what the command does not find.

<!-- picture: guide_check main -->

The first try is `guide_check_first`, the repaired program is `guide_check`. Both are in [docs/guides/check](check) in Rust, C++, Python, Go, TypeScript and C#. If you have not used Nativane yet, read [A form](form.md) first.

## 1. The first try

The program has a field for the amount, a choice of how many people pay, a check box for a tip of 10% and a line that says what each pays. It looks right. It has two faults, which were put there on purpose.

## 2. Start it so that it can be looked at

The command `nativane` looks at a running application and operates it as a user does. Install it with `cargo install --locked nativane-cli`.

An application can only be looked at if you ask for it:

- Build it with the inspection. In Rust, turn on the feature `inspect`. In the Nativane repository, `cargo run -p nativane --features inspect --example guide_check_first` does it. For the other languages, the library must have it: see [C++](../../skills/nativane/reference/cpp.md#build-with-it), [Python](../../skills/nativane/reference/python.md#install-it), [Go](../../skills/nativane/reference/go.md#depend-on-it), [TypeScript](../../skills/nativane/reference/typescript.md#install-it) and [C#](../../skills/nativane/reference/csharp.md#install-it).
- Start it with the variable `NATIVANE_INSPECT=1`.

It needs a display. On a machine without one, run it under `xvfb-run`.

## 3. Read the tree and the issues

In a second terminal, ask for the tree of the nodes. Then ask for the issues: defects that Nativane can find by itself, such as text that does not fit or a control without a name. The outputs below are those of the first try with GTK4. The checks compare them with what the command prints.

<!-- file: first.txt -->

```text
$ nativane tree
main  Window  "Split the bill"  0,0 360x180
  'main/column[0]'  Column  0,0 360x180
    'main/column[0]/row[0]'  Row  16,16 328x34
      'main/column[0]/row[0]/label[0]'  Label  "Amount"  0,8 58x18
      amount  TextInput  value="40"  66,0 262x34  focused
    'main/column[0]/row[1]'  Row  16,62 328x34
      'main/column[0]/row[1]/label[0]'  Label  "People"  0,8 49x18
      people  Select  value="2"  57,0 52x34
    tip  Checkbox  "Add 10% tip"  16,108 328x26
    share  Label  "Each pays 20.00"  16,146 328x18
$ nativane issues
amount  missing_accessible_name  The TextInput has no name for assistive technology: set names at the Label beside it, or accessible_label, as a placeholder is not a name.
$ nativane set-value amount 50
amount  TextInput  value="50"  66,0 262x34  focused
$ nativane toggle tip
tip  Checkbox  "Add 10% tip"  16,108 328x26  checked
$ nativane node share
share  Label  "Each pays 25.00"  16,146 328x18
$ nativane set-value people 4
people  Select  value="4"  57,0 52x34
$ nativane node share
share  Label  "Each pays 13.75"  16,146 328x18
```

<!-- end file -->

A line of the tree is the id (or a path, if there is no id), the kind, the text or value, the position and size, and states such as `focused` or `disabled`.

`issues` found one thing: the field has no name. The label "Amount" stands beside it, but it does not name it. A screen reader would only say "edit text". This is the first fault.

The other commands show the second. With the amount 50 and the tip on, each of two people should pay 27.50. The line says 25.00. It changes only when something else changes: with four people it says 13.75, which has the tip in it.

The cause is this code. The line is a state, and the handlers of the amount and the people compute it again. The handler of the tip only stores whether it is on. Nobody notices that by reading, because each handler is right by itself.

<!-- code: share from first -->

**Rust**

```rust
// A fault: every handler has to call this, and that of the tip does not.
let share = ui.state(String::new());
let split = move || {
    let amount: f64 = amount.get().trim().parse().unwrap_or(0.0);
    let tip = if has_tip.get() { 1.1 } else { 1.0 };
    let each = amount * tip / people.get().parse().unwrap_or(1.0);
    share.set(format!("Each pays {each:.2}"));
};
split();
```

**C++**

```cpp
// A fault: every handler has to call this, and that of the tip does not.
auto share = ui.state("");
auto split = [=] {
    const double tip = has_tip.get() ? 1.1 : 1.0;
    share.set(money(number(amount.get()) * tip / number(people.get())));
};
split();
```

**Python**

```python
# A fault: every handler has to call this, and that of the tip does not.
share = ui.state("")

def split() -> None:
    tip = 1.1 if has_tip.get() else 1.0
    each = number(amount.get()) * tip / number(people.get())
    share.set(f"Each pays {each:.2f}")

split()
```

**Go**

```go
// A fault: every handler has to call this, and that of the tip does not.
share := nativane.NewState(ui, "")
split := func() {
	each := number(amount.Get()) / number(people.Get())
	if hasTip.Get() {
		each *= 1.1
	}
	share.Set(fmt.Sprintf("Each pays %.2f", each))
}
split()
```

**TypeScript**

```ts
// A fault: every handler has to call this, and that of the tip does not.
const share = ui.state("");

const split = () => {
  const each = (number(amount.get()) * (hasTip.get() ? 1.1 : 1)) / number(people.get());
  share.set(`Each pays ${each.toFixed(2)}`);
};

split();
```

**C#**

```csharp
// A fault: every handler has to call this, and that of the tip does not.
var share = ui.State("");
Split();

void Split()
{
    var each = Number(amount.Value) * (hasTip.Value ? 1.1 : 1) / Number(people.Value);
    share.Value = FormattableString.Invariant($"Each pays {each:F2}");
}
```

<!-- end code -->

<!-- code: amount from first -->

**Rust**

```rust
// A fault: the label beside the field does not name it.
let amount_field = ui
    .text_input()
    .id("amount")
    .grow(1)
    .value(amount)
    .on_change(move |text| {
        amount.set(text);
        split();
    });
```

**C++**

```cpp
// A fault: the label beside the field does not name it.
auto amount_field = ui.text_input()
                        .id("amount")
                        .grow(1)
                        .value(amount)
                        .on_change([=](const std::string& text) {
                            amount.set(text);
                            split();
                        });
```

**Python**

```python
def set_amount(text: str) -> None:
    amount.set(text)
    split()

# A fault: the label beside the field does not name it.
amount_field = (
    ui.text_input().id("amount").grow(1).value(amount).on_change(set_amount)
)
```

**Go**

```go
// A fault: the label beside the field does not name it.
amountField := ui.TextInput().
	ID("amount").
	Grow(1).
	BindValue(amount).
	OnChange(func(text string) {
		amount.Set(text)
		split()
	})
```

**TypeScript**

```ts
const setAmount = (text: string) => {
  amount.set(text);
  split();
};

// A fault: the label beside the field does not name it.
const amountField = ui.textInput().id("amount").grow(1).value(amount).onChange(setAmount);
```

**C#**

```csharp
// A fault: the label beside the field does not name it.
var amountField = ui.TextInput().Id("amount").Grow(1).Value(amount).OnChange(text =>
{
    amount.Value = text;
    Split();
});
```

<!-- end code -->

## 4. Repair and check again

Give the field an accessible label. Make the line a signal of the amount, the people and the tip. Then it follows each of them, and no handler can forget it. Each input of a signal must be named with `combine`; if its function reads another state, Nativane reports an error.

<!-- code: share -->

**Rust**

```rust
// The line follows all three, so no handler has to think of it.
let share = amount
    .combine(&people, |amount, people| {
        let amount: f64 = amount.trim().parse().unwrap_or(0.0);
        amount / people.parse().unwrap_or(1.0)
    })
    .combine(&has_tip, |share, has_tip| {
        let tip = if *has_tip { 1.1 } else { 1.0 };
        format!("Each pays {:.2}", share * tip)
    });
```

**C++**

```cpp
// The line follows all three, so no handler has to think of it.
auto share = amount
                 .combine(people,
                     [](const std::string& total, const std::string& count) {
                         return number(total) / number(count);
                     })
                 .combine(has_tip, [](double each, bool with_tip) {
                     return money(each * (with_tip ? 1.1 : 1.0));
                 });
```

**Python**

```python
# The line follows all three, so no handler has to think of it.
share = amount.combine(
    people, lambda amount, people: number(amount) / number(people)
).combine(
    has_tip,
    lambda share, has_tip: f"Each pays {share * (1.1 if has_tip else 1.0):.2f}",
)
```

**Go**

```go
// The line follows all three, so no handler has to think of it.
each := nativane.Combine(amount, people, func(amount, people string) float64 {
	return number(amount) / number(people)
})
share := nativane.Combine(each, hasTip, func(share float64, hasTip bool) string {
	if hasTip {
		share *= 1.1
	}
	return fmt.Sprintf("Each pays %.2f", share)
})
```

**TypeScript**

```ts
// The line follows all three, so no handler has to think of it.
const share = amount
  .combine(people, (amount, people) => number(amount) / number(people))
  .combine(hasTip, (share, hasTip) => `Each pays ${(share * (hasTip ? 1.1 : 1)).toFixed(2)}`);
```

**C#**

```csharp
// The line follows all three, so no handler has to think of it.
var share = amount
    .Combine(people, (amount, people) => Number(amount) / Number(people))
    .Combine(hasTip, (share, hasTip) =>
        FormattableString.Invariant($"Each pays {share * (hasTip ? 1.1 : 1):F2}"));
```

<!-- end code -->

<!-- code: amount -->

**Rust**

```rust
let amount_field = ui
    .text_input()
    .id("amount")
    .accessible_label("Amount")
    .grow(1)
    .value(amount)
    .on_change(move |text| amount.set(text));
```

**C++**

```cpp
auto amount_field = ui.text_input()
                        .id("amount")
                        .accessible_label("Amount")
                        .grow(1)
                        .value(amount)
                        .on_change([=](const std::string& text) { amount.set(text); });
```

**Python**

```python
amount_field = (
    ui.text_input()
    .id("amount")
    .accessible_label("Amount")
    .grow(1)
    .value(amount)
    .on_change(amount.set)
)
```

**Go**

```go
amountField := ui.TextInput().
	ID("amount").
	AccessibleLabel("Amount").
	Grow(1).
	BindValue(amount).
	OnChange(amount.Set)
```

**TypeScript**

```ts
const amountField = ui.textInput()
  .id("amount")
  .accessibleLabel("Amount")
  .grow(1)
  .value(amount)
  .onChange((text) => amount.set(text));
```

**C#**

```csharp
var amountField = ui.TextInput().Id("amount").AccessibleLabel("Amount").Grow(1)
    .Value(amount).OnChange(amount.Set);
```

<!-- end code -->

Start the program again and run the same commands.

<!-- file: repaired.txt -->

```text
$ nativane issues
nativane: no issues
$ nativane set-value amount 50
amount  TextInput  value="50"  66,0 262x34  focused
$ nativane toggle tip
tip  Checkbox  "Add 10% tip"  16,108 328x26  checked
$ nativane node share
share  Label  "Each pays 27.50"  16,146 328x18
```

<!-- end file -->

No issues, and the sum is right. Also try a narrow and a wide window, because most faults of a layout show only there: `nativane resize main 250x400`, then `nativane tree` and `nativane issues`. `nativane screenshot --output window.png` takes a picture.

## 5. The same in a test of your project

A test does what you did by hand: it starts the program, operates it and looks at the answer. This script does it with the command, so it works with all six languages. Give it the program to start, for example `sh test.sh ./guide_check`, or in TypeScript `sh test.sh node guide_check.ts`.

<!-- file: test.sh -->

```sh
# usage: sh test.sh <program> [argument...]
# Starts the program, operates it and fails if it is not as it should be.
set -eu
NATIVANE_INSPECT=1 "$@" &
app=$!
trap 'kill "$app" 2> /dev/null || true' EXIT
# Wait until the program answers, at most about 30 seconds.
tries=0
until nativane --pid "$app" tree > /dev/null 2>&1; do
    tries=$((tries + 1))
    [ "$tries" -lt 300 ] || exit 1
    sleep 0.1
done
nativane --pid "$app" issues
nativane --pid "$app" set-value amount 50
nativane --pid "$app" toggle tip
nativane --pid "$app" node share | grep -F '"Each pays 27.50"'
nativane --pid "$app" close main
wait "$app"
```

<!-- end file -->

The script fails when `issues` finds something, because the command then ends with 1, and when the line is not as expected. It runs on Linux and macOS. A test server has no screen. Build the program there with the headless backend, which lays out and reacts like a platform but draws nothing: in Rust with the features `headless inspect`, and for C++, Python, Go, TypeScript and C# with a headless library. What only a platform does, such as a picture or the exact size of a text, is then not checked.

## 6. With a coding agent

A coding agent can do the same work: change the code, start the program, read tree and issues, operate, correct. The skill in [skills/nativane](../../skills/nativane/SKILL.md) tells it how. For agents that speak the Model Context Protocol, `nativane mcp` offers the commands as tools. The configuration is in the skill.

## What the command does not find

- Wrong behaviour. `issues` found the missing name, but not the tip. You must say what you expect and compare.
- Whether it looks good: colours, spacing and order are yours to judge. Look at a picture.
- What the user does with keys: no action presses them, so no shortcut is checked.
- The clipboard. To check a copy, paste in the application and look.
- Texts that are only too long with other data. Try long names, large numbers and empty fields.
- What differs between platforms. Check on each one that you care about.

## The whole program

<!-- code -->

**Rust**

```rust
//! The program of the guide "Check an application": it splits a bill. This is
//! how it is after the guide has repaired `guide_check_first`.

use nativane::{Align, App, RunError, Ui};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.GuideCheck").run(build)
}

fn build(ui: Ui) {
    let amount = ui.state("40".to_owned());
    let people = ui.state("2".to_owned());
    let has_tip = ui.state(false);

    // The line follows all three, so no handler has to think of it.
    let share = amount
        .combine(&people, |amount, people| {
            let amount: f64 = amount.trim().parse().unwrap_or(0.0);
            amount / people.parse().unwrap_or(1.0)
        })
        .combine(&has_tip, |share, has_tip| {
            let tip = if *has_tip { 1.1 } else { 1.0 };
            format!("Each pays {:.2}", share * tip)
        });

    let amount_field = ui
        .text_input()
        .id("amount")
        .accessible_label("Amount")
        .grow(1)
        .value(amount)
        .on_change(move |text| amount.set(text));
    let people_field = ui
        .select()
        .id("people")
        .accessible_label("People")
        .options(["1", "2", "3", "4"])
        .value(people)
        .on_change(move |chosen| people.set(chosen));
    let tip = ui
        .checkbox()
        .id("tip")
        .text("Add 10% tip")
        .checked(has_tip)
        .on_change(move |is_on| has_tip.set(is_on));

    ui.window()
        .id("main")
        .title("Split the bill")
        .width(360)
        .child(
            ui.column()
                .padding(16)
                .gap(12)
                .align(Align::Stretch)
                .child(
                    ui.row()
                        .gap(8)
                        .align(Align::Center)
                        .child(ui.label().text("Amount"))
                        .child(amount_field),
                )
                .child(
                    ui.row()
                        .gap(8)
                        .align(Align::Center)
                        .child(ui.label().text("People"))
                        .child(people_field),
                )
                .child(tip)
                .child(ui.label().id("share").text(share)),
        );
}
```

**C++**

```cpp
// The program of the guide "Check an application": it splits a bill. This is how
// it is after the guide has repaired `guide_check_first`.

#include <nativane.hpp>

#include <cstdio>
#include <cstdlib>
#include <string>

namespace {

double number(const std::string& text)
{
    return std::strtod(text.c_str(), nullptr);
}

std::string money(double amount)
{
    char text[64];
    std::snprintf(text, sizeof text, "Each pays %.2f", amount);
    return text;
}

void build(nativane::ui ui)
{
    auto amount = ui.state("40");
    auto people = ui.state("2");
    auto has_tip = ui.state(false);

    // The line follows all three, so no handler has to think of it.
    auto share = amount
                     .combine(people,
                         [](const std::string& total, const std::string& count) {
                             return number(total) / number(count);
                         })
                     .combine(has_tip, [](double each, bool with_tip) {
                         return money(each * (with_tip ? 1.1 : 1.0));
                     });

    auto amount_field = ui.text_input()
                            .id("amount")
                            .accessible_label("Amount")
                            .grow(1)
                            .value(amount)
                            .on_change([=](const std::string& text) { amount.set(text); });
    auto people_field = ui.select()
                            .id("people")
                            .accessible_label("People")
                            .options({"1", "2", "3", "4"})
                            .value(people)
                            .on_change([=](const std::string& chosen) { people.set(chosen); });
    auto tip = ui.checkbox()
                   .id("tip")
                   .text("Add 10% tip")
                   .checked(has_tip)
                   .on_change([=](bool is_on) { has_tip.set(is_on); });

    ui.window().id("main").title("Split the bill").width(360).child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(nativane::align::stretch)
            .child(ui.row()
                    .gap(8)
                    .align(nativane::align::center)
                    .child(ui.label().text("Amount"))
                    .child(amount_field))
            .child(ui.row()
                    .gap(8)
                    .align(nativane::align::center)
                    .child(ui.label().text("People"))
                    .child(people_field))
            .child(tip)
            .child(ui.label().id("share").text(share)));
}

} // namespace

int main()
{
    return nativane::app("dev.nativane.GuideCheck").run(build);
}
```

**Python**

```python
"""The program of the guide "Check an application": it splits a bill.

This is how it is after the guide has repaired `guide_check_first`.
"""

from nativane import Align, App, Ui


def number(text: str) -> float:
    try:
        return float(text)
    except ValueError:
        return 0.0


def build(ui: Ui) -> None:
    amount = ui.state("40")
    people = ui.state("2")
    has_tip = ui.state(False)

    # The line follows all three, so no handler has to think of it.
    share = amount.combine(
        people, lambda amount, people: number(amount) / number(people)
    ).combine(
        has_tip,
        lambda share, has_tip: f"Each pays {share * (1.1 if has_tip else 1.0):.2f}",
    )

    amount_field = (
        ui.text_input()
        .id("amount")
        .accessible_label("Amount")
        .grow(1)
        .value(amount)
        .on_change(amount.set)
    )
    people_field = (
        ui.select()
        .id("people")
        .accessible_label("People")
        .options(["1", "2", "3", "4"])
        .value(people)
        .on_change(people.set)
    )
    tip = (
        ui.checkbox()
        .id("tip")
        .text("Add 10% tip")
        .checked(has_tip)
        .on_change(has_tip.set)
    )

    ui.window().id("main").title("Split the bill").width(360).child(
        ui.column()
        .padding(16)
        .gap(12)
        .align(Align.STRETCH)
        .child(
            ui.row()
            .gap(8)
            .align(Align.CENTER)
            .child(ui.label().text("Amount"))
            .child(amount_field)
        )
        .child(
            ui.row()
            .gap(8)
            .align(Align.CENTER)
            .child(ui.label().text("People"))
            .child(people_field)
        )
        .child(tip)
        .child(ui.label().id("share").text(share))
    )


if __name__ == "__main__":
    App("dev.nativane.GuideCheck").run(build)
```

**Go**

```go
// The program of the guide "Check an application": it splits a bill. This is how
// it is after the guide has repaired guide_check_first.
package main

import (
	"fmt"
	"log"
	"strconv"

	nativane "github.com/ventrion/nativane/bindings/go"
)

// number is 0 for a text that is not one.
func number(text string) float64 {
	value, _ := strconv.ParseFloat(text, 64)
	return value
}

func main() {
	if err := nativane.NewApp("dev.nativane.GuideCheck").Run(build); err != nil {
		log.Fatal(err)
	}
}

func build(ui nativane.UI) error {
	amount := nativane.NewState(ui, "40")
	people := nativane.NewState(ui, "2")
	hasTip := nativane.NewState(ui, false)

	// The line follows all three, so no handler has to think of it.
	each := nativane.Combine(amount, people, func(amount, people string) float64 {
		return number(amount) / number(people)
	})
	share := nativane.Combine(each, hasTip, func(share float64, hasTip bool) string {
		if hasTip {
			share *= 1.1
		}
		return fmt.Sprintf("Each pays %.2f", share)
	})

	amountField := ui.TextInput().
		ID("amount").
		AccessibleLabel("Amount").
		Grow(1).
		BindValue(amount).
		OnChange(amount.Set)
	peopleField := ui.Select().
		ID("people").
		AccessibleLabel("People").
		Options("1", "2", "3", "4").
		BindValue(people).
		OnChange(people.Set)
	tip := ui.Checkbox().
		ID("tip").
		Text("Add 10% tip").
		BindChecked(hasTip).
		OnChange(hasTip.Set)

	ui.Window().ID("main").Title("Split the bill").Width(360).Child(
		ui.Column().Padding(16).Gap(12).Align(nativane.AlignStretch).Children(
			ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
				ui.Label().Text("Amount"), amountField,
			),
			ui.Row().Gap(8).Align(nativane.AlignCenter).Children(
				ui.Label().Text("People"), peopleField,
			),
			tip,
			ui.Label().ID("share").BindText(share),
		),
	)
	return nil
}
```

**TypeScript**

```ts
// The program of the guide "Check an application": it splits a bill. This is how it is after
// the guide has repaired guide_check_first.

import { run, type Ui } from "nativane";

/** 0 for a text that is not a number. */
function number(text: string): number {
  return Number(text) || 0;
}

function build(ui: Ui): void {
  const amount = ui.state("40");
  const people = ui.state("2");
  const hasTip = ui.state(false);

  // The line follows all three, so no handler has to think of it.
  const share = amount
    .combine(people, (amount, people) => number(amount) / number(people))
    .combine(hasTip, (share, hasTip) => `Each pays ${(share * (hasTip ? 1.1 : 1)).toFixed(2)}`);

  const amountField = ui.textInput()
    .id("amount")
    .accessibleLabel("Amount")
    .grow(1)
    .value(amount)
    .onChange((text) => amount.set(text));
  const peopleField = ui.select()
    .id("people")
    .accessibleLabel("People")
    .options(["1", "2", "3", "4"])
    .value(people)
    .onChange((chosen) => people.set(chosen));
  const tip = ui.checkbox()
    .id("tip")
    .text("Add 10% tip")
    .checked(hasTip)
    .onChange((isChecked) => hasTip.set(isChecked));

  ui.window().id("main").title("Split the bill").width(360).child(
    ui.column()
      .padding(16)
      .gap(12)
      .align("stretch")
      .child(ui.row().gap(8).align("center").child(ui.label().text("Amount")).child(amountField))
      .child(ui.row().gap(8).align("center").child(ui.label().text("People")).child(peopleField))
      .child(tip)
      .child(ui.label().id("share").text(share)),
  );
}

await run("dev.nativane.GuideCheck", build);
```

**C#**

```csharp
// The program of the guide "Check an application": it splits a bill. This is how it is after
// the guide has repaired `guide_check_first`.
using System;
using System.Globalization;
using Nativane;

new App("dev.nativane.GuideCheck").Run(ui =>
{
    var amount = ui.State("40");
    var people = ui.State("2");
    var hasTip = ui.State(false);

    // The line follows all three, so no handler has to think of it.
    var share = amount
        .Combine(people, (amount, people) => Number(amount) / Number(people))
        .Combine(hasTip, (share, hasTip) =>
            FormattableString.Invariant($"Each pays {share * (hasTip ? 1.1 : 1):F2}"));

    var amountField = ui.TextInput().Id("amount").AccessibleLabel("Amount").Grow(1)
        .Value(amount).OnChange(amount.Set);
    var peopleField = ui.Select().Id("people").AccessibleLabel("People").Options("1", "2", "3", "4")
        .Value(people).OnChange(people.Set);
    var tip = ui.Checkbox().Id("tip").Text("Add 10% tip").Checked(hasTip).OnChange(hasTip.Set);

    ui.Window().Id("main").Title("Split the bill").Width(360).Child(
        ui.Column().Padding(16).Gap(12).Align(Align.Stretch).Children(
            ui.Row().Gap(8).Align(Align.Center).Children(ui.Label().Text("Amount"), amountField),
            ui.Row().Gap(8).Align(Align.Center).Children(ui.Label().Text("People"), peopleField),
            tip,
            ui.Label().Id("share").Text(share)));
});

static double Number(string text) =>
    double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out var number)
        ? number : 0;
```

<!-- end code -->

## Where to read on

- The skill has all commands, their exit codes and what to do for each issue: [skills/nativane](../../skills/nativane/SKILL.md).
- The reference for [Rust](../../skills/nativane/reference/rust.md), [C++](../../skills/nativane/reference/cpp.md), [Python](../../skills/nativane/reference/python.md), [Go](../../skills/nativane/reference/go.md), [TypeScript](../../skills/nativane/reference/typescript.md) and [C#](../../skills/nativane/reference/csharp.md).
