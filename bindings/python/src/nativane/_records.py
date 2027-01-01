"""Records: many items with keys, which change in place (ADR 0022), and the Tables
and Lists that show them.

Who holds what (ADR 0012, and `_signal.py` for signals):

- `_Items` holds the records and finds them by their keys, and nothing else;
- the `Records` that the application has holds these and the source that tells the
  signals of a change;
- what a Table or a List has, `_Cells` or `_Built`, holds the items and the function
  that makes a row, never the `Records`, which know it by a weak reference;
- the signal that the row of a List gets holds the value in a `Cell`, and what reads
  it, `_Reading`, holds the items and the key of the record.

The functions of the application that read the records only compute: nothing changes
while one runs, so a place that was looked up stays right until it is used. The library
refuses to change records or states while a List builds a row, too.
"""

from __future__ import annotations

import ctypes
import weakref
from collections.abc import Callable, Iterable, Iterator, Sequence
from itertools import islice, repeat
from typing import TYPE_CHECKING, Any, Generic, NoReturn, Self, TypeVar, overload

from ._abi import OK
from ._callbacks import (
    hold,
    is_held,
    release,
    run_cells,
    run_find,
    run_keys,
    run_recompute,
    run_row,
)
from ._errors import (
    ONLY_COMPUTES,
    OTHER_APPLICATION,
    READ_RECORDS,
    Call,
    Error,
    Given,
    summary,
    without_our_frames,
)
from ._library import last_error, library
from ._node import Child, Node, column_click
from ._signal import Cell, Signal, derive, takes
from ._values import STRINGS, Refused, Texts, all_utf8, text_list, utf8

if TYPE_CHECKING:
    from _typeshed import SupportsRichComparison

    from ._ui import UiBase
    from ._widgets import TableColumn

T = TypeVar("T")
T_co = TypeVar("T_co", covariant=True)
R = TypeVar("R")
U = TypeVar("U")

# What a Table or a List takes: `MAX_RECORDS` of the library.
_MOST = 100_000_000


class _Wrong(Exception):
    """What is wrong with a call. It changes nothing then."""


class _Items(Generic[T]):
    """The records in their order, each with its key in UTF-8, as the library takes
    and gives it."""

    __slots__ = ("_places", "_settled", "keys", "records", "showing", "updating")

    def __init__(self) -> None:
        self.records: list[T] = []
        self.keys: list[bytes] = []
        self._places: dict[bytes, int] = {}
        # The places before this one are right. Those of the records after it are at
        # least as large as this, and are set again when one of them is needed. So
        # many records can come in at the front with little work for each, and nobody
        # waits for the places after a sort who does not look for any.
        self._settled = 0
        # What the Tables and Lists have that show them.
        self.showing: list[weakref.ref[_Shown]] = []
        # The keys of the records that `update` changes just now, the innermost last,
        # and whether that record was replaced meanwhile.
        self.updating: list[tuple[bytes, list[bool]]] = []

    def replace_all(self, records: list[T], places: dict[bytes, int]) -> list[T]:
        """`places` has the keys of all in their order: `Records._places_of`.

        Returns the old records, for the caller to drop when all is as it will be:
        their `__del__` may change these."""
        old = self.records
        self.records, self.keys, self._places = records, list(places), places
        self._settled = len(places)
        return old

    def insert(self, index: int, record: T, key: bytes) -> None:
        if index == self._settled == len(self.keys):
            self._settled += 1
        else:
            self._settled = min(self._settled, index)
        self.records.insert(index, record)
        self.keys.insert(index, key)
        self._places[key] = index

    def remove(self, index: int) -> T:
        """Returns the record, for the caller to drop like those of `replace_all`."""
        self._settled = min(self._settled, index)
        record = self.records.pop(index)
        del self._places[self.keys.pop(index)]
        return record

    def move(self, place: int, to: int) -> None:
        self._settled = min(self._settled, place, to)
        self.records.insert(to, self.records.pop(place))
        self.keys.insert(to, self.keys.pop(place))

    def reorder(self, places: list[int]) -> None:
        """Puts at each place the record that was at the one named for it."""
        self.records = list(map(self.records.__getitem__, places))
        self.keys = list(map(self.keys.__getitem__, places))
        self._settled = 0

    def place(self, key: bytes) -> int | None:
        """Where the record with this key is."""
        place = self._places.get(key)
        if place is None or place < self._settled:
            return place
        self._settle()
        return self._places[key]

    def places(self, keys: list[bytes]) -> list[int]:
        """Where the records with these keys are, and -1 for each that is not there."""
        self._settle()
        return list(map(self._places.get, keys, repeat(-1)))

    def _settle(self) -> None:
        start, end = self._settled, len(self.keys)
        if start < end:
            keys = islice(self.keys, start, None)
            self._places.update(zip(keys, range(start, end), strict=True))
            self._settled = end


