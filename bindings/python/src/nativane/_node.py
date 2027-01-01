"""What the handles of all widget kinds have in common. The kinds themselves are
generated, in `_widgets.py`."""

from __future__ import annotations

import sys
from collections.abc import Callable, Iterable
from ctypes import byref, c_uint64
from typing import TYPE_CHECKING, Any, Self, TypeVar

from ._abi import OK
from ._callbacks import (
    hold,
    is_held,
    release,
    run_bool_event,
    run_effect,
    run_event,
    run_string_event,
    run_value,
)
from ._errors import Call, Error, Given
from ._library import library
from ._signal import Cell, Signal
from ._values import PropertyType, Refused

if TYPE_CHECKING:
    from ._ui import UiBase
    from ._widgets import Menu

    Function = Callable[..., Any]

T = TypeVar("T")


class Node:
    """A node of any kind. This is a handle: it refers to the node, and does not
    keep it. Whatever is done with a node that was destroyed is an error."""

    __module__ = "nativane"
    __slots__ = ("__weakref__", "_id", "_ui")

    _ui: UiBase
    # 0 if it could not be made. That was reported, so whatever is done with it is
    # not.
    _id: int

    def __init__(self, ui: UiBase, node: int) -> None:
        self._ui = ui
        self._id = node

    def __repr__(self) -> str:
        return f"<{type(self).__name__} {self._id:#x}>"

    @property
    def node_id(self) -> int | None:
        """The ``nva_node`` of the C ABI, for tools and tests that work below this
        API. ``None`` if the node could not be made, which is an error of its
        own."""
        return self._id or None

    def _call(self, method: str) -> Call:
        return Call(type(self).__name__, method)

    def _is_out_of_reach(self, method: str) -> bool:
        return self._ui._is_out_of_reach(type(self).__name__, method)

    def _change(self, method: str, function: Function, *arguments: object) -> None:
        """Does something with the node, and reports the error."""
        if not self._id or self._is_out_of_reach(method):
            return
        if function(self._id, *arguments) != OK:
            self._ui._refused(self._call(method))


class Destroyable(Node):
    """The kinds that an application takes away by destroying them."""

    __slots__ = ()

    def destroy(self) -> None:
        """Destroys it with all that is in it. Its handlers are released, and using
        it again is an error."""
        self._change("destroy", library.nva_node_destroy)


class Child(Destroyable):
    """A node that can be in another one: every kind but those with a window of
    their own, ``Window``, ``Dialog`` and ``Message``. A function
    that makes a part of an interface returns it, or the kind itself if its caller
    goes on with it."""

    __module__ = "nativane"
    __slots__ = ()

    def scroll_into_view(self) -> Self:
        """Scrolls every ``ScrollView`` that it is in, as far as needed to show it,
        when all changes made so far are shown. In each ``ScrollView`` the last call
        before that counts. Without effect if it is not shown by then."""
        self._change("scroll_into_view", library.nva_node_scroll_into_view)
        return self

    def detach(self) -> None:
        """Takes it out of its parent. It keeps its state and can be a child again.

        Until then it is alive, with its handlers and what they hold: use
        ``destroy`` if it is not needed again.
        """
        self._change("detach", library.nva_node_detach)


class HasContextMenu(Node):
    """The kinds at which a menu can open."""

    __slots__ = ()

    def context_menu(self, menu: Menu) -> Self:
        """Opens this ``Menu`` when the user asks for one here, as with the right
        button. Where several nodes at one place have one, it is that of the
        innermost. A ``Menu`` that is in a ``Window`` or belongs to another node is an
        error.

        It goes with this node, and the one that this had so far is destroyed. A
        shortcut in it is shown and does nothing: give it to an item of the bar."""
        if self._id and _is_node(self, "context_menu", menu) and menu._id:
            self._change("context_menu", library.nva_node_set_context_menu, menu._id)
        return self

    def remove_context_menu(self) -> Self:
        """Destroys the ``Menu`` that ``context_menu`` has set."""
        self._change("remove_context_menu", library.nva_node_remove_context_menu)
        return self


class TakesChild(Node):
    """The kinds that take one child."""

    __slots__ = ()

    def child(self, child: Child) -> Self:
        """Puts a node into it. It takes only one, so take the present one out first
        with its ``destroy`` or ``detach``. A Window takes any number of Menus
        besides."""
        _append(self, "child", child)
        return self


