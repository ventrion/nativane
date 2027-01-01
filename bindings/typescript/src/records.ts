// Records: many items with keys, which change in place (ADR 0022), and the Tables and Lists
// that show them.
//
// Who holds what (ADR 0012, and signal.ts for signals):
//
// - `Items` holds the records and finds them by their keys, and nothing else;
// - the `Records` that the application has holds these and the source that tells the signals
//   of a change;
// - what a Table or a List has, `Cells` or `Rows`, holds the items and the function that makes
//   a row, never the `Records`, which know it by a weak reference;
// - the signal that the row of a List gets holds the value in a `Cell`, and what reads it,
//   `Reading`, holds the items and the key of the record.
//
// The functions of the application that read the records only compute: nothing changes while
// one runs, so a place that was looked up stays right until it is used. The library refuses to
// change records or states while a List builds a row, too.

import type { Application } from "./application.ts";
import {
  Call,
  Given,
  kindOf,
  type NativaneError,
  ONLY_COMPUTES,
  OTHER_APPLICATION,
  READ_RECORDS,
  refusePromise,
  summary,
} from "./errors.ts";
import { native } from "./native.ts";
import {
  checkedKey,
  type Child,
  type ColumnClick,
  ColumnNode,
  isFunction,
  isOfSame,
  isPlace,
  Node,
} from "./node.ts";
import { Cell, type Computed, derive, isSame, recompute, Signal } from "./signal.ts";
import { Refused, textOf } from "./values.ts";

/** What a Table or a List takes: `MAX_RECORDS` of the library. */
const MOST = 100_000_000;

/** What is wrong with a call. It changes nothing then. */
class Wrong extends Error {}

/** The records in their order, each with its key. */
class Items<T> {
  records: T[] = [];
  keys: string[] = [];
  /** What the Tables and Lists have that show them. */
  showing: WeakRef<Shown<T>>[] = [];
  /**
   * The keys of the records that `update` changes just now, the innermost last, and whether
   * that record was replaced meanwhile.
   */
  readonly updating: { readonly key: string; isReplaced: boolean }[] = [];
  #places = new Map<string, number>();
  /**
   * The places before this one are right. Those of the records after it are at least as large
   * as this, and are set again when one of them is needed. So many records can come in at the
   * front with little work for each, and nobody waits for the places after a sort who does not
   * look for any.
   */
  #settled = 0;

  /** `places` has the key of each at its place, in their order. */
  replaceAll(records: T[], places: Map<string, number>): void {
    this.records = records;
    this.keys = [...places.keys()];
    this.#places = places;
    this.#settled = this.keys.length;
  }