class _View(Sequence[T_co]):
    """The records as the function of `map` sees them, which copies nothing and
    changes nothing."""

    __slots__ = ("_items",)

    def __init__(self, items: _Items[T_co]) -> None:
        self._items = items

    def __len__(self) -> int:
        return len(self._items.records)

    def __iter__(self) -> Iterator[T_co]:
        return iter(self._items.records)

    @overload
    def __getitem__(self, index: int) -> T_co: ...
    @overload
    def __getitem__(self, index: slice) -> list[T_co]: ...
    def __getitem__(self, index: int | slice) -> T_co | list[T_co]:
        return self._items.records[index]

    def __repr__(self) -> str:
        return repr(self._items.records)


# The values of `SortOrder` for the `sort` of a column.
_NO_ARROW, _ASCENDING, _DESCENDING = 601, 602, 603


class _Sorted(Generic[T]):
    """The order in which records are kept."""

    __slots__ = ("column", "is_reversed", "key")

    def __init__(self, column: int, key: Callable[[T], Any], is_reversed: bool) -> None:
        # That which was named or clicked for it. The order stays without it.
        self.column = column
        self.key = key
        self.is_reversed = is_reversed

    def places_of(self, records: list[T]) -> list[int]:
        """The places of the records in this order, equal ones as they are."""
        by = list(map(self.key, records))
        return sorted(range(len(by)), key=by.__getitem__, reverse=self.is_reversed)

    def _is_before(self, one: Any, other: Any) -> bool:
        return bool(other < one if self.is_reversed else one < other)

    def place_of_new(self, records: list[T], record: T) -> int:
        """After those that are equal to it."""
        new = self.key(record)
        return self._first(
            0, len(records), lambda i: self._is_before(new, self.key(records[i]))
        )

    def place_of_changed(self, records: list[T], place: int, record: T) -> int:
        """Where the record at ``place`` belongs when it is ``record``: no further than
        it has to go."""
        new, count = self.key(record), len(records)
        if place > 0 and self._is_before(new, self.key(records[place - 1])):
            return self._first(
                0, place, lambda i: self._is_before(new, self.key(records[i]))
            )
        if place + 1 < count and self._is_before(self.key(records[place + 1]), new):
            after = self._first(
                place + 1,
                count,
                lambda i: not self._is_before(self.key(records[i]), new),
            )
            return after - 1
        return place

    @staticmethod
    def _first(low: int, high: int, is_there: Callable[[int], bool]) -> int:
        """The first place from ``low`` to ``high`` for which ``is_there``, which is
        so for all after it. ``high`` if there is none."""
        while low < high:
            middle = (low + high) // 2
            if is_there(middle):
                high = middle
            else:
                low = middle + 1
        return low