class TakesChildren(Node):
    """The kinds that take any number of children."""

    __slots__ = ()

    def child(self, child: Child) -> Self:
        """Adds a node after its other children. One that is a child already, here or
        elsewhere, is moved."""
        _append(self, "child", child)
        return self

    def children(self, children: Iterable[Child]) -> Self:
        """Adds several nodes, as ``child`` does."""
        if not self._id or self._is_out_of_reach("children"):
            return self
        try:
            # The characters of a text are no nodes either.
            nodes = None if isinstance(children, str) else iter(children)
        except TypeError:
            nodes = None
        if nodes is None:
            what = self._ui._shown(children)
            message = f"takes several nodes, in a list for example, not {what}"
            self._ui._report(self._call("children").error(message))
            return self
        for child in nodes:
            _append(self, "children", child)
        return self

    def insert(self, index: int, child: Child) -> Self:
        """The same as ``child``, but the node is at ``index`` afterwards, counted
        from 0."""
        if not self._id or not _is_node(self, "insert", child):
            return self
        # A bool is an int in Python, but True is no position.
        if not isinstance(index, int) or isinstance(index, bool) or index < 0:
            message = f"takes a position counted from 0, not {self._ui._shown(index)}"
            self._ui._report(self._call("insert").error(message))
        elif child._id:
            # What is too large for the library is too large for any node.
            index = min(index, sys.maxsize)
            self._change("insert", library.nva_node_insert, child._id, index)
        return self

    def clear(self) -> Self:
        """Destroys all its children."""
        self._change("clear", library.nva_node_clear)
        return self


class Focusable(Node):
    """The kinds whose control can have the keyboard focus."""

    __slots__ = ()

    def focus(self) -> Self:
        """Gives it the keyboard focus, when all changes made so far are shown. The
        last call before that counts. Without effect if it is not shown or not
        enabled by then."""
        self._change("focus", library.nva_node_focus)
        return self


class Followable(Node):
    """The kinds that hold a widget of the platform, which can follow a signal."""

    __slots__ = ()

    def follow(self, signal: Signal[T], function: Callable[[T], object]) -> Self:
        """Has the widget in it follow a state or a signal: the function gets the value
        and shows it in the widget, whose properties Nativane does not know::

            level = ui.state(0.5)
            bar = Gtk.LevelBar()
            ui.native_host().content(bar).follow(level, bar.set_value)

        It never runs inside this call: first after the function or handler that makes
        it, in the turn that shows the interface or the change. Then it runs after each
        handler that has changed the signal, once, with the value of that moment.

        The function may do whatever a handler may. Nothing but the signal is followed,
        so ``combine`` several, or call this for each: a second call adds a function and
        replaces none.

        It ends with the node. Until then it also runs while the host is hidden, is in
        no window or has no widget.
        """
        follow(self, "follow", signal, function)
        return self


class Closable(Node):
    """The kinds that can be closed."""

    __slots__ = ()

    def close(self) -> None:
        """Closes it: runs the handler of ``on_closed``, and then destroys it with
        all that is in it. Closing it again does nothing until then, and is an error
        later."""
        self._change("close", library.nva_node_close)


class Openable(Node):
    """The kinds that are shown over a window."""

    __slots__ = ()

    def open(self, owner: Closable) -> None:
        """Shows it over ``owner``, a `Window` or a `Dialog`, and does not wait for what
        the user does with it. While it is shown, the user cannot operate the windows
        that it is in front of, and everything else goes on.

        It goes with ``owner`` at the latest. A `Dialog` is open until it is closed; the
        first answer destroys a `Message`, after its handler. Opening it again is an
        error: make a new one."""
        if not self._id or self._is_out_of_reach("open"):
            return
        if not isinstance(owner, Closable):
            message = f"takes a Window or Dialog, not {self._ui._shown(owner)}"
            self._ui._report(self._call("open").error(message))
        elif owner._id:
            self._change("open", library.nva_node_open, owner._id)


def _append(parent: Node, method: str, child: Child) -> None:
    if parent._id and _is_node(parent, method, child) and child._id:
        parent._change(method, library.nva_node_append, child._id)


def set_node(
    node: Node,
    method: str,
    set_: Callable[[int, int], int],
    other: Child,
) -> None:
    """Sets a property whose value is another node."""
    if node._id and _is_node(node, method, other) and other._id:
        node._change(method, set_, other._id)


def _is_node(parent: Node, method: str, child: object) -> bool:
    if parent._is_out_of_reach(method):
        return False
    if isinstance(child, Node):
        return True
    message = f"takes a node, not {parent._ui._shown(child)}"
    parent._ui._report(parent._call(method).error(message))
    return False


def create(ui: UiBase, method: str, new: Function) -> int:
    """Makes a node, for the methods of `Ui`."""
    if ui._is_out_of_reach("Ui", method):
        return 0
    node: int = new(ui._app)
    if not node:
        ui._refused(Call("Ui", method))
    return node


def set_property(
    node: Node,
    method: str,
    ty: PropertyType,
    set_value: Function,
    bind: Function,
    value: object,
) -> None:
    """Sets a property, or has it follow a signal."""
    if not node._id or node._is_out_of_reach(method):
        return
    if isinstance(value, Signal):
        _bind(node, method, ty, bind, value)
        return
    try:
        arguments = ty.arguments(value)
    except Refused as refused:
        node._ui._report(_wrong(node._ui, node._call(method), refused, value))
        return
    if set_value(node._id, *arguments) != OK:
        node._ui._refused(node._call(method))