  insert(index: number, record: T, key: string): void {
    if (index === this.#settled && index === this.keys.length) this.#settled += 1;
    else this.#settled = Math.min(this.#settled, index);
    this.records.splice(index, 0, record);
    this.keys.splice(index, 0, key);
    this.#places.set(key, index);
  }

  remove(index: number): void {
    this.#settled = Math.min(this.#settled, index);
    this.records.splice(index, 1);
    this.#places.delete(this.keys.splice(index, 1)[0]!);
  }

  move(place: number, to: number): void {
    this.#settled = Math.min(this.#settled, place, to);
    this.records.splice(to, 0, ...this.records.splice(place, 1));
    this.keys.splice(to, 0, ...this.keys.splice(place, 1));
  }

  /** Puts at each place the record that was at the one named for it. */
  reorder(places: readonly number[]): void {
    const { records, keys } = this;
    this.records = places.map((place) => records[place]!);
    this.keys = places.map((place) => keys[place]!);
    this.#settled = 0;
  }

  /** Where the record with this key is. */
  place(key: string): number | undefined {
    const place = this.#places.get(key);
    if (place === undefined || place < this.#settled) return place;
    for (let i = this.#settled; i < this.keys.length; i++) this.#places.set(this.keys[i]!, i);
    this.#settled = this.keys.length;
    return this.#places.get(key);
  }
}

// The values of `SortOrder` in the C ABI, for the `sort` of a column.
const NO_ARROW = 601;
const ASCENDING = 602;
const DESCENDING = 603;

type Compare<T> = (a: T, b: T) => number;

/** The order in which records are kept. */
class Order<T> {
  /** That which was named or clicked for it. The order stays without it. */
  readonly column: bigint;
  /** What a click on it does. Not for longer than the column is there. */
  readonly click: WeakRef<ColumnClick>;
  readonly compare: Compare<T>;
  readonly isReversed: boolean;

  constructor(column: ColumnNode, compare: Compare<T>, isReversed: boolean) {
    this.column = column.handle_;
    this.click = new WeakRef(column.click_);
    this.compare = compare;
    this.isReversed = isReversed;
  }

  /** The places of the records in this order, equal ones as they are. */
  placesOf(records: readonly T[]): number[] {
    return sortedPlaces(records, (a, b) => this.#between(a, b));
  }

  /** After those that are equal to it. */
  placeOfNew(records: readonly T[], record: T): number {
    return first(0, records.length, (i) => this.#between(record, records[i]!) < 0);
  }

  /** Where the record at `place` belongs when it is `record`: no further than it has to go. */
  placeOfChanged(records: readonly T[], place: number, record: T): number {
    if (place > 0 && this.#between(record, records[place - 1]!) < 0) {
      return first(0, place, (i) => this.#between(record, records[i]!) < 0);
    }
    if (place + 1 < records.length && this.#between(records[place + 1]!, record) < 0) {
      const isAfter = (i: number): boolean => this.#between(records[i]!, record) >= 0;
      return first(place + 1, records.length, isAfter) - 1;
    }
    return place;
  }

  #between(a: T, b: T): number {
    return this.isReversed ? checkedOrder(this.compare(b, a)) : checkedOrder(this.compare(a, b));
  }
}

/**
 * The first place from `low` to `high` for which `isThere`, which is so for all after it.
 * `high` if there is none.
 */
function first(low: number, high: number, isThere: (place: number) => boolean): number {
  while (low < high) {
    const middle = Math.floor((low + high) / 2);
    if (isThere(middle)) high = middle;
    else low = middle + 1;
  }
  return low;
}

/** The places of the records in this order. Not themselves, so that it may fail. */
function sortedPlaces<T>(records: readonly T[], compare: Compare<T>): number[] {
  return [...records.keys()].sort((a, b) => compare(records[a]!, records[b]!));
}

/** A comparison that returns a boolean, as `a > b` does, would leave them in no order. */
function checkedOrder(order: unknown): number {
  if (typeof order === "number") return order;
  refuseWrong(refusePromise(order));
  throw new Wrong(
    `the function has to return a number, as that of \`Array.sort\`, not ${kindOf(order)}`,
  );
}

function refuseWrong(why: string | undefined): void {
  if (why !== undefined) throw new Wrong(why);
}

/**
 * Many items of the application, each with a key, which a Table or a List shows. `ui.records`
 * makes them.
 *
 * ```ts
 * const files = ui.records(readFolder(), (file) => file.path);
 * ui.label().text(files.map((files) => `${files.length} files`));
 * ui.table()
 *   .child(ui.tableColumn().text("Name").grow(1))
 *   .child(ui.tableColumn().text("Size").width(90))
 *   .records(files, (file) => [file.name, `${file.size} kB`]);
 *
 * files.update("src/main.rs", (file) => ({ ...file, size: 12 }));
 * files.sort((a, b) => a.size - b.size);
 * ```
 *
 * A List shows them as rows of nodes, which a function builds from the signal of a record:
 *
 * ```ts
 * ui.list().records(files, (file) => ui.label().text(file.map((file) => file.name)));
 * ```
 *
 * They are a signal like a {@link State} with an array, but a change copies and compares
 * nothing except the record that it is about, and finds it by its key without a search. So
 * 100,000 records are no more trouble than ten.
 *
 * The key is a text that belongs to one record alone and stays the same, such as a path or the
 * number in a database. Two records with the same key are an error, and so is an empty key.
 *
 * The records are the objects themselves and not copies. One that the application has changed
 * in place has to be given to `put` or `update`, or nobody learns of it.
 *
 * The functions that make a key, the texts of a row or an order only compute: they change
 * nothing and are not `async`, like that of `map`. A change from there is an error, and so it is
 * in the function that builds a row of a List. What a function throws leaves the method that
 * was given it, except for that of `records` of a Table or a List, which runs later.
 *
 * `insert` and `remove` have to move every record after the one they are about. So take many
 * records out with one `set` of those that stay, and put many in in the same way.
 *
 * Records live as long as a handle, a signal, a Table or a List needs them, and one that is
 * replaced or removed goes at once.
 */
export class Records<T> {
  /** @internal */
  readonly app_: Application;
  /** @internal */
  readonly items_: Items<T> = new Items();
  /** @internal The signal that others depend on. Its handle is 0 if it could not be made. */
  readonly source_: Signal<readonly T[]>;
  readonly #key: (record: T) => string;
  #order: Order<T> | undefined;

  /** @internal `call` is that of `ui.records`. */
  constructor(
    app: Application,
    call: Call,
    source: bigint,
    records: Iterable<T>,
    key: (record: T) => string,
  ) {
    this.app_ = app;
    this.#key = key;
    this.source_ = new Signal(app, source, new AllRecords(this.items_));
    if (source === 0n) return;
    this.#try(call, () => this.items_.replaceAll(...this.#checked(records)));
  }

  /**
   * The record with this key, or `undefined` if there is none.
   *
   * In a function that computes a signal it is an error, as that would not follow the record:
   * `selected` gives a signal of it. So is `all`, for which there is `map`.
   */
  get(key: string): T | undefined {
    this.app_.reads(this.source_.handle_, READ_RECORDS);
    const place = this.#find("Records.get", key);
    return place === undefined ? undefined : this.items_.records[place];
  }

  /** A new array of all records, in their order. */
  all(): T[] {
    this.app_.reads(this.source_.handle_, READ_RECORDS);
    return [...this.items_.records];
  }

  /**
   * A signal whose value is `compute` of all records, in their order. It is computed again after
   * every change of one of them.
   *
   * ```ts
   * const open = tasks.map((tasks) => tasks.filter((task) => !task.isDone).length);
   * ```
   *
   * The function gets the array that the records are in, which it must not change, and takes a
   * copy of what is to stay. `all` reads them without a signal.
   */
  map<U>(compute: (records: readonly T[]) => U): Signal<U> {
    return derive(new Call("Records.map"), compute, [this.source_], isSame);
  }

  /**
   * A signal of the records with these keys, such as those that are selected in a Table. They
   * are in the order of the records, and a key that no record has, as that of one that was
   * removed, is left out. The signal follows both, and looks only at these records.
   *
   * ```ts
   * const title = tasks.selected(chosen).map((found) => found[0]?.title ?? "Nothing is selected");
   * ```
   *
   * A record may be changed in place, so it counts as changed with every change of a record,
   * unless none is selected.
   */
  selected(keys: Signal<readonly string[]>): Signal<T[]> {
    const app = this.app_;
    const call = new Call("Records.selected");
    if (!(keys instanceof Signal)) {
      if (!app.isOver) app.report(call.error(`takes a signal of keys, not ${app.shown(keys)}`));
      return new Signal(app, 0n, new Cell<T[]>());
    }
    return derive(call, selectionOf(app, call, this.items_), [this.source_, keys], areNone);
  }

  /**
   * Puts a record in the place of the one with the same key, or after all others if there is
   * none.
   */
  put(record: T): void {
    const method = "Records.put";
    const items = this.items_;
    this.#change(method, () => {
      const key = this.#keyOf(record);
      const place = items.place(key);
      if (place !== undefined) return this.#replace(method, place, record);
      checkNumber(items.keys.length + 1);
      const order = this.#order;
      const to = order === undefined
        ? items.records.length
        : this.app_.compute(() => order.placeOfNew(items.records, record));
      if (!this.#announce(method)) return;
      items.insert(to, record, key);
      this.#tell(method);
    });
  }

  /**
   * Puts another record in, so that it is at `index` afterwards, counted from 0.
   *
   * An error, which changes nothing, if there is one with the same key, if `index` is past the
   * end, or if the records are kept sorted.
   */
  insert(index: number, record: T): void {
    const method = "Records.insert";
    const items = this.items_;
    this.#change(method, () => {
      this.#checkUnsorted();
      if (!isPlace(index)) {
        throw new Wrong(`takes a position counted from 0, not ${this.app_.shown(index)}`);
      }
      const key = this.#keyOf(record);
      if (items.place(key) !== undefined) throw equalKeys(key);
      const count = items.keys.length;
      if (index > count) {
        throw new Wrong(`there is no record ${index}, counted from 0, among ${count}`);
      }
      checkNumber(count + 1);
      if (!this.#announce(method)) return;
      items.insert(index, record, key);
      this.#tell(method);
    });
  }

  /**
   * Puts what `change` makes of the record with this key in its place. It returns the new
   * record:
   *
   * ```ts
   * files.update("src/main.rs", (file) => ({ ...file, size: 12 }));
   * ```
   *
   * Returns whether there was such a record; `change` does not run if not. Does nothing either
   * if `change` itself removes the record.
   *
   * The key has to stay the same. Another one is an error, which changes nothing. So is a record
   * that was replaced meanwhile, as by an `update` of the same one within `change`: what it
   * returns would take that change away.
   */
  update(key: string, change: (record: T) => T): boolean {
    const method = "Records.update";
    const items = this.items_;
    let isFound = false;
    this.#change(method, () => {
      if (typeof change !== "function") {
        throw new Wrong(`takes a function, not ${this.app_.shown(change)}`);
      }
      const place = this.#find(method, key);
      if (place === undefined) return;
      isFound = true;
      const old = items.records[place]!;
      const updated = { key, isReplaced: false };
      items.updating.push(updated);
      let record: T;
      try {
        record = change(old);
      } finally {
        items.updating.pop();
      }
      refuseWrong(refusePromise(record));
      if (record === undefined && old !== undefined) {
        throw new Wrong("the function has returned undefined, not the new record");
      }
      const newKey = this.#keyOf(record);
      if (newKey !== key) {
        throw new Wrong(
          `the key of a record cannot change from "${key}" to "${newKey}", put another record in`,
        );
      }
      const now = items.place(key);
      if (now === undefined) return;
      if (updated.isReplaced) {
        throw new Wrong(
          `the record "${key}" was replaced while \`update\` changed it: make all of the change ` +
            "in one `update`",
        );
      }
      this.#replace(method, now, record);
    });
    return isFound;
  }

  /** Takes the record with this key out, and returns whether there was one. */
  remove(key: string): boolean {
    const method = "Records.remove";
    let isFound = false;
    this.#change(method, () => {
      const place = this.#find(method, key);
      if (place === undefined) return;
      isFound = true;
      if (!this.#announce(method)) return;
      this.items_.remove(place);
      this.#hasReplaced(key);
      this.#tell(method);
    });
    return isFound;
  }