class Records(Generic[T]):
    """Many items of the application, each with a key, which a ``Table`` or a ``List``
    shows. ``Ui.records`` makes them::

        files = ui.records(read_folder(), key=lambda file: file.path)
        ui.label().text(files.map(lambda files: f"{len(files)} files"))
        (
            ui.table()
            .child(ui.table_column().text("Name").grow(1))
            .child(ui.table_column().text("Size").width(90))
            .records(files, lambda file: [file.name, f"{file.size} kB"])
        )

        files.update("src/main.rs", lambda file: replace(file, size=12))
        files.sort(key=lambda file: file.size)

    A List shows them as rows of nodes, which a function builds from the signal of a
    record::

        ui.list().records(files, lambda file: ui.label().text(file.map(str)))

    They are a signal like a ``State`` with a list, but a change copies and compares
    nothing except the record that it is about, and finds it by its key without a
    search. So 100,000 records are no more trouble than ten.

    The key is a ``str`` that belongs to one record alone and stays the same, such as a
    path or the number in a database. Two records with the same key are an error, and so
    is an empty key.

    The records are the objects themselves and not copies. One that the application
    has changed in place, as an object with attributes can be, has to be given to
    ``put`` or ``update``, or nobody learns of it. A frozen ``dataclass`` with
    ``dataclasses.replace`` cannot be forgotten.

    The functions that make a key, the texts of a row or an order only compute: they
    change nothing, like that of ``map``. A change from there is an error, as it is on
    another thread than that of the application, and once that has ended, and so it is
    in the function that builds a row of a List. An exception that a function raises
    leaves the method that was given it, except for that of ``records`` of a Table or
    a List, which runs later.

    ``insert`` and ``remove`` have to move every record after the one they are about. So
    take many records out with one ``set`` of those that stay, and put many in in the
    same way.

    Records live as long as a handle, a signal, a Table or a List needs them, and one
    that is replaced or removed goes at once.
    """

    __module__ = "nativane"
    __slots__ = ("__weakref__", "_items", "_key", "_sorted", "_source", "_ui")

    def __init__(self, ui: UiBase, source: int, key: Callable[[T], str]) -> None:
        self._ui = ui
        self._key = key
        self._items: _Items[T] = _Items()
        self._sorted: _Sorted[T] | None = None
        cell = Cell()
        cell.value = _View(self._items)
        # The signal that others depend on. Its number is 0 if it could not be made.
        self._source: Signal[Sequence[T]] = Signal(ui, source, cell)

    def __repr__(self) -> str:
        # On another thread they may be changing.
        if self._ui._is_elsewhere:
            return "<Records>"
        return f"<Records {len(self._items.records)}>"

    def __bool__(self) -> NoReturn:
        raise TypeError(
            "records are neither true nor false: make a signal from them, as with "
            "`files.map(len)`"
        )

    @property
    def signal_id(self) -> int | None:
        """The ``nva_signal`` of the C ABI, for tools and tests that work below this
        API. ``None`` if it could not be made, which is an error of its own."""
        return self._source.signal_id

    def get(self, key: str) -> T | None:
        """The record with this key, or ``None`` if there is none. On another thread
        than that of the application it is an error, and ``None``.

        In a function that computes a signal it is an error, as that would not follow
        the record: ``selected`` gives a signal of it. So is ``all``, for which there
        is ``map``."""
        if self._ui._ended is None and self._is_out_of_reach("get"):
            return None
        if self._ui._functions:
            self._ui._reads(self._source._id, READ_RECORDS)
        place = self._find("get", key)
        return None if place is None else self._items.records[place]

    def all(self) -> list[T]:
        """A new list of all records, in their order. On another thread than that of
        the application it is an error, and the list is empty."""
        if self._ui._ended is None and self._is_out_of_reach("all"):
            return []
        if self._ui._functions:
            self._ui._reads(self._source._id, READ_RECORDS)
        return list(self._items.records)

    def map(self, function: Callable[[Sequence[T]], U]) -> Signal[U]:
        """A signal whose value is ``function`` of all records, in their order. It is
        computed again after every change of one of them::

            open_count = tasks.map(lambda tasks: sum(not t.is_done for t in tasks))

        The function gets them in a sequence that only shows them, so it takes a copy
        of what is to stay. ``all`` reads them without a signal.
        """
        return derive(self._ui, "Records", "map", function, self._source)

    def selected(self, keys: Signal[Texts]) -> Signal[list[T]]:
        """A signal of the records with these keys, such as those that are selected in
        a Table. They are in the order of the records, and a key that no record has,
        as that of one that was removed, is left out. The signal follows both, and
        looks only at these records::

            title = tasks.selected(chosen).map(
                lambda found: found[0].title if found else "Nothing is selected"
            )

        A record may be changed in place, so it counts as changed with every change of
        a record, unless none is selected.
        """
        ui, items = self._ui, self._items
        call = Call("Records", "selected")
        if not isinstance(keys, Signal):
            if not self._is_out_of_reach("selected"):
                ui._report(call.error(f"takes a signal of keys, not {ui._shown(keys)}"))
            return Signal(ui, 0, Cell())

        def select(_: object, keys: object) -> list[T]:
            try:
                wanted = all_utf8(keys)
            except Refused as refused:
                message = f"takes keys in {refused}, not {ui._shown(keys)}"
                ui._report(call.error(message))
                return []
            places = {items.place(key) for key in wanted}
            return [
                items.records[p] for p in sorted(p for p in places if p is not None)
            ]

        return derive(
            ui, "Records", "selected", select, self._source, keys, is_same=_are_none
        )

    def put(self, record: T) -> None:
        """Puts a record in the place of the one with the same key, or after all others
        if there is none."""
        if not self._is_open("put"):
            return
        items = self._items
        try:
            key = self._key_of(record)
            place = items.place(key)
            if place is None:
                self._check_number(len(items.keys) + 1)
                to = self._place_of_new(record)
            else:
                to = self._place_of_changed(place, record)
        except _Wrong as wrong:
            self._refuse("put", wrong)
            return
        if not self._announce("put"):
            return
        if place is None:
            items.insert(to, record, key)
            self._tell("put")
        else:
            # It goes at the end, when all is as it will be.
            old = self._replace("put", place, to, record)
            del old

    def insert(self, index: int, record: T) -> None:
        """Puts another record in, so that it is at ``index`` afterwards, counted from
        0.

        An error, which changes nothing, if there is one with the same key, if
        ``index`` is past the end, or if the records are kept sorted.
        """
        if not self._is_open("insert"):
            return
        count = len(self._items.keys)
        try:
            self._check_unsorted()
            # A bool is an int in Python, but True is no position.
            if not isinstance(index, int) or isinstance(index, bool) or index < 0:
                raise _Wrong(
                    f"takes a position counted from 0, not {self._ui._shown(index)}"
                )
            key = self._key_of(record)
            if self._items.place(key) is not None:
                raise _Wrong(_equal(key))
            if index > count:
                raise _Wrong(
                    f"there is no record {index}, counted from 0, among {count}"
                )
            self._check_number(count + 1)
        except _Wrong as wrong:
            self._refuse("insert", wrong)
            return
        if self._announce("insert"):
            self._items.insert(index, record, key)
            self._tell("insert")

    def update(self, key: str, function: Callable[[T], T]) -> bool:
        """Puts what ``function`` makes of the record with this key in its place. It
        returns the new record::

            files.update("src/main.rs", lambda file: replace(file, size=12))

        Returns whether there was such a record; ``function`` does not run if not. Does
        nothing either if ``function`` itself removes the record.

        The key has to stay the same. Another one is an error, which changes nothing.
        So is a record that was replaced meanwhile, as by an ``update`` of the same one
        within ``function``: what it returns would take that change away.
        """
        if not self._is_open("update"):
            return False
        items = self._items
        if not callable(function):
            message = f"takes a function, not {self._ui._shown(function)}"
            self._ui._report(Call("Records", "update").error(message))
            return False
        place = self._find("update", key)
        if place is None:
            return False
        try:
            old, encoded = items.records[place], items.keys[place]
            is_replaced = [False]
            items.updating.append((encoded, is_replaced))
            try:
                record = _call(function, lambda: function(old))
            finally:
                items.updating.pop()
            if record is None and old is not None:
                raise _Wrong("the function has returned None, not the new record")
            new_key = self._key_of(record)
            if new_key != encoded:
                raise _Wrong(
                    f"the key of a record cannot change from {_quoted(encoded)} to "
                    f"{_quoted(new_key)}, put another record in"
                )
            place = items.place(encoded)
            if place is None:
                return True
            if is_replaced[0]:
                raise _Wrong(
                    f"the record {_quoted(encoded)} was replaced while `update` "
                    "changed it: make all of the change in one `update`"
                )
            to = self._place_of_changed(place, record)
        except _Wrong as wrong:
            self._refuse("update", wrong)
            return True
        if self._announce("update"):
            self._replace("update", place, to, record)
        return True

    def remove(self, key: str) -> bool:
        """Takes the record with this key out, and returns whether there was one."""
        if not self._is_open("remove"):
            return False
        place = self._find("remove", key)
        if place is None:
            return False
        if self._announce("remove"):
            # It goes at the end, when all is as it will be.
            old = self._items.remove(place)
            self._has_replaced(utf8(key))
            self._tell("remove")
            del old
        return True

    def sort(
        self, *, key: Callable[[T], SupportsRichComparison], reverse: bool = False
    ) -> None:
        """Sorts the records by what ``key`` returns for each, as ``list.sort`` does:
        those for which that is equal keep their order::

            files.sort(key=lambda file: file.name)

        Records that come later are not sorted in: ``keep_sorted`` does that. For
        records that it keeps sorted this is an error.
        """
        if not self._is_open("sort"):
            return
        items = self._items
        try:
            self._check_unsorted()
            if not callable(key):
                raise _Wrong(f"takes a function, not {self._ui._shown(key)}")
            if not isinstance(reverse, bool):
                raise _Wrong(
                    f"takes a bool for `reverse`, not {self._ui._shown(reverse)}"
                )

            def sort() -> list[int]:
                by = list(map(key, items.records))
                return sorted(range(len(by)), key=by.__getitem__, reverse=reverse)

            places = self._compute(key, sort)
        except _Wrong as wrong:
            self._refuse("sort", wrong)
            return
        if places != list(range(len(places))) and self._announce("sort"):
            items.reorder(places)
            self._tell("sort")

    def keep_sorted(
        self, column: TableColumn, *, key: Callable[[T], SupportsRichComparison]
    ) -> None:
        """Has a click on the header of ``column`` sort the records by what ``key``
        returns for each, and keeps them sorted. Call it once for each column::

            files.keep_sorted(by_name, key=lambda file: file.name)
            files.keep_sorted(by_size, key=lambda file: file.size)

        The first column named sorts at the start. A click on another one sorts by
        that, a second click on the same one reverses the order, and the arrow of the
        column shows it. The ``on_click`` of the column runs after that. Records that
        are equal keep their order, also when it is reversed.

        A record that ``put``, ``update`` or ``set`` gives goes to its place; the
        selection stays with it. So ``sort`` and ``insert`` are errors from now on. A
        record that was changed in place is to be put before the next one is changed.
        Nothing is sorted again as a whole for one record. ``key`` only computes, and
        may be called at any change.

        The column may be that of any Table, or of none yet; a click on it sorts these
        records. They have one order, and only the column that gave it has an arrow.
        Named again, a column has the new order. A column sorts one set of records,
        that which named it last. Without its column an order stays.
        """
        if not self._is_open("keep_sorted"):
            return
        # Here as well, as the widgets need the records.
        from ._widgets import TableColumn

        ui, call = self._ui, Call("Records", "keep_sorted")
        try:
            if not isinstance(column, TableColumn):
                raise _Wrong(f"takes a TableColumn, not {ui._shown(column)}")
            if column._ui is not ui:
                raise _Wrong("the signals or nodes belong to different applications")
            if not callable(key):
                raise _Wrong(f"takes a function, not {ui._shown(key)}")
            if not column._id:
                return
            kept = self._sorted
            if kept is None or kept.column == column._id:
                is_reversed = kept is not None and kept.is_reversed
                if not self._sort_from(column._id, key, is_reversed, call):
                    return
            elif library.nva_table_column_set_sort(column._id, _NO_ARROW) != OK:
                ui._refused(call)
                return
        except _Wrong as wrong:
            self._refuse("keep_sorted", wrong)
            return
        click = column_click(column, call)
        if click is not None:
            source, number = self._source._id, column._id
            click.sort = (source, call, lambda: self._clicked(number, key, call))

    def _clicked(self, column: int, key: Callable[[T], Any], call: Call) -> None:
        """A click on the column that gives this order."""
        if not self._is_open("keep_sorted"):
            return
        kept = self._sorted
        is_reversed = (
            kept is not None and kept.column == column and not kept.is_reversed
        )
        try:
            self._sort_from(column, key, is_reversed, call)
        except _Wrong as wrong:
            self._refuse("keep_sorted", wrong)

    def _sort_from(
        self, column: int, key: Callable[[T], Any], is_reversed: bool, call: Call
    ) -> bool:
        """Sorts by ``key`` from now on, and has the arrow on the column. Whether it
        could."""
        items, kept = self._items, _Sorted(column, key, is_reversed)
        places = self._compute(key, lambda: kept.places_of(items.records))
        arrow = _DESCENDING if is_reversed else _ASCENDING
        # Before anything changes, as the column may be gone.
        if library.nva_table_column_set_sort(column, arrow) != OK:
            self._ui._refused(call)
            return False
        if not self._announce("keep_sorted"):
            return False
        old, self._sorted = self._sorted, kept
        if places != list(range(len(places))):
            items.reorder(places)
        self._tell("keep_sorted")
        if old is not None and old.column != column:
            click = self._ui._columns.get(old.column)
            if click is not None and click.sort is not None:
                if click.sort[0] == self._source._id:
                    # Fails if that column is gone, which is no matter.
                    library.nva_table_column_set_sort(old.column, _NO_ARROW)
        return True

    def _check_unsorted(self) -> None:
        if self._sorted is not None:
            raise _Wrong(
                "these records are kept sorted: put gives a record its place, and a "
                "click on a column sorts them"
            )

    def _place_of_new(self, record: T) -> int:
        kept, records = self._sorted, self._items.records
        if kept is None:
            return len(records)
        return self._compute(kept.key, lambda: kept.place_of_new(records, record))

    def _place_of_changed(self, place: int, record: T) -> int:
        kept, records = self._sorted, self._items.records
        if kept is None:
            return place
        return self._compute(
            kept.key, lambda: kept.place_of_changed(records, place, record)
        )

    def _replace(self, method: str, place: int, to: int, record: T) -> T:
        """Puts the record where the one at ``place`` is, or at ``to``. Returns the old
        one, for the caller to drop when all is as it will be."""
        items = self._items
        old, key = items.records[place], items.keys[place]
        items.records[place] = record
        if to != place:
            items.move(place, to)
        self._has_replaced(key)
        self._tell(method, place if to == place else None)
        return old

    def set(self, records: Iterable[T]) -> None:
        """Replaces all records. Two with the same key are an error, which changes
        nothing.

        A List keeps the rows of the keys that stay. A Table keeps its position by
        number, and shows those as selected whose key is selected.
        """
        if not self._is_open("set"):
            return
        try:
            new, places = self._checked(records)
            if (kept := self._sorted) is not None:
                order = self._compute(kept.key, lambda: kept.places_of(new))
                new = list(map(new.__getitem__, order))
                keys = list(places)
                places = {keys[old]: place for place, old in enumerate(order)}
        except _Wrong as wrong:
            self._refuse("set", wrong)
            return
        if self._announce("set"):
            # They go at the end, when all is as it will be.
            old = self._items.replace_all(new, places)
            for _, is_replaced in self._items.updating:
                is_replaced[0] = True
            self._tell("set")
            del old

    # For `Ui.records`.
    def _begin(self, records: Iterable[T]) -> None:
        try:
            self._items.replace_all(*self._checked(records))
        except _Wrong as wrong:
            self._ui._report(_error(Call("Ui", "records"), wrong))

    def _checked(self, records: Iterable[T]) -> tuple[list[T], dict[bytes, int]]:
        """All records with the places of their keys."""
        # The characters of a text are no records.
        try:
            iterator = None if isinstance(records, (str, bytes)) else iter(records)
        except TypeError:
            iterator = None
        if iterator is None:
            example = f"in a list for example, not {self._ui._shown(records)}"
            raise _Wrong(f"takes several records, {example}")
        new = list(iterator)
        self._check_number(len(new))
        return new, self._places_of(new)

    def _is_out_of_reach(self, method: str) -> bool:
        return self._ui._is_out_of_reach("Records", method)

    def _is_open(self, method: str) -> bool:
        """Whether they can be changed here. Reports the error if not, unless they
        could not be made, which was reported."""
        if not self._source._id or self._is_out_of_reach(method):
            return False
        if self._ui._recomputing:
            self._ui._report(Call("Records", method).error(ONLY_COMPUTES))
            return False
        return True

    def _refuse(self, method: str, wrong: _Wrong) -> None:
        self._ui._report(_error(Call("Records", method), wrong))

    def _find(self, method: str, key: str) -> int | None:
        try:
            return self._items.place(utf8(key))
        except Refused as refused:
            message = f"takes a key, {refused}, not {self._ui._shown(key)}"
            self._ui._report(Call("Records", method).error(message))
            return None

    @staticmethod
    def _check_number(count: int) -> None:
        if count > _MOST:
            message = f"a Table or List takes at most {_MOST} records, not {count}"
            raise _Wrong(message)

    def _compute(self, function: Callable[..., object], run: Callable[[], R]) -> R:
        """Runs something that calls a function of the application, which must not
        change anything."""
        self._ui._enter_recomputation()
        try:
            return _call(function, run)
        finally:
            self._ui._leave_recomputation()

    def _key_of(self, record: T) -> bytes:
        return next(iter(self._places_of([record])))

    def _places_of(self, records: list[T]) -> dict[bytes, int]:
        """The keys of some records, which are all different and not empty, each with
        its place among them."""
        made = self._compute(self._key, lambda: list(map(self._key, records)))
        try:
            keys = list(map(str.encode, made))
        except (TypeError, UnicodeEncodeError):
            keys = [_key(self._ui, key) for key in made]
        places = dict(zip(keys, range(len(keys)), strict=True))
        if b"" in places:
            raise _Wrong("the key of a record cannot be empty")
        if len(places) < len(keys):
            # Each has the place of the last one with this key.
            twice = next(key for place, key in enumerate(keys) if places[key] != place)
            raise _Wrong(_equal(twice))
        return places

    def _announce(self, method: str) -> bool:
        """Says that they are about to change, and whether they may."""
        # The library runs nothing of the application in this call or in those of
        # `_tell`, and asks for the texts in the next turn.
        if library.nva_source_changed(self._source._id) == OK:
            return True
        self._ui._refused(Call("Records", method))
        return False

    def _has_replaced(self, key: bytes) -> None:
        """Tells the calls of `update` that are under way."""
        for updated, is_replaced in self._items.updating:
            is_replaced[0] |= updated == key

    def _tell(self, method: str, place: int | None = None) -> None:
        """Tells the Tables and Lists that the record at this place has changed, or
        without one that there are other records or that their order has changed."""
        items = self._items
        all_shown = [one for other in items.showing if (one := other()) is not None]
        # One that has got other records, or is gone, does not have these any more.
        all_shown = [one for one in all_shown if is_held(one)]
        if len(all_shown) < len(items.showing):
            items.showing = [weakref.ref(one) for one in all_shown]
        for one in all_shown:
            if place is None:
                status = library.nva_node_reset_records(one.node, len(items.keys))
            else:
                status = library.nva_node_update_record(one.node, place)
            if status != OK:
                self._ui._refused(Call("Records", method))


