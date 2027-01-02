"""Prints the tree that a screen reader reads, of the applications whose name contains the
argument: role, name, description, states, relations and attributes. See README.md."""
import sys

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402

STATES = ("focusable", "focused", "selected", "checked", "expanded", "modal", "invalid_entry",
          "required", "read_only", "busy", "active", "pressed")
MOST = 12


def describe(node):
    role = node.get_role_name()
    parts = [role, repr(node.get_name() or "")]
    if node.get_description():
        parts.append(f"description={node.get_description()!r}")
    states = node.get_state_set()
    on = [name for name in STATES if states.contains(getattr(Atspi.StateType, name.upper()))]
    if not states.contains(Atspi.StateType.SENSITIVE):
        on.append("INSENSITIVE")
    if not states.contains(Atspi.StateType.SHOWING):
        on.append("hidden")
    parts.append(",".join(on))
    for relation in node.get_relation_set():
        targets = [relation.get_target(i).get_name() or relation.get_target(i).get_role_name()
                   for i in range(relation.get_n_targets())]
        parts.append(f"{relation.get_relation_type().value_nick}={targets}")
    attributes = {k: v for k, v in (node.get_attributes() or {}).items() if k != "toolkit"}
    if attributes:
        parts.append(str(attributes))
    if node.get_value_iface():
        value = node.get_value_iface()
        parts.append(f"value={value.get_current_value():g} in {value.get_minimum_value():g}"
                     f"..{value.get_maximum_value():g}")
    if node.get_text_iface() and role not in ("label", "static"):
        parts.append(f"text={Atspi.Text.get_text(node, 0, 60)!r}")
    if node.get_table_iface():
        table = node.get_table_iface()
        parts.append(f"rows={table.get_n_rows()} columns={table.get_n_columns()}")
    return " ".join(part for part in parts if part)


def walk(node, depth):
    print("  " * depth + describe(node))
    count = node.get_child_count()
    for i in range(min(count, MOST)):
        child = node.get_child_at_index(i)
        if child:
            walk(child, depth + 1)
    if count > MOST:
        print("  " * (depth + 1) + f"... {count - MOST} more of {count}")


desktop = Atspi.get_desktop(0)
for i in range(desktop.get_child_count()):
    application = desktop.get_child_at_index(i)
    if application and sys.argv[1] in (application.get_name() or ""):
        walk(application, 0)