  /**
   * Sorts the records by a comparison, as `Array.sort` does: those that are equal keep their
   * order.
   *
   * ```ts
   * files.sort((a, b) => a.name.localeCompare(b.name));
   * ```
   *
   * Records that come later are not sorted in: `keepSorted` does that. For records that it keeps
   * sorted this is an error.
   */
  sort(compare: (a: T, b: T) => number): void {
    const method = "Records.sort";
    const items = this.items_;
    this.#change(method, () => {
      this.#checkUnsorted();
      if (typeof compare !== "function") {
        throw new Wrong(`takes a function, not ${this.app_.shown(compare)}`);
      }
      const places = this.app_.compute(() =>
        sortedPlaces(items.records, (a, b) => checkedOrder(compare(a, b)))
      );
      if (isInOrder(places) || !this.#announce(method)) return;
      items.reorder(places);
      this.#tell(method);
    });
  }

  /**
   * Has a click on the header of `column` sort the records by a comparison, as that of
   * `Array.sort`, and keeps them sorted. Call it once for each column.
   *
   * ```ts
   * files.keepSorted(byName, (a, b) => a.name.localeCompare(b.name));
   * files.keepSorted(bySize, (a, b) => a.size - b.size);
   * ```
   *
   * The first column named sorts at the start. A click on another one sorts by that, a second
   * click on the same one reverses the order, and the arrow of the column shows it. The `onClick`
   * of the column runs after that. Records that are equal keep their order, also when it is
   * reversed.
   *
   * A record that `put`, `update` or `set` gives goes to its place; the selection stays with it.
   * So `sort` and `insert` are errors from now on. A record that was changed in place is to be
   * put before the next one is changed. Nothing is sorted again as a whole for one record.
   * `compare` only computes, and may be called at any change.
   *
   * The column may be that of any Table, or of none yet; a click on it sorts these records. They
   * have one order, and only the column that gave it has an arrow. Named again, a column has the
   * new order. A column sorts one set of records, that which named it last. Without its column
   * an order stays.
   */
  keepSorted(column: ColumnNode, compare: (a: T, b: T) => number): void {
    const app = this.app_;
    const call = new Call("Records.keepSorted");
    this.#change(call, () => {
      if (!(column instanceof ColumnNode)) {
        throw new Wrong(`takes a TableColumn, not ${app.shown(column)}`);
      }
      if (column.app_ !== app) throw new Wrong(OTHER_APPLICATION);
      if (typeof compare !== "function") {
        throw new Wrong(`takes a function, not ${app.shown(compare)}`);
      }
      const { handle_ } = column;
      if (handle_ === 0n) return;
      const order = this.#order;
      if (order === undefined || order.column === handle_) {
        if (!this.#sortFrom(new Order(column, compare, order?.isReversed ?? false), call)) return;
      } else if (native.tableColumnSetSort(handle_, NO_ARROW) !== 0) {
        app.refused(call);
        return;
      }
      if (!column.listen_(call)) return;
      column.click_.sort = {
        of: this.source_.handle_,
        run: () => this.#clicked(column, compare, call),
      };
    });
  }

  /**
   * Replaces all records. Two with the same key are an error, which changes nothing.
   *
   * A List keeps the rows of the keys that stay. A Table keeps its position by number, and shows
   * those as selected whose key is selected.
   */
  set(records: Iterable<T>): void {
    const method = "Records.set";
    this.#change(method, () => {
      let [all, places] = this.#checked(records);
      const order = this.#order;
      if (order !== undefined) {
        const sorted = this.app_.compute(() => order.placesOf(all));
        const keys = [...places.keys()];
        places = new Map(sorted.map((old, place) => [keys[old]!, place]));
        const unsorted = all;
        all = sorted.map((old) => unsorted[old]!);
      }
      if (!this.#announce(method)) return;
      this.items_.replaceAll(all, places);
      for (const updated of this.items_.updating) updated.isReplaced = true;
      this.#tell(method);
    });
  }

  toString(): string {
    return `<Records ${this.items_.records.length}>`;
  }

  /** @internal What `console.log` shows, which else would be the whole application. */
  [Symbol.for("nodejs.util.inspect.custom")](): string {
    return this.toString();
  }

  /**
   * Runs what changes the records, if they can be changed here, and reports what it finds
   * wrong. If they could not be made, that was reported.
   */
  #change(method: string | Call, run: () => void): void {
    if (this.source_.handle_ === 0n || this.app_.isOver) return;
    if (this.app_.computing > 0) this.app_.report(callOf(method).error(ONLY_COMPUTES));
    else this.#try(method, run);
  }

  #try(method: string | Call, run: () => void): void {
    try {
      run();
    } catch (thrown) {
      if (!(thrown instanceof Wrong)) throw thrown;
      this.app_.report(callOf(method).error(thrown.message));
    }
  }

  /** A click on a column that sorts these. */
  #clicked(column: ColumnNode, compare: Compare<T>, call: Call): void {
    const order = this.#order;
    const isReversed = order?.column === column.handle_ && !order.isReversed;
    try {
      this.#change(call, () => {
        this.#sortFrom(new Order(column, compare, isReversed), call);
      });
    } catch (thrown) {
      this.app_.failed(call, thrown);
    }
  }

  /** Keeps this order from now on, and has the arrow on its column. Whether it could. */
  #sortFrom(order: Order<T>, call: Call): boolean {
    const items = this.items_;
    const places = this.app_.compute(() => order.placesOf(items.records));
    // Before anything changes, as the column may be gone.
    const arrow = order.isReversed ? DESCENDING : ASCENDING;
    if (native.tableColumnSetSort(order.column, arrow) !== 0) {
      this.app_.refused(call);
      return false;
    }
    if (!this.#announce(call)) return false;
    const old = this.#order;
    this.#order = order;
    if (!isInOrder(places)) items.reorder(places);
    this.#tell(call);
    if (
      old !== undefined && old.column !== order.column &&
      old.click.deref()?.sort?.of === this.source_.handle_
    ) {
      // Fails if that column is gone, which is no matter.
      native.tableColumnSetSort(old.column, NO_ARROW);
    }
    return true;
  }

  #checkUnsorted(): void {
    if (this.#order !== undefined) {
      throw new Wrong(
        "these records are kept sorted: put gives a record its place, and a click on a column " +
          "sorts them",
      );
    }
  }

  /** Puts the record where the one at `place` is, or where it belongs now. */
  #replace(method: string, place: number, record: T): void {
    const items = this.items_;
    const order = this.#order;
    const to = order === undefined
      ? place
      : this.app_.compute(() => order.placeOfChanged(items.records, place, record));
    if (!this.#announce(method)) return;
    items.records[place] = record;
    this.#hasReplaced(items.keys[place]!);
    if (to !== place) items.move(place, to);
    this.#tell(method, to === place ? place : undefined);
  }

  #find(method: string, key: string): number | undefined {
    const checked = checkedKey(this.app_, method, key);
    return checked === undefined ? undefined : this.items_.place(checked);
  }

  #keyOf(record: T): string {
    return this.#placesOf([record]).keys().next().value!;
  }

  /** All records with the places of their keys. */
  #checked(records: Iterable<T>): [T[], Map<string, number>] {
    // The characters of a text are no records.
    if (
      typeof records === "string" || records === null || records === undefined ||
      typeof records[Symbol.iterator] !== "function"
    ) {
      const what = this.app_.shown(records);
      throw new Wrong(`takes several records, in an array for example, not ${what}`);
    }
    const all = [...records];
    checkNumber(all.length);
    return [all, this.#placesOf(all)];
  }

  /**
   * The keys of some records, which are all different and not empty, each with its place among
   * them.
   */
  #placesOf(records: readonly T[]): Map<string, number> {
    const places = new Map<string, number>();
    const key = this.#key;
    this.app_.compute(() => {
      for (const record of records) {
        const made: unknown = key(record);
        refuseWrong(refusePromise(made));
        const text = this.#checkedKey(made);
        if (places.has(text)) throw equalKeys(text);
        places.set(text, places.size);
      }
    });
    return places;
  }

  #checkedKey(made: unknown): string {
    if (made === "") throw new Wrong("the key of a record cannot be empty");
    try {
      return textOf(made);
    } catch (refused) {
      const takes = (refused as Refused).message;
      throw new Wrong(`the key of a record has to be ${takes}, not ${this.app_.shown(made)}`);
    }
  }

  /** Says that they are about to change, and whether they may. */
  #announce(method: string | Call): boolean {
    // The library runs nothing of the application in this call or in those of `#tell`, and
    // asks for the texts in the next turn.
    if (native.sourceChanged(this.source_.handle_) === 0) return true;
    this.app_.refused(callOf(method));
    return false;
  }

  /** Tells the calls of `update` that are under way. */
  #hasReplaced(key: string): void {
    for (const updated of this.items_.updating) updated.isReplaced ||= updated.key === key;
  }

  /**
   * Tells the Tables and Lists that the record at this place has changed, or without one that
   * there are other records or that their order has changed.
   */
  #tell(method: string | Call, place?: number): void {
    const items = this.items_;
    items.showing = items.showing.filter((other) => {
      const shown = other.deref();
      if (shown === undefined || shown.isReleased) return false;
      const status = place === undefined
        ? native.nodeResetRecords(shown.node, items.keys.length)
        : native.nodeUpdateRecord(shown.node, place);
      if (status !== 0) this.app_.refused(callOf(method));
      return true;
    });
  }
}