def _are_none(old: list[object], new: list[object]) -> bool:
    return not old and not new


def _key(ui: UiBase, key: object) -> bytes:
    try:
        return utf8(key)
    except Refused as refused:
        message = f"the key of a record has to be {refused}, not {ui._shown(key)}"
        raise _Wrong(message) from None


def _call(function: Callable[..., object], run: Callable[[], R]) -> R:
    """Runs something that calls this function of the application with one argument."""
    try:
        return run()
    except TypeError as error:
        if takes(function, 1, error):
            raise
        message = f"takes a function with one parameter: {error}"
        raise _Wrong(message) from error.with_traceback(None)


def _error(call: Call, wrong: _Wrong) -> Error:
    return call.error(str(wrong), wrong.__cause__)


def _quoted(key: bytes) -> str:
    return f'"{key.decode()}"'


def _equal(key: bytes) -> str:
    return f"two records have the key {_quoted(key)}"


class _Shown:
    """What the library asks for the records of a Table or a List."""

    __slots__ = ("__weakref__", "_given", "_items", "_ui", "node")

    def __init__(
        self,
        ui: UiBase,
        node: int,
        items: _Items[Any],
        given: Given,
    ) -> None:
        self._ui = ui
        self.node = node
        self._items = items
        self._given = given

    def keys(self, first: int, count: int, out: int) -> None:
        self._pass_on(out, text_list(self._items.keys[first : first + count]))

    def find(self, keys: list[bytes]) -> list[int]:
        return self._items.places(keys)

    def _pass_on(self, out: int, arguments: tuple[object, ...]) -> None:
        if library.nva_value_set_strings(out, *arguments) != OK:
            self._ui._refused(self._given.call)