def _bind(
    node: Node, method: str, ty: PropertyType, bind: Function, signal: Signal[Any]
) -> None:
    call = node._call(method)
    # One that could not be made never changes, so the property depends on nothing.
    count = 1 if signal._id else 0
    value = _BoundValue(node._ui, call, ty, signal._cell)
    signals = byref(c_uint64(signal._id))
    if bind(node._id, signals, count, run_value, hold(value), release) != OK:
        node._ui._refused(call)
    node._ui._leave_if_asked()


class _BoundValue:
    """Passes the value of a signal to a property."""

    __slots__ = ("_call", "_cell", "_pass_on", "_type", "_ui")

    def __init__(self, ui: UiBase, call: Call, ty: PropertyType, cell: Cell) -> None:
        self._ui = ui
        self._call = call
        self._type = ty
        self._pass_on = getattr(library, ty.pass_on)
        self._cell = cell

    def run(self, out: int) -> None:
        if not self._cell.has_value:
            # The property stays as it is.
            return
        value = self._cell.value
        try:
            if self._pass_on(out, *self._type.arguments(value)) != OK:
                self._ui._refused(self._call)
        except Refused as refused:
            self._ui._report(_wrong(self._ui, self._call, refused, value))
        except BaseException as error:
            self._ui._failed(self._call, error)


def _wrong(ui: UiBase, call: Call, takes: Refused, value: object) -> Error:
    message = f'property "{call.method}" takes {takes}, not {ui._shown(value)}'
    return call.error(message)


class _Handler:
    """A function for an event."""

    __slots__ = ("_given", "_ui")

    def __init__(self, ui: UiBase, call: Call, function: Function) -> None:
        self._ui = ui
        self._given = Given(call, function)

    def run(self, *payload: object) -> None:
        try:
            self._given.run(*payload)
        except BaseException as error:
            self._ui._failed(self._given.call, error)


class _ColumnClick:
    """What a click on a TableColumn does: first records are sorted, then the
    application hears of it. The library has one callback for both."""

    __slots__ = ("__weakref__", "_ui", "heard", "sort")

    def __init__(self, ui: UiBase) -> None:
        self._ui = ui
        self.heard: _Handler | None = None
        # Of the records that named the column last, which are told by their signal.
        self.sort: tuple[int, Call, Callable[[], None]] | None = None

    def run(self) -> None:
        heard, sort = self.heard, self.sort
        if sort is not None:
            _, call, function = sort
            try:
                function()
            except BaseException as error:
                self._ui._failed(call, error)
        if heard is not None:
            heard.run()


def column_click(node: Node, call: Call) -> _ColumnClick | None:
    """That of this TableColumn, or ``None`` if the library has refused it."""
    ui = node._ui
    click = ui._columns.get(node._id)
    # One that the library has released is that of a column that is gone.
    if click is not None and is_held(click):
        return click
    click = _ColumnClick(ui)
    status = library.nva_table_column_on_click(
        node._id, run_event, hold(click), release
    )
    if status != OK:
        ui._refused(call)
        return None
    ui._columns[node._id] = click
    return click


class _Follower:
    """A function for the values of a signal."""

    # The value and not the signal, so that the signal can be released.
    __slots__ = ("_cell", "_handler")

    def __init__(self, handler: _Handler, cell: Cell) -> None:
        self._handler = handler
        self._cell = cell

    def run(self) -> None:
        if self._cell.has_value:
            self._handler.run(self._cell.value)


EVENT = run_event
STRING_EVENT = run_string_event
BOOL_EVENT = run_bool_event


def set_handler(
    node: Node, method: str, run: object, set_function: Function, handler: Function
) -> None:
    """Sets the handler of an event. `run` is the C function for its payload."""
    if not node._id or node._is_out_of_reach(method):
        return
    call = node._call(method)
    if not is_function(node._ui, call, handler):
        return
    entry = _Handler(node._ui, call, handler)
    # The click on a header may sort records as well, which the column keeps.
    if method == "on_click" and type(node).__name__ == "TableColumn":
        click = column_click(node, call)
        if click is not None:
            click.heard = entry
        return
    if set_function(node._id, run, hold(entry), release) != OK:
        node._ui._refused(call)


def follow(node: Node, method: str, signal: Signal[Any], function: Function) -> None:
    """Gives the value of a signal to a function, in the next turn and whenever it has
    changed, until the node is destroyed."""
    if not node._id or node._is_out_of_reach(method):
        return
    ui, call = node._ui, node._call(method)
    if not isinstance(signal, Signal):
        ui._report(call.error(f"takes a signal, not {ui._shown(signal)}"))
        return
    if not is_function(ui, call, function):
        return
    entry = _Follower(_Handler(ui, call, function), signal._cell)
    # One that could not be made never changes, but may have a value.
    count = 1 if signal._id else 0
    signals = byref(c_uint64(signal._id))
    new = library.nva_effect_new
    if not new(node._id, signals, count, run_effect, hold(entry), release):
        ui._refused(call)


def is_function(ui: UiBase, call: Call, function: object) -> bool:
    if callable(function):
        return True
    message = f"takes a function, not {ui._shown(function)}"
    if function is None:
        message += " (is it called here, as in `save()`, instead of named?)"
    ui._report(call.error(message))
    return False