function callOf(method: string | Call): Call {
  return typeof method === "string" ? new Call(method) : method;
}

function checkNumber(count: number): void {
  if (count > MOST) {
    throw new Wrong(`a Table or List takes at most ${MOST} records, not ${count}`);
  }
}

function equalKeys(key: string): Wrong {
  return new Wrong(`two records have the key "${key}"`);
}

function isInOrder(places: readonly number[]): boolean {
  return places.every((place, index) => place === index);
}

function areNone(old: readonly unknown[], now: readonly unknown[]): boolean {
  return old.length === 0 && now.length === 0;
}

/** The value of the signal of all records, which are changed in place. */
class AllRecords<T> extends Cell<readonly T[]> {
  constructor(items: Items<T>) {
    super();
    this.hasValue = true;
    Object.defineProperty(this, "value", { get: () => items.records });
  }
}

/** The function that computes the signal of `selected`. It must not have that of the keys. */
function selectionOf<T>(
  app: Application,
  call: Call,
  items: Items<T>,
): (all: readonly T[], keys: readonly string[]) => T[] {
  return (_all, keys) => {
    if (!Array.isArray(keys) || !keys.every((key) => typeof key === "string")) {
      app.report(call.error(`takes keys in an array of strings, not ${app.shown(keys)}`));
      return [];
    }
    const places = new Set<number>();
    for (const key of keys) {
      const place = items.place(key);
      if (place !== undefined) places.add(place);
    }
    return [...places].sort((a, b) => a - b).map((place) => items.records[place]!);
  };
}