class _Cells(_Shown):
    """The rows of a Table, each a text for each column."""

    __slots__ = ()

    def cells(self, first: int, count: int, columns: int, out: int) -> None:
        """Passes on the texts of some records, or reports why there are none. They
        stay empty then."""
        self._ui._enter_recomputation()
        try:
            records = self._items.records[first : first + count]
            texts: list[object] = []
            for place, record in enumerate(records, first):
                row: Any = self._given.run(record)
                if type(row) not in (list, tuple) or len(row) != columns:
                    row = self._checked(row, columns, place)
                texts += row
            try:
                arguments = STRINGS.arguments(texts)
            except Refused:
                # Which one it is.
                for place in range(len(records)):
                    start = place * columns
                    row = texts[start : start + columns]
                    self._checked(row, columns, first + place)
                raise
            self._pass_on(out, arguments)
        except _Wrong as wrong:
            self._ui._report(self._given.call.error(str(wrong)))
        except BaseException as error:
            self._ui._failed(self._given.call, error)
        finally:
            self._ui._leave_recomputation()

    def _checked(self, row: object, columns: int, place: int) -> Any:
        """The texts of a record, if they are some, and one for each column."""
        key = _quoted(self._items.keys[place])
        try:
            _, _, count = STRINGS.arguments(row)
        except Refused as refused:
            message = (
                f"the function has to return {refused}, not {self._ui._shown(row)}"
            )
            raise _Wrong(f"{message}, as for the record {key}") from None
        if count != columns:
            raise _Wrong(
                "the function has to return a text for each column, of which there are "
                f"{columns}, not {count} as for the record {key}"
            )
        return row


