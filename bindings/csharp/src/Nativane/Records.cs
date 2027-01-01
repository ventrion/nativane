using System;
using System.Collections;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics.CodeAnalysis;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;

namespace Nativane;

// Who holds what (Signal.cs has it for signals):
//
// - `RecordItems` has the records and finds them by their keys, and nothing else;
// - the `Records` that the application gets have these, and the signal that tells of a change;
// - what the library holds for a Table or a List, `ShownRecords`, has the items and the function
//   that makes a row, and never the `Records`;
// - what computes the signal of a row, `RowSignal`, has the items and the key of the record, and
//   the library holds it weakly.
//
// The functions of the application that read the records only compute: nothing changes while one
// runs, so a place that was looked up stays right until it is used.

/// <summary>Many items of the application, each with a key, which a <c>Table</c> or a
/// <c>List</c> shows. <c>ui.Records(items, key)</c> makes them.</summary>
/// <remarks>
/// <code>
/// var files = ui.Records(ReadFolder(), file => file.Path);
/// ui.Label().Text(files.Map(all => $"{all.Count} files"));
/// ui.Table()
///     .Children(ui.TableColumn().Text("Name").Grow(1), ui.TableColumn().Text("Size").Width(90))
///     .Records(files, file => [file.Name, $"{file.Size} kB"]);
///
/// files.Update("src/main.rs", file => file with { Size = 12 });
/// files.SortBy(file => file.Name);
/// </code>
/// <para>A change copies and compares nothing except the record that it is about, and finds it by
/// its key without a search. So 100,000 records are no more trouble than ten. <c>Insert</c> and
/// <c>Remove</c> move every record after the one they are about: take many out with one <c>Set</c>
/// of those that stay, and put many in in the same way.</para>
/// <para>The key is a text that belongs to one record alone and stays the same, such as a path or
/// the number in a database. Two records with the same key are an error, and so is an empty
/// key.</para>
/// <para>The records are the objects themselves and not copies. One that was changed in place has
/// to be given to <c>Put</c>, or nobody learns of it.</para>
/// <para>The functions that make a key, the texts of a row or an order only compute: a change of
/// records or states from there is an error. What a function throws leaves the method that was
/// given it, and nothing has changed.</para>
/// <para>Reading them, as with <c>foreach</c>, follows nothing: <c>Map</c> and <c>Selected</c>
/// make signals. A loop goes through the records that were there when it began, so it may change
/// them. On another thread than that of the application, reading is an error and finds none; a
/// record by its place is an exception there.</para>
/// </remarks>
/// <typeparam name="T">The type of a record.</typeparam>
public sealed class Records<T> : IReadOnlyList<T>
{
    private readonly Ui ui;
    private readonly RecordItems<T> items = new();
    private readonly Func<T, string> key;

    // What others depend on. It releases the handle, which is 0 if it could not be made.
    private readonly Signal<IReadOnlyList<T>> source;
    private KeptOrder<T>? kept;

    internal Records(
        Ui ui, ulong handle, IEnumerable<T> records, Func<T, string> key, string file, int line)
    {
        this.ui = ui;
        this.key = key;
        var cell = new Cell<IReadOnlyList<T>> { Value = items.View, Has = true };
        source = new Signal<IReadOnlyList<T>>(ui, handle, cell);
        if (handle == 0)
        {
            return;
        }
        try
        {
            var (all, keys) = Checked(records);
            items.Replace(all, keys);
        }
        catch (Refused e)
        {
            ui.Wrong("Ui.Records", e.Message, file, line);
        }
    }

    /// <summary>The <c>nva_signal</c> of the C ABI that tells of a change, for tools and tests, or
    /// 0 if it could not be made, which is an error of its own. An application does not need
    /// it.</summary>
    public ulong Handle => source.Handle;

    /// <summary>How many records there are.</summary>
    public int Count => MayRead("Records.Count") ? items.All.Count : 0;

    /// <summary>The record at a place, counted from 0.</summary>
    /// <param name="index">The place.</param>
    /// <exception cref="ArgumentOutOfRangeException">There are not so many.</exception>
    /// <exception cref="NativaneException">This is another thread than that of the
    /// application.</exception>
    public T this[int index]
    {
        get
        {
            const string method = "Records.Item";
            // There is nothing to return, so this is no error that is reported.
            if (ui.IsElsewhere)
            {
                var (file, line) = NativaneException.Caller();
                throw new NativaneException(method, NativaneException.Elsewhere, file, line);
            }
            ui.Reads(source.Handle, "Records");
            return items.All[index];
        }
    }