/** What the library asks for the records of a Table or a List. */
abstract class Shown<T> {
  readonly node: bigint;
  /** Whether the library has released it, as the node has got other records or is gone. */
  isReleased = false;
  protected readonly app: Application;
  protected readonly items: Items<T>;
  protected readonly call: Call;

  constructor(node: bigint, app: Application, items: Items<T>, call: Call) {
    this.node = node;
    this.app = app;
    this.items = items;
    this.call = call;
  }

  keys(first: number, count: number, out: bigint): void {
    this.passOn(out, this.items.keys.slice(first, first + count));
  }

  find(keys: readonly string[]): number[] {
    return keys.map((key) => this.items.place(key) ?? -1);
  }

  release(): void {
    this.isReleased = true;
  }

  protected passOn(out: bigint, texts: readonly string[]): void {
    if (native.valueSetStrings(out, texts) !== 0) this.app.refused(this.call);
  }
}

/** The rows of a Table, each a text for each column. */
class Cells<T> extends Shown<T> {
  readonly #given: Given<(record: T) => readonly string[]>;

  constructor(
    node: bigint,
    app: Application,
    items: Items<T>,
    call: Call,
    texts: (record: T) => readonly string[],
  ) {
    super(node, app, items, call);
    this.#given = new Given(call, texts);
  }