class _Reading:
    """Reads the record of a row by its key, for the signal of that row."""

    __slots__ = ("_items", "_key", "cell")

    def __init__(self, items: _Items[Any], place: int) -> None:
        self._items = items
        self._key = items.keys[place]
        self.cell = Cell()
        self.cell.value = items.records[place]

    def run(self) -> int:
        """Returns whether the value has changed. A record that the application puts
        again may have been changed in place, so it counts as changed each time."""
        place = self._items.place(self._key)
        if place is None:
            # The row is about to go, and keeps what it had.
            return 0
        self.cell.value = self._items.records[place]
        self.cell.version += 1
        return 1


class _Built(_Shown):
    """The rows of a List, which a function of the application builds."""

    __slots__ = ()

    def row(self, place: int, record: int, list_: int) -> None:
        """Builds the row of the record at this place, or has the library destroy
        what was made and tell the application why."""
        ui = self._ui
        call = self._given.call
        is_in_row, ui._is_building_row = ui._is_building_row, True
        try:
            reading = _Reading(self._items, place)
            inputs = (ctypes.c_uint64 * 1)(record)
            functions = (run_recompute, hold(reading), release)
            made = library.nva_derived_new(ui._app, inputs, 1, *functions)
            if not made:
                ui._refused(call)
                return
            node: Any = self._given.run(Signal(ui, made, reading.cell))
            if not isinstance(node, Child):
                raise _Wrong(
                    f"the function has to return a node, not {self._ui._shown(node)}"
                )
            if node._ui is not ui:
                raise _Wrong(OTHER_APPLICATION)
            # One without a number could not be made, which was reported.
            if node._id and library.nva_node_append(list_, node._id) != OK:
                raise _Wrong(last_error())
        except _Wrong as wrong:
            self._fail(call.error(str(wrong)))
        except Exception as error:
            # No name for what goes along with the error: its traceback has the frame
            # of this method, which would keep what the row function has made until
            # the garbage collector comes.
            if takes(self._given.function, 1, error):
                message = f"the function has raised {summary(error)}"
                self._fail(call.error(message, without_our_frames(error)))
            else:
                message = f"takes a function with one parameter: {error}"
                self._fail(call.error(message, error.with_traceback(None)))
        except BaseException as error:
            ui._failed(call, error)
        finally:
            ui._is_building_row = is_in_row

    def _fail(self, error: Error) -> None:
        # `App.run` passes it on when the library says that the row has failed.
        self._ui._row_error = error
        text = str(error).encode(errors="replace")
        library.nva_callback_fail(text, len(text))