    /// <summary>Goes through the records in their order, as they are now.</summary>
    /// <returns>The enumerator.</returns>
    public IEnumerator<T> GetEnumerator() =>
        (MayRead("Records.GetEnumerator") ? items.View : Enumerable.Empty<T>()).GetEnumerator();

    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();

    /// <summary>The record with this key, or the default of its type, such as <c>null</c>, if there
    /// is none.</summary>
    /// <remarks>In a function that computes a signal it is an error, as that would not follow the
    /// record: <c>Selected</c> gives a signal of it.</remarks>
    /// <param name="key">The key.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The record.</returns>
    public T? Get(
        string key, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) =>
        Find("Records.Get", key, file, line, out var record) ? record : default;

    /// <summary>Looks for the record with this key, as <c>Get</c> does, and says whether there is
    /// one.</summary>
    /// <param name="key">The key.</param>
    /// <param name="record">The record, or the default of its type.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>Whether there is one.</returns>
    public bool TryGet(
        string key,
        [MaybeNullWhen(false)] out T record,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        Find("Records.TryGet", key, file, line, out record);

    /// <summary>Makes a signal whose value is computed from all records, in their order. It is
    /// computed again after every change of one of them.</summary>
    /// <remarks>
    /// <code>var open = tasks.Map(all => all.Count(task => !task.IsDone));</code>
    /// The function gets a list that always has the present records, and takes a copy of what is to
    /// stay. For the rest it is like
    /// <see cref="Signal{T}.Map{TResult}(Func{T, TResult}, string, int)"/>.
    /// </remarks>
    /// <typeparam name="TResult">The type of the value.</typeparam>
    /// <param name="compute">Computes it, at once and after each change.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The signal.</returns>
    public Signal<TResult> Map<TResult>(
        Func<IReadOnlyList<T>, TResult> compute,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        const string method = "Records.Map";
        if (compute is null)
        {
            ui.Wrong(method, "takes a function, not null", file, line);
            return new Signal<TResult>(ui, 0, new Cell<TResult>());
        }
        var all = items.View;
        return Signal.Derive(() => compute(all), method, file, line, Input);
    }

    /// <summary>Makes a signal of the records with these keys, such as those that are selected in a
    /// <c>Table</c>.</summary>
    /// <remarks>
    /// <code>
    /// var title = tasks.Selected(chosen).Map(found => found is [var one] ? one.Title : "");
    /// </code>
    /// They are in the order of the records, and a key that no record has, as that of one that was
    /// removed, is left out. The signal follows both, and copies only these records. As one may
    /// have been changed in place, it counts as changed with every change of a record, unless none
    /// is selected.
    /// </remarks>
    /// <typeparam name="TList">The type of the list of keys.</typeparam>
    /// <param name="keys">A signal of the keys.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The signal.</returns>
    public Signal<IReadOnlyList<T>> Selected<TList>(
        Signal<TList> keys,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
        where TList : IEnumerable<string>
    {
        const string method = "Records.Selected";
        if (keys is null)
        {
            ui.Wrong(method, "takes a signal of keys, not null", file, line);
            return new Signal<IReadOnlyList<T>>(ui, 0, new Cell<IReadOnlyList<T>>());
        }
        // It must not hold the signal or these records, whose finalizers release the handles.
        var (app, all, chosen) = (ui, items, keys.Cell);
        return Signal.Derive<IReadOnlyList<T>>(
            () =>
            {
                var wanted = chosen.Value?.ToArray();
                if (wanted is null || wanted.Contains(null))
                {
                    app.Wrong(method, "takes keys, not null", file, line);
                    return new Found<T>([]);
                }
                var places = new SortedSet<int>();
                foreach (var one in wanted)
                {
                    if (all.Place(one, !app.Ended) is >= 0 and var place)
                    {
                        places.Add(place);
                    }
                    else if (WrongKey(one) is { } reason)
                    {
                        app.Wrong(method, reason, file, line);
                        return new Found<T>([]);
                    }
                }
                return new Found<T>([.. places.Select(place => all.All[place])]);
            },
            method, file, line, Input, new Input(keys.Ui, keys.Handle, keys.Cell));
    }

    /// <summary>Puts a record in the place of the one with the same key, or after all others if
    /// there is none.</summary>
    /// <param name="record">The record.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    // Preferred for `Put(record)`, as `State.Set` is, which has the other one for the same reason.
    [OverloadResolutionPriority(1)]
    public void Put(
        T record, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) =>
        Put(record, new Call("Records.Put", file, line));

    /// <summary>Puts a record in its place, for a method that is given as a handler.</summary>
    /// <param name="record">The record.</param>
    public void Put(T record) => Put(record, new Call("Records.Put", "", 0));

    /// <summary>Puts another record in, so that it is at <c>index</c> afterwards, counted from
    /// 0.</summary>
    /// <remarks>It is an error, which changes nothing, if there is one with the same key, if
    /// <c>index</c> is past the end, or if the records are kept sorted.</remarks>
    /// <param name="index">The place.</param>
    /// <param name="record">The record.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void Insert(
        int index, T record, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0) =>
        Change(new("Records.Insert", file, line), call =>
        {
            CheckUnsorted();
            if (index < 0)
            {
                throw new Refused($"takes a position counted from 0, not {index}");
            }
            var key = KeyOf(record);
            if (items.Place(key) >= 0)
            {
                throw EqualKeys(key);
            }
            var count = items.All.Count;
            if (index > count)
            {
                throw new Refused($"there is no record {index}, counted from 0, among {count}");
            }
            CheckNumber(count + 1);
            if (Announce(call))
            {
                items.Insert(index, record, key);
                Tell(call);
            }
        });

    /// <summary>Puts what a function makes of the record with this key in its place.</summary>
    /// <remarks>
    /// <code>files.Update("src/main.rs", file => file with { Size = 12 });</code>
    /// The key has to stay the same. Another one is an error, which changes nothing. So is a record
    /// that was replaced meanwhile, as by an <c>Update</c> of the same one within the function:
    /// what it returns would take that change away. If the function itself removes the record,
    /// nothing else happens.
    /// </remarks>
    /// <param name="key">The key.</param>
    /// <param name="change">Gets the record and returns the new one. It does not run if there is
    /// none.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>Whether there was such a record.</returns>
    public bool Update(
        string key,
        Func<T, T> change,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        var isThere = false;
        Change(new("Records.Update", file, line), call =>
        {
            CheckFunction(change);
            var place = items.Place(CheckText(key));
            if (place < 0)
            {
                return;
            }
            isThere = true;
            var old = items.All[place];
            var update = new RecordUpdate(key);
            items.Updating.Push(update);
            T record;
            try
            {
                record = change(old);
            }
            finally
            {
                items.Updating.Pop();
            }
            if (record is null && old is not null)
            {
                throw new Refused("the function has returned null, not the new record");
            }
            var now = KeyOf(record);
            if (now != key)
            {
                throw new Refused(
                    $"the key of a record cannot change from \"{key}\" to \"{now}\", put another "
                    + "record in");
            }
            // It may have moved, or gone.
            place = items.Place(key);
            if (place < 0)
            {
                return;
            }
            if (update.IsReplaced)
            {
                throw new Refused(
                    $"the record \"{key}\" was replaced while Update changed it: make all of the "
                    + "change in one Update");
            }
            Replace(call, place, record);
        });
        return isThere;
    }

    /// <summary>Takes the record with this key out.</summary>
    /// <param name="key">The key.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>Whether there was one.</returns>
    public bool Remove(
        string key, [CallerFilePath] string file = "", [CallerLineNumber] int line = 0)
    {
        var isThere = false;
        Change(new("Records.Remove", file, line), call =>
        {
            var place = items.Place(CheckText(key));
            isThere = place >= 0;
            if (isThere && Announce(call))
            {
                items.Remove(place);
                items.HasReplaced(key);
                Tell(call);
            }
        });
        return isThere;
    }

    /// <summary>Replaces all records. Two with the same key are an error, which changes
    /// nothing.</summary>
    /// <remarks>A <c>List</c> keeps the rows of the keys that stay. A <c>Table</c> keeps its
    /// position by number, and shows those as selected whose key is selected.</remarks>
    /// <param name="records">The new ones.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void Set(
        IEnumerable<T> records,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        Change(new("Records.Set", file, line), call =>
        {
            var (all, keys) = Checked(records);
            if (kept is { } order)
            {
                var places = ui.Compute(() => order.Places(all));
                all = Array.ConvertAll(places, place => all[place]);
                keys = Array.ConvertAll(places, place => keys[place]);
            }
            if (Announce(call))
            {
                items.Replace(all, keys);
                items.HasReplaced(null);
                Tell(call);
            }
        });

    /// <summary>Sorts the records by what a function makes of each, as <c>OrderBy</c> does: those
    /// for which that is equal keep their order.</summary>
    /// <remarks>
    /// <code>files.SortBy(file => file.Name, StringComparer.CurrentCultureIgnoreCase);</code>
    /// Records that come later are not sorted in: <c>KeepSorted</c> does that. For records that it
    /// keeps sorted this is an error.
    /// </remarks>
    /// <typeparam name="TKey">The type of what is compared.</typeparam>
    /// <param name="by">Returns what is compared, such as the name.</param>
    /// <param name="comparer">Compares two of them, or <c>null</c> for the order that their type
    /// has.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void SortBy<TKey>(
        Func<T, TKey> by,
        IComparer<TKey>? comparer = null,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        Sort(Ordering<T>.By(by, comparer), false, new("Records.SortBy", file, line));

    /// <summary>Sorts the records as <c>SortBy</c> does, the largest first.</summary>
    /// <typeparam name="TKey">The type of what is compared.</typeparam>
    /// <param name="by">Returns what is compared, such as the size.</param>
    /// <param name="comparer">Compares two of them, or <c>null</c> for the order that their type
    /// has.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void SortByDescending<TKey>(
        Func<T, TKey> by,
        IComparer<TKey>? comparer = null,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        Sort(Ordering<T>.By(by, comparer), true, new("Records.SortByDescending", file, line));

    /// <summary>Sorts the records by a comparison of two, as <c>List&lt;T&gt;.Sort</c> does. But
    /// those that are equal keep their order.</summary>
    /// <remarks>For records that are kept sorted this is an error.</remarks>
    /// <param name="comparison">Returns a negative number if the first comes before the second, a
    /// positive one if it comes after it, and 0 if they are equal.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void Sort(
        Comparison<T> comparison,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        Sort(Ordering<T>.By(comparison), false, new("Records.Sort", file, line));

    /// <inheritdoc cref="Sort(Comparison{T}, string, int)"/>
    /// <param name="comparer">Compares two records.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void Sort(
        IComparer<T> comparer,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        Sort(Ordering<T>.By(comparer), false, new("Records.Sort", file, line));

    /// <summary>Has a click on the header of a column sort the records by what a function makes of
    /// each, and keeps them sorted. Call it once for each column.</summary>
    /// <remarks>
    /// <code>
    /// files.KeepSorted(name, file => file.Name);
    /// files.KeepSorted(size, file => file.Size);
    /// </code>
    /// <para>The first column named sorts at the start. A click on another one sorts by that, a
    /// second click on the same one reverses the order, and the arrow of the column shows it. The
    /// <c>OnClick</c> of the column runs after that. Records that are equal keep their order, also
    /// when it is reversed.</para>
    /// <para>A record that <c>Put</c>, <c>Update</c> or <c>Set</c> gives goes to its place; the
    /// selection stays with it. So sorting and <c>Insert</c> are errors from now on. A record that
    /// was changed in place is to be put before the next one is changed. Nothing is sorted again as
    /// a whole for one record. The function only computes, and may be called at any change.</para>
    /// <para>The column may be that of any <c>Table</c>, or of none yet; a click on it sorts these
    /// records. They have one order, and only the column that gave it has an arrow. Named again, a
    /// column has the new order. A column sorts one set of records, that which named it last.
    /// Without its column an order stays.</para>
    /// </remarks>
    /// <typeparam name="TKey">The type of what is compared.</typeparam>
    /// <param name="column">The column.</param>
    /// <param name="by">Returns what is compared, such as the name.</param>
    /// <param name="comparer">Compares two of them, or <c>null</c> for the order that their type
    /// has.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void KeepSorted<TKey>(
        TableColumn column,
        Func<T, TKey> by,
        IComparer<TKey>? comparer = null,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        KeepSorted(column, Ordering<T>.By(by, comparer), file, line);

    /// <summary>Has a click on the header of a column sort the records by a comparison of two, and
    /// keeps them sorted. Call it once for each column.</summary>
    /// <inheritdoc path="/remarks"
    /// cref="KeepSorted{TKey}(TableColumn, Func{T, TKey}, IComparer{TKey}, string, int)"/>
    /// <param name="column">The column.</param>
    /// <param name="comparison">Returns a negative number if the first comes before the second, a
    /// positive one if it comes after it, and 0 if they are equal.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void KeepSorted(
        TableColumn column,
        Comparison<T> comparison,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        KeepSorted(column, Ordering<T>.By(comparison), file, line);

    /// <inheritdoc cref="KeepSorted(TableColumn, Comparison{T}, string, int)"/>
    /// <param name="column">The column.</param>
    /// <param name="comparer">Compares two records.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    public void KeepSorted(
        TableColumn column,
        IComparer<T> comparer,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0) =>
        KeepSorted(column, Ordering<T>.By(comparer), file, line);