  /** Passes on the texts of some records, or reports why there are none. They stay empty then. */
  cells(first: number, count: number, columns: number, out: bigint): void {
    this.app.compute(() => {
      try {
        const all: string[] = [];
        for (let place = first; place < first + count; place++) {
          const texts: unknown = this.#given.runGiven(this.items.records[place]!);
          this.#check(texts, columns, place);
          all.push(...texts as string[]);
        }
        this.passOn(out, all);
      } catch (thrown) {
        if (thrown instanceof Wrong) this.app.report(this.call.error(thrown.message));
        else this.app.failed(this.call, thrown);
      }
    });
  }

  /** Whether these are the texts of a record, and one for each column. */
  #check(texts: unknown, columns: number, place: number): void {
    refuseWrong(refusePromise(texts));
    const of = `as for the record "${this.items.keys[place]}"`;
    if (!Array.isArray(texts) || !texts.every((text) => typeof text === "string")) {
      const message = `the function has to return an array of strings, not ${this.app.shown(texts)}`;
      throw new Wrong(`${message}, ${of}`);
    }
    if (!texts.every((text) => text.isWellFormed())) {
      throw new Wrong(
        `the function has to return strings without halves of surrogate pairs, ${of}`,
      );
    }
    if (texts.length !== columns) {
      throw new Wrong(
        "the function has to return a text for each column, of which there are " +
          `${columns}, not ${texts.length} ${of}`,
      );
    }
  }
}