class _Shows(Node):
    """What a ``Table`` and a ``List`` have in common."""

    __slots__ = ()

    def scroll_to(self, key: str) -> Self:
        """Scrolls to the record with this key, no further than needed to show its row,
        when all changes made so far are shown. So it can be called right after the
        record was put in. The last call before that counts.

        Without effect if there is no such record then, or the Table or List is not
        shown.
        """
        if not self._id or self._is_out_of_reach("scroll_to"):
            return self
        try:
            text = utf8(key)
        except Refused as refused:
            message = f"takes a key, {refused}, not {self._ui._shown(key)}"
            self._ui._report(self._call("scroll_to").error(message))
            return self
        self._change("scroll_to", library.nva_node_scroll_to, text, len(text))
        return self

    def _takes_records(self, call: Call, records: object, row: object) -> bool:
        """Whether these can be shown with this function. Reports the error if not,
        unless the records could not be made, which was reported."""
        if not isinstance(records, Records):
            what = self._ui._shown(records)
            message = f"takes records, which `Ui.records` makes, not {what}"
            self._ui._report(call.error(message))
        elif not callable(row):
            self._ui._report(
                call.error(f"takes a function, not {self._ui._shown(row)}")
            )
        elif records._ui is not self._ui:
            self._ui._report(call.error(OTHER_APPLICATION))
        else:
            return records._source._id != 0
        return False