    /// <summary>How many there are, within <c>&lt;Records &gt;</c>.</summary>
    /// <returns>The text.</returns>
    public override string ToString() =>
        ui.IsElsewhere ? "<Records>" : $"<Records {items.All.Count}>";

    /// <summary>Not for use: an <c>async</c> function cannot compute a signal.</summary>
    /// <typeparam name="TResult">The type of the value.</typeparam>
    /// <param name="compute">The function.</param>
    /// <returns>Nothing.</returns>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(Signal.NotAsync, true)]
    public Signal<TResult> Map<TResult>(Func<IReadOnlyList<T>, Task<TResult>> compute) =>
        throw new NotSupportedException();

    /// <inheritdoc cref="Map{TResult}(Func{IReadOnlyList{T}, Task{TResult}})"/>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(Signal.NotAsync, true)]
    public Signal<Task> Map(Func<IReadOnlyList<T>, Task> compute) =>
        throw new NotSupportedException();

    /// <summary>Not for use: an <c>async</c> function cannot give an order.</summary>
    /// <typeparam name="TTask">What it returns.</typeparam>
    /// <param name="by">The function.</param>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(Ordering.NotAsync, true)]
    public void SortBy<TTask>(Func<T, TTask> by)
        where TTask : Task =>
        throw new NotSupportedException();