/** Reads the record of a row by its key, for the signal of that row. */
class Reading<T> implements Computed {
  readonly cell: Cell<T> = new Cell(this);
  readonly #items: Items<T>;
  readonly #key: string;

  constructor(items: Items<T>, place: number) {
    this.#items = items;
    this.#key = items.keys[place]!;
    this.cell.put(items.records[place]!);
  }

  /**
   * Returns whether the value has changed. A record that the application puts again may have been
   * changed in place, so it counts as changed each time.
   */
  run(): boolean {
    const place = this.#items.place(this.#key);
    // The row is about to go, and keeps what it had.
    if (place === undefined) return false;
    this.cell.put(this.#items.records[place]!);
    return true;
  }
}

/** The rows of a List, which a function of the application builds. */
class Rows<T> extends Shown<T> {
  readonly #given: Given<(record: Signal<T>) => Child>;

  constructor(
    node: bigint,
    app: Application,
    items: Items<T>,
    call: Call,
    row: (record: Signal<T>) => Child,
  ) {
    super(node, app, items, call);
    this.#given = new Given(call, row);
  }

  /**
   * Builds the row of the record at this place. What it throws has the library destroy what was
   * made and tell the application why, which then gets `rowError`.
   */
  row(place: number, record: bigint, list: bigint): void {
    const { app, call } = this;
    const wasBuilding = app.isBuildingRow;
    app.isBuildingRow = true;
    try {
      const reading = new Reading(this.items, place);
      const made = native.derivedNew(app.handle, [record], recompute(reading));
      if (made === 0n) {
        app.refused(call);
        return;
      }
      const wrong = this.#build(new Signal(app, made, reading.cell), list);
      if (wrong !== undefined) {
        app.rowError = wrong;
        throw wrong;
      }
    } finally {
      app.isBuildingRow = wasBuilding;
    }
  }

  #build(record: Signal<T>, list: bigint): NativaneError | undefined {
    const { app, call } = this;
    let node: unknown;
    try {
      node = this.#given.runGiven(record);
    } catch (thrown) {
      return call.error(`the function has thrown ${summary(thrown)}`, { cause: thrown });
    }
    const promise = refusePromise(node);
    if (promise !== undefined) return call.error(promise);
    if (!(node instanceof Node)) {
      return call.error(`the function has to return a node, not ${app.shown(node)}`);
    }
    if (node.app_ !== app) return call.error(OTHER_APPLICATION);
    // One without a handle could not be made, which was reported.
    if (node.handle_ === 0n || native.nodeAppend(list, node.handle_) === 0) return undefined;
    return call.error(native.lastError());
  }
}

/** What a Table and a List have in common. */
abstract class ShowsRecords extends Node {
  protected scrollTo_(method: string, key: string): this {
    if (!this.isOpen_) return this;
    const checked = checkedKey(this.app_, method, key);
    return checked === undefined ? this : this.change_(method, native.nodeScrollTo, checked);
  }