class ShowsRecords(_Shows):
    """What a ``Table`` has besides what is generated."""

    __slots__ = ()

    def records(self, records: Records[T], row: Callable[[T], Texts]) -> Self:
        """Shows these records, each as a row. ``row`` returns the texts of one, in a
        list with one for each column::

            chosen: State[Texts] = ui.state([])
            (
                ui.table()
                .child(ui.table_column().text("Name").grow(1))
                .child(ui.table_column().text("Size").width(90))
                .records(files, lambda file: [file.name, f"{file.size} kB"])
                # The keys of the selected records.
                .selection(chosen)
                .on_change(chosen.set)
            )

        It runs for the rows in view and some around them, and again when a record has
        changed. If it uses anything else, such as a unit that the user can choose, call
        ``records`` again when that changes: this replaces the records that the Table
        has, and keeps the selection and the position.

        If it raises an exception, or returns something else than a text for each
        column, the handler of ``App.on_error`` learns of it, and the rows that were
        asked for together stay empty until something changes.
        """
        if not self._id or self._is_out_of_reach("records"):
            return self
        call = self._call("records")
        if not self._takes_records(call, records, row):
            return self
        items = records._items
        cells = _Cells(self._ui, self._id, items, Given(call, row))
        functions = (run_cells, run_keys, run_find, hold(cells), release)
        count = len(items.keys)
        if library.nva_table_set_records(self._id, count, *functions) == OK:
            items.showing.append(weakref.ref(cells))
        else:
            self._ui._refused(call)
        return self


class ShowsRows(_Shows):
    """What a ``List`` has besides what is generated."""

    __slots__ = ()

    def records(self, records: Records[T], row: Callable[[Signal[T]], Child]) -> Self:
        """Shows these records, each as a row of nodes. ``row`` builds the row of one
        and returns its node, which may have others in it::

            def row(task: Signal[Task]) -> Checkbox:
                return (
                    ui.checkbox()
                    .text(task.map(lambda task: task.title))
                    .checked(task.map(lambda task: task.is_done))
                    .on_change(
                        lambda on: tasks.put(replace(task.get(), is_done=on))
                    )
                )

            ui.list().records(tasks, row)

        It runs for the rows in view and some around them. It gets a signal with the
        record of the row, which changes with the record, so bind the properties to it,
        and read it with ``get`` in the handlers. It runs once each time a row is
        built, also again for one that comes back after scrolling, and changes
        nothing: ``ui.state``, ``set`` of a state and changes of records are errors
        within it. What it makes, such as nodes, signals and handlers with all that
        they capture, goes with the row. A row keeps its nodes while its record stays,
        also when the records are sorted.

        If it raises an exception, or returns no node, the handler of ``App.on_error``
        learns of it, and the row stays empty.
        """
        if not self._id or self._is_out_of_reach("records"):
            return self
        call = self._call("records")
        if not self._takes_records(call, records, row):
            return self
        items = records._items
        built = _Built(self._ui, self._id, items, Given(call, row))
        functions = (run_row, run_keys, run_find, hold(built), release)
        count = len(items.keys)
        if library.nva_list_set_records(self._id, count, *functions) == OK:
            items.showing.append(weakref.ref(built))
        else:
            self._ui._refused(call)
        return self