    /// <inheritdoc cref="SortBy{TTask}(Func{T, TTask})"/>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(Ordering.NotAsync, true)]
    public void SortByDescending<TTask>(Func<T, TTask> by)
        where TTask : Task =>
        throw new NotSupportedException();

    /// <inheritdoc cref="SortBy{TTask}(Func{T, TTask})"/>
    /// <param name="column">The column.</param>
    /// <param name="by">The function.</param>
    [EditorBrowsable(EditorBrowsableState.Never)]
    [Obsolete(Ordering.NotAsync, true)]
    public void KeepSorted<TTask>(TableColumn column, Func<T, TTask> by)
        where TTask : Task =>
        throw new NotSupportedException();

    internal Ui Ui => ui;

    internal RecordItems<T> Items => items;

    private Input Input => new(ui, source.Handle, source.Cell);

    // Runs what changes the records, if they can be changed here, and reports what it finds
    // wrong. If they could not be made, that was reported.
    private void Change(Call call, Action<Call> change)
    {
        if (source.Handle == 0 || !ui.CanChange(call.Method, call.File, call.Line))
        {
            return;
        }
        try
        {
            change(call);
        }
        catch (Refused e)
        {
            ui.Wrong(call.Method, e.Message, call.File, call.Line);
        }
    }

