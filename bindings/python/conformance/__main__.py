"""The program in Python of the suite for bindings. The comment in
`crates/nativane-conformance/src/bin/nativane-binding/main.rs` says what it does.

    python bindings/python/conformance <scenario>
"""

import sys

import failures
import outside
import scenarios
from every import every

from nativane import App

INTERFACES = {
    "every": every,
    "signals": scenarios.signals,
    "children": scenarios.children,
    "records": scenarios.records,
    "list": scenarios.list_,
    "windows": scenarios.windows,
    "scrolling": scenarios.scrolling,
    "context_menu": scenarios.context_menu,
    "clipboard": scenarios.clipboard,
    "quit": scenarios.quit,
    "errors": failures.errors,
    "no_window": failures.no_window,
    "content": outside.content,
    "post": outside.post,
    "flood": outside.flood,
}

# Those that set the handler for errors, too.
APPLICATIONS = {
    "later_errors": failures.later_errors,
    "failing_handler": failures.failing_handler,
}


def main() -> None:
    scenario = sys.argv[-1]
    app = App("dev.nativane.Binding")
    if scenario in APPLICATIONS:
        APPLICATIONS[scenario](app)
    elif scenario in INTERFACES:
        app.run(INTERFACES[scenario])
    else:
        sys.exit(f"there is no scenario {scenario!r}")


main()
