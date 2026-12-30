"""What the handlers of a scenario have been told, for the check to see. It is
`Log` of the crate `nativane-conformance` in Python."""

from nativane import Label, Ui


class Log:
    """The handlers write each event into it, and the check reads it through the
    inspection."""

    def __init__(self, ui: Ui) -> None:
        self._ui = ui
        self._lines = ui.state("")

    def label(self) -> Label:
        """The Label with the text. It has to be somewhere in a window."""
        return self._ui.label().id("log").visible(False).text(self._lines)

    def event(self, id: str, event: str) -> None:
        self._write(f"{id}.{event}")

    def event_with(
        self, id: str, event: str, value: str | bool | float | list[str]
    ) -> None:
        if isinstance(value, list):
            value = " ".join(value)
        elif isinstance(value, bool):
            value = "true" if value else "false"
        elif isinstance(value, float):
            # As the other languages write it: a whole number without a point.
            value = int(value) if value.is_integer() else value
        self._write(f"{id}.{event}: {value}")

    def _write(self, line: str) -> None:
        self._lines.update(lambda lines: f"{lines}{line}\n")