    private void Put(T record, Call call) =>
        Change(call, call =>
        {
            var key = KeyOf(record);
            var place = items.Place(key);
            if (place >= 0)
            {
                Replace(call, place, record);
                return;
            }
            CheckNumber(items.All.Count + 1);
            var to = kept is { } order
                ? ui.Compute(() => order.PlaceOfNew(items.All, record))
                : items.All.Count;
            if (Announce(call))
            {
                items.Insert(to, record, key);
                Tell(call);
            }
        });

    // Whether the application may read the records here. On another thread that is an error.
    private bool MayRead(string method, string file = "", int line = 0)
    {
        if (ui.IsElsewhere)
        {
            if (source.Handle != 0)
            {
                ui.Wrong(method, NativaneException.Elsewhere, file, line);
            }
            return false;
        }
        ui.Reads(source.Handle, "Records");
        return true;
    }

    private bool Find(
        string method, string key, string file, int line, [MaybeNullWhen(false)] out T record)
    {
        record = default;
        if (!MayRead(method, file, line))
        {
            return false;
        }
        if (key is not null && items.Place(key, !ui.Ended) is >= 0 and var place)
        {
            record = items.All[place];
            return true;
        }
        if (WrongKey(key) is { } reason)
        {
            ui.Wrong(method, reason, file, line);
        }
        return false;
    }