  /**
   * Whether these can be shown with this function. Reports the error if not, unless the records
   * could not be made, which was reported.
   */
  protected takes_(call: Call, records: unknown, row: unknown): boolean {
    const app = this.app_;
    if (!this.isOpen_) return false;
    if (!(records instanceof Records)) {
      const what = app.shown(records);
      app.report(call.error(`takes records, which \`ui.records\` makes, not ${what}`));
      return false;
    }
    return isFunction(app, call, row) && isOfSame(app, call, records) &&
      records.source_.handle_ !== 0n;
  }

  /** Takes note of what shows the records now, if the library has taken it. */
  protected showing_<T>(call: Call, status: number, items: Items<T>, shown: Shown<T>): this {
    if (status === 0) items.showing.push(new WeakRef(shown));
    else this.app_.refused(call);
    return this;
  }
}

/** What a Table has besides what is generated. */
export abstract class TableNode extends ShowsRecords {
  /**
   * Shows these records, each as a row. `texts` returns those of one, in an array with one for
   * each column.
   *
   * ```ts
   * const chosen = ui.state<string[]>([]);
   * ui.table()
   *   .child(ui.tableColumn().text("Name").grow(1))
   *   .child(ui.tableColumn().text("Size").width(90))
   *   .records(files, (file) => [file.name, `${file.size} kB`])
   *   // The keys of the selected records.
   *   .selection(chosen)
   *   .onChange((keys) => chosen.set(keys));
   * ```
   *
   * It runs for the rows in view and some around them, and again when a record has changed. If it
   * uses anything else, such as a unit that the user can choose, call `records` again when that
   * changes: this replaces the records that the Table has, and keeps the selection and the
   * position.
   *
   * If it throws, or returns something else than a text for each column, the handler for errors
   * learns of it, and the rows that were asked for together stay empty until something changes.
   */
  records<T>(records: Records<T>, texts: (record: T) => readonly string[]): this {
    const call = new Call("Table.records");
    if (!this.takes_(call, records, texts)) return this;
    const { items_ } = records;
    const shown = new Cells(this.handle_, this.app_, items_, call, texts);
    const status = native.tableSetRecords(
      this.handle_,
      items_.keys.length,
      shown.cells.bind(shown),
      shown.keys.bind(shown),
      shown.find.bind(shown),
      shown.release.bind(shown),
    );
    return this.showing_(call, status, items_, shown);
  }

  /**
   * Scrolls to the record with this key, no further than needed to show its row, when all changes
   * made so far are shown. So it can be called right after the record was put in. The last call
   * before that counts.
   *
   * Without effect if there is no such record then, or the Table is not shown.
   */
  scrollTo(key: string): this {
    return this.scrollTo_("Table.scrollTo", key);
  }
}

/** What a List has besides what is generated. */
export abstract class ListNode extends ShowsRecords {
  /**
   * Shows these records, each as a row of nodes. `row` builds the row of one and returns its
   * node, which may have others in it.
   *
   * ```ts
   * ui.list().records(tasks, (task) =>
   *   ui.checkbox()
   *     .text(task.map((task) => task.title))
   *     .checked(task.map((task) => task.isDone))
   *     .onChange((isDone) => tasks.put({ ...task.get(), isDone }))
   * );
   * ```
   *
   * It runs for the rows in view and some around them. It gets a signal with the record of the
   * row, which changes with the record, so bind the properties to it, and read it with `get` in
   * the handlers. It runs once each time a row is built, also again for one that comes back after
   * scrolling, and changes nothing: `ui.state`, `set` of a state and changes of records are errors
   * within it. What it makes, such as nodes, signals and handlers with all that they capture, goes
   * with the row. A row keeps its nodes while its record stays, also when the records are sorted.
   *
   * If it throws, or returns no node, the handler for errors learns of it, and the row stays
   * empty.
   */
  records<T>(records: Records<T>, row: (record: Signal<T>) => Child): this {
    const call = new Call("List.records");
    if (!this.takes_(call, records, row)) return this;
    const { items_ } = records;
    const shown = new Rows(this.handle_, this.app_, items_, call, row);
    const status = native.listSetRecords(
      this.handle_,
      items_.keys.length,
      shown.row.bind(shown),
      shown.keys.bind(shown),
      shown.find.bind(shown),
      shown.release.bind(shown),
    );
    return this.showing_(call, status, items_, shown);
  }

  /**
   * Scrolls to the record with this key, no further than needed to show its row, when all changes
   * made so far are shown. So it can be called right after the record was put in. The last call
   * before that counts.
   *
   * Without effect if there is no such record then, or the List is not shown.
   */
  scrollTo(key: string): this {
    return this.scrollTo_("List.scrollTo", key);
  }
}