    private void Sort(Ordering<T>? by, bool isReversed, Call call) =>
        Change(call, _ =>
        {
            CheckUnsorted();
            CheckFunction(by);
            var places = ui.Compute(() => by.Places(items.All, isReversed));
            if (!IsInOrder(places) && Announce(call))
            {
                items.Reorder(places);
                Tell(call);
            }
        });

    private void KeepSorted(TableColumn column, Ordering<T>? by, string file, int line) =>
        Change(new("Records.KeepSorted", file, line), call =>
        {
            if (column is null)
            {
                throw new Refused("takes a TableColumn, not null");
            }
            CheckFunction(by);
            if (column.Handle == 0)
            {
                return;
            }
            if (column.Ui != ui)
            {
                throw new Refused(ShownRecords.Foreign);
            }
            if (kept is null || kept.Column == column.Handle)
            {
                if (!SortFrom(column, by, kept?.IsReversed ?? false, call))
                {
                    return;
                }
            }
            else
            {
                var status = Native.nva_table_column_set_sort(column.Handle, (int)SortOrder.None);
                ui.Check(status, call.Method, file, line);
                if (status != 0)
                {
                    return;
                }
            }
            if (Calls.Listen(column, call.Method, file, line) is { } clicked)
            {
                var sort = () => Change(call, _ =>
                {
                    var isReversed = kept?.Column == column.Handle && !kept.IsReversed;
                    SortFrom(column, by, isReversed, call);
                });
                clicked.Sort = new Held(ui, sort, call.Method, file, line);
                clicked.Sorted = source.Handle;
            }
        });

    // Keeps this order from now on, and has the arrow on its column. Returns whether it could.
    private bool SortFrom(TableColumn column, Ordering<T> by, bool isReversed, Call call)
    {
        var order = new KeptOrder<T>(column.Handle, column.Clicked, by, isReversed);
        var places = ui.Compute(() => order.Places(items.All));
        // Before anything changes, as the column may be gone.
        var arrow = isReversed ? SortOrder.Descending : SortOrder.Ascending;
        var status = Native.nva_table_column_set_sort(column.Handle, (int)arrow);
        ui.Check(status, call.Method, call.File, call.Line);
        if (status != 0 || !Announce(call))
        {
            return false;
        }
        var old = kept;
        kept = order;
        if (!IsInOrder(places))
        {
            items.Reorder(places);
        }
        Tell(call);
        // Unless that column sorts others by now.
        if (old is not null && old.Column != order.Column
            && old.Clicked.TryGetTarget(out var clicked) && clicked.Sorted == source.Handle)
        {
            // Fails if it is gone, which is no matter.
            _ = Native.nva_table_column_set_sort(old.Column, (int)SortOrder.None);
        }
        return true;
    }

    // Puts a record where the one at `place` is, or where it belongs now.
    private void Replace(Call call, int place, T record)
    {
        var to = kept is { } order
            ? ui.Compute(() => order.PlaceOfChanged(items.All, place, record))
            : place;
        if (!Announce(call))
        {
            return;
        }
        items.Put(place, record);
        items.HasReplaced(items.Keys[place]);
        if (to == place)
        {
            Tell(call, place);
            return;
        }
        items.Move(place, to);
        Tell(call);
    }

    // Says that they are about to change, and whether they may. The library runs nothing of the
    // application in here or in the calls of `Tell`, and asks for the rows in the next turn.
    private bool Announce(Call call)
    {
        var status = Native.nva_source_changed(source.Handle);
        ui.Check(status, call.Method, call.File, call.Line);
        return status == 0;
    }

    // Tells the Tables and Lists that the record at this place has changed, or without one that
    // there are other records or that their order has changed.
    private void Tell(Call call, int? place = null)
    {
        foreach (var shown in items.Showing)
        {
            var status = place is { } one
                ? Native.nva_node_update_record(shown.Node, (nuint)one)
                : Native.nva_node_reset_records(shown.Node, (nuint)items.All.Count);
            ui.Check(status, call.Method, call.File, call.Line);
        }
    }

    private void CheckUnsorted()
    {
        if (kept is not null)
        {
            throw new Refused(
                "these records are kept sorted: Put gives a record its place, and a click on a "
                + "column sorts them");
        }
    }

    private string KeyOf(T record) => CheckKey(ui.Compute(() => key(record)));

    // All records with their keys.
    private (T[] All, string[] Keys) Checked(IEnumerable<T> records)
    {
        if (records is null)
        {
            throw new Refused("takes records, not null");
        }
        var all = records.ToArray();
        CheckNumber(all.Length);
        var keys = ui.Compute(() => Array.ConvertAll(all, record => key(record)));
        var seen = new HashSet<string>(keys.Length);
        foreach (var one in keys)
        {
            if (!seen.Add(CheckKey(one)))
            {
                throw EqualKeys(one);
            }
        }
        return (all, keys);
    }

    private static string CheckKey(string key)
    {
        if (key is "")
        {
            throw new Refused("the key of a record cannot be empty");
        }
        try
        {
            Utf8.Check(key);
        }
        catch (Refused e)
        {
            throw new Refused($"the key of a record {e.Message.Replace("takes", "has to be")}");
        }
        return key;
    }

    private static string CheckText(string key) =>
        WrongKey(key) is { } reason ? throw new Refused(reason) : key;

    // Why no record can have this key, if that is so. An empty one is only not there.
    private static string? WrongKey(string? key)
    {
        if (key is null)
        {
            return "takes a key, not null";
        }
        try
        {
            Utf8.Check(key);
            return null;
        }
        catch (Refused e)
        {
            return e.Message;
        }
    }

    private static void CheckFunction([NotNull] object? function)
    {
        if (function is null)
        {
            throw new Refused("takes a function, not null");
        }
    }

    private static void CheckNumber(int count)
    {
        // `MAX_RECORDS` of the library.
        const int most = 100_000_000;
        if (count > most)
        {
            throw new Refused($"a Table or List takes at most {most} records, not {count}");
        }
    }

    private static Refused EqualKeys(string key) => new($"two records have the key \"{key}\"");

    private static bool IsInOrder(int[] places)
    {
        for (var i = 0; i < places.Length; i++)
        {
            if (places[i] != i)
            {
                return false;
            }
        }
        return true;
    }
}

public sealed unsafe partial class Ui
{
    /// <summary>Makes records: many items, each with a key, which a <c>Table</c> or a <c>List</c>
    /// shows, and which change one by one.</summary>
    /// <remarks><code>var files = ui.Records(ReadFolder(), file => file.Path);</code></remarks>
    /// <typeparam name="T">The type of a record.</typeparam>
    /// <param name="records">The first records, which are copied into a list.</param>
    /// <param name="key">Returns the key of a record, a text that no other one has and that stays
    /// the same.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The records.</returns>
    public Records<T> Records<T>(
        IEnumerable<T> records,
        Func<T, string> key,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        const string method = "Ui.Records";
        ulong handle = 0;
        if (key is null)
        {
            Wrong(method, "takes a function, not null", file, line);
        }
        else
        {
            handle = Made(Native.nva_source_new(Handle), method, file, line);
        }
        return new Records<T>(this, handle, records, key!, file, line);
    }
}

// The name and the place of a call, for its errors.
internal readonly record struct Call(string Method, string File, int Line);

// A call of `Records.Update` whose function runs.
internal sealed class RecordUpdate(string key)
{
    internal string Key { get; } = key;

    // Whether the record was replaced meanwhile.
    internal bool IsReplaced { get; set; }
}

// The records in their order, each with its key.
internal sealed class RecordItems<T>
{
    private Dictionary<string, int> places = [];

    // The places before this one are right. Those of the records after it are at least as large
    // as this, and are set again when one of them is looked for. So many records can come in at
    // the front with little work for each.
    private int settled;

    // A copy of the records, until the next change.
    private T[]? copy;

    internal RecordItems() => View = new RecordView<T>(this);

    // Only this class changes it.
    internal List<T> All { get; } = [];

    internal List<string> Keys { get; } = [];

    // What the application gets. It stays the same object, as signals are computed from it.
    internal RecordView<T> View { get; }

    // For a loop, which may change the records.
    internal T[] Copy => copy ??= [.. All];

    // What the library has for the Tables and Lists that show them.
    internal List<ShownRecords> Showing { get; } = [];

    // The calls of `Update` that are under way.
    internal Stack<RecordUpdate> Updating { get; } = new();

    internal void Replace(T[] all, string[] keys)
    {
        Refill(all, keys);
        places = new Dictionary<string, int>(keys.Length);
        for (settled = 0; settled < keys.Length; settled++)
        {
            places[keys[settled]] = settled;
        }
    }

    // Puts at each place the record that was at the one named for it.
    internal void Reorder(int[] from)
    {
        settled = 0;
        Refill(
            Array.ConvertAll(from, place => All[place]),
            Array.ConvertAll(from, place => Keys[place]));
    }

    internal void Insert(int place, T record, string key)
    {
        copy = null;
        settled = place == settled && place == Keys.Count ? settled + 1 : Math.Min(settled, place);
        All.Insert(place, record);
        Keys.Insert(place, key);
        places[key] = place;
    }

    // In place of the one that is there, which has the same key.
    internal void Put(int place, T record)
    {
        copy = null;
        All[place] = record;
    }

    internal void Remove(int place)
    {
        copy = null;
        settled = Math.Min(settled, place);
        places.Remove(Keys[place]);
        All.RemoveAt(place);
        Keys.RemoveAt(place);
    }

    internal void Move(int place, int to)
    {
        copy = null;
        var (record, key) = (All[place], Keys[place]);
        All.RemoveAt(place);
        Keys.RemoveAt(place);
        All.Insert(to, record);
        Keys.Insert(to, key);
        var (first, last) = (Math.Min(place, to), Math.Max(place, to));
        if (last >= settled)
        {
            settled = Math.Min(settled, first);
            return;
        }
        // The others keep their places.
        for (var at = first; at <= last; at++)
        {
            places[Keys[at]] = at;
        }
    }

    // Where the record with this key is, or -1. After the end of the application nothing is
    // settled, as any thread may be here.
    internal int Place(string key, bool maySettle = true)
    {
        if (!places.TryGetValue(key, out var place))
        {
            return -1;
        }
        if (place < settled)
        {
            return place;
        }
        if (!maySettle)
        {
            return Keys.IndexOf(key);
        }
        for (; settled < Keys.Count; settled++)
        {
            places[Keys[settled]] = settled;
        }
        return places[key];
    }

    // Tells the calls of `Update` that are under way, without a key that all were replaced.
    internal void HasReplaced(string? key)
    {
        foreach (var update in Updating)
        {
            update.IsReplaced |= key is null || update.Key == key;
        }
    }

    private void Refill(T[] all, string[] keys)
    {
        copy = null;
        All.Clear();
        All.AddRange(all);
        Keys.Clear();
        Keys.AddRange(keys);
    }
}

// The records as the application sees them: always the present ones, which nobody can change
// through it. A loop goes through those that were there when it began.
internal sealed class RecordView<T>(RecordItems<T> items) : IReadOnlyList<T>
{
    public int Count => items.All.Count;

    public T this[int index] => items.All[index];

    public IEnumerator<T> GetEnumerator() => ((IEnumerable<T>)items.Copy).GetEnumerator();

    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
}

// What `Records.Selected` has found. None is the same as none, so that nothing changes then.
internal sealed class Found<T>(T[] all) : IReadOnlyList<T>
{
    public int Count => all.Length;

    public T this[int index] => all[index];

    public IEnumerator<T> GetEnumerator() => ((IEnumerable<T>)all).GetEnumerator();

    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();

    public override bool Equals(object? obj) =>
        ReferenceEquals(this, obj) || (Count == 0 && obj is Found<T> { Count: 0 });

    public override int GetHashCode() => Count == 0 ? 0 : RuntimeHelpers.GetHashCode(this);
}
