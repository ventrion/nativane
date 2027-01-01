using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Nativane;

public sealed unsafe partial class Table
{
    /// <summary>Shows records, each as a row, in place of those that it has. Selection and position
    /// stay.</summary>
    /// <remarks>
    /// <code>
    /// var chosen = ui.State&lt;IReadOnlyList&lt;string>>([]);
    /// ui.Table()
    ///     .Children(ui.TableColumn().Text("Name").Grow(1), ui.TableColumn().Text("Size"))
    ///     .Records(files, file => [file.Name, $"{file.Size} kB"])
    ///     // The keys of the selected records.
    ///     .Selection(chosen).OnChange(chosen.Set);
    /// </code>
    /// <para>The function runs for the rows in view and some around them, and again when a record
    /// has changed. It only computes. If it uses anything else, such as a unit that the user can
    /// choose, call <c>Records</c> again when that changes.</para>
    /// <para>If it throws, or returns another number of texts, that is an error, and the rows that
    /// were asked for together stay empty until something changes.</para>
    /// </remarks>
    /// <typeparam name="T">The type of a record.</typeparam>
    /// <param name="records">The records.</param>
    /// <param name="texts">Returns the texts of one, one for each column.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The Table.</returns>
    public Table Records<T>(
        Records<T> records,
        Func<T, IEnumerable<string>> texts,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        const string method = "Table.Records";
        if (Calls.Shows(this, records, texts, method, file, line))
        {
            var rows = new TableRows<T>(this, records.Items, texts, method, file, line);
            var status = Native.nva_table_set_records(
                Handle, (nuint)records.Items.All.Count, &Callbacks.Cells, &Callbacks.Keys,
                &Callbacks.Find, Callbacks.Keep(rows), &Callbacks.ReleaseRecords);
            rows.Begin(status);
        }
        return this;
    }
}

public sealed unsafe partial class List
{
    /// <summary>Shows records, each as a row of nodes, in place of those that it has.</summary>
    /// <remarks>
    /// <code>
    /// ui.List().Records(tasks, task => ui.Checkbox()
    ///     .Text(task.Map(one => one.Title))
    ///     .Checked(task.Map(one => one.IsDone))
    ///     .OnChange(isDone => tasks.Put(task.Value with { IsDone = isDone })));
    /// </code>
    /// <para>The function builds the row of one record and returns its node, which may have others
    /// in it. It runs for the rows in view and some around them, once each time a row is built,
    /// also again for one that comes back after scrolling. It gets a signal with the record of the
    /// row, which changes with the record: have the properties follow it, and read its
    /// <c>Value</c> in the handlers.</para>
    /// <para>It changes nothing: to make a state, to set one and to change records are errors
    /// within it. What it makes, such as nodes, signals and handlers, goes with the row. A row
    /// keeps its nodes while its record stays, also when the records are sorted.</para>
    /// <para>If it throws, or returns no node, that is an error, and the row stays empty.</para>
    /// </remarks>
    /// <typeparam name="T">The type of a record.</typeparam>
    /// <param name="records">The records.</param>
    /// <param name="row">Builds the row of one.</param>
    /// <param name="file">Filled in by the compiler.</param>
    /// <param name="line">Filled in by the compiler.</param>
    /// <returns>The List.</returns>
    public List Records<T>(
        Records<T> records,
        Func<Signal<T>, IChild> row,
        [CallerFilePath] string file = "",
        [CallerLineNumber] int line = 0)
    {
        const string method = "List.Records";
        if (Calls.Shows(this, records, row, method, file, line))
        {
            var rows = new ListRows<T>(this, records.Items, row, method, file, line);
            var status = Native.nva_list_set_records(
                Handle, (nuint)records.Items.All.Count, &Callbacks.Row, &Callbacks.Keys,
                &Callbacks.Find, Callbacks.Keep(rows), &Callbacks.ReleaseRecords);
            rows.Begin(status);
        }
        return this;
    }
}

public sealed unsafe partial class TableColumn
{
    // What a click does, which only the library holds, so that it goes with the node.
    internal WeakReference<ColumnClick> Clicked { get; } = new(null!);
}

// What a click on a TableColumn does: first records are sorted, then the application hears of it.
// The library has one callback for both.
internal sealed class ColumnClick
{
    internal Held? Sort { get; set; }

    // The signal of the records that `Sort` sorts, those that named the column last.
    internal ulong Sorted { get; set; }

    internal Held? Heard { get; set; }
}

internal static unsafe partial class Calls
{
    // The compiler prefers it for a TableColumn, whose click may sort records, too.
    internal static void On(
        TableColumn column,
        delegate*<ulong, delegate* unmanaged<void*, ulong, void>, void*,
            delegate* unmanaged<void*, void>, int> _,
        Delegate handler, string method, string file, int line)
    {
        if (handler is null)
        {
            Wrong(column, method, "takes a handler, not null", file, line);
        }
        else if (Listen(column, method, file, line) is { } clicked)
        {
            clicked.Heard = new Held(column.Ui, handler, method, file, line);
        }
    }

    // Has the library tell of a click. Null if it does not, as if the column is gone.
    internal static ColumnClick? Listen(TableColumn column, string method, string file, int line)
    {
        if (!column.Clicked.TryGetTarget(out var clicked))
        {
            column.Clicked.SetTarget(clicked = new ColumnClick());
        }
        var status = Native.nva_table_column_on_click(
            column.Handle, &Callbacks.ColumnClicked, Callbacks.Keep(clicked), &Callbacks.Release);
        Check(column, status, method, file, line);
        return status == 0 ? clicked : null;
    }

    // Whether a Table or a List can show these records with this function. Records that could not
    // be made have been reported.
    internal static bool Shows<T>(
        Node node, Records<T> records, Delegate function, string method, string file, int line)
    {
        var reason = records is null ? "takes records, not null"
            : function is null ? "takes a function, not null"
            : records.Ui != node.Ui ? ShownRecords.Foreign
            : node.Ui.IsElsewhere ? NativaneException.Elsewhere
            : null;
        if (reason is not null)
        {
            Wrong(node, method, reason, file, line);
            return false;
        }
        return node.Handle != 0 && records!.Handle != 0;
    }
}

// No exception leaves one of these, as in the rest of this class.
internal static unsafe partial class Callbacks
{
    [UnmanagedCallersOnly]
    internal static void ColumnClicked(void* data, ulong node)
    {
        var clicked = (ColumnClick)Target(data)!;
        // Each by itself, so that an exception of one is told with its call.
        if (clicked.Sort is { } sort)
        {
            Run(sort, held => held.Call());
        }
        if (clicked.Heard is { } heard)
        {
            Run(heard, held => held.Call());
        }
    }

    [UnmanagedCallersOnly]
    internal static void Cells(void* data, nuint first, nuint count, nuint columns, ulong to) =>
        Run<ShownRecords>(
            data, shown => shown.Cells((int)first, (int)count, (int)columns, to));

    [UnmanagedCallersOnly]
    internal static void Row(void* data, nuint place, ulong record, ulong list) =>
        Run<ShownRecords>(data, shown => shown.Row((int)place, record, list));

    [UnmanagedCallersOnly]
    internal static void Keys(void* data, nuint first, nuint count, ulong to) =>
        Run<ShownRecords>(data, shown => shown.Keys((int)first, (int)count, to));

    [UnmanagedCallersOnly]
    internal static void Find(void* data, byte** keys, nuint* lengths, nuint count, long* places) =>
        Run<ShownRecords>(data, shown =>
        {
            for (nuint i = 0; i < count; i++)
            {
                places[i] = shown.Place(Utf8.Decode(keys[i], lengths[i]));
            }
        });

    [UnmanagedCallersOnly]
    internal static void ReleaseRecords(void* data)
    {
        ((ShownRecords)Target(data)!).Released();
        GCHandle.FromIntPtr((nint)data).Free();
    }
}

// What the library asks for the records of a Table or a List.
internal abstract class ShownRecords(Node node, string method, string file, int line)
    : Given(node.Ui, method, file, line)
{
    internal const string Foreign = "the signals or nodes belong to different applications";

    internal ulong Node { get; } = node.Handle;

    internal abstract void Cells(int first, int count, int columns, ulong to);

    internal abstract void Row(int place, ulong record, ulong list);

    internal abstract void Keys(int first, int count, ulong to);

    internal abstract int Place(string key);

    // The library has others, or the node is gone.
    internal abstract void Released();
}

internal abstract unsafe class ShownRecords<T>(
    Node node, RecordItems<T> items, string method, string file, int line)
    : ShownRecords(node, method, file, line)
{
    protected Ui Ui { get; } = node.Ui;

    protected RecordItems<T> Items => items;

    // The library has answered the call that gives it this.
    internal void Begin(int status)
    {
        Check(status);
        if (status == 0)
        {
            items.Showing.Add(this);
        }
    }

    internal override void Released() => items.Showing.Remove(this);

    internal override void Cells(int first, int count, int columns, ulong to)
    {
    }

    internal override void Row(int place, ulong record, ulong list)
    {
    }

    internal override void Keys(int first, int count, ulong to) =>
        PassOn(items.Keys.GetRange(first, count), to);

    internal override int Place(string key) => items.Place(key);

    protected void PassOn(List<string> texts, ulong to) =>
        Check(Utf8.Give(texts, to, &Native.nva_value_set_strings));
}

// The rows of a Table, each with a text for each column.
internal sealed class TableRows<T>(
    Table table, RecordItems<T> items, Func<T, IEnumerable<string>> texts, string method,
    string file, int line)
    : ShownRecords<T>(table, items, method, file, line)
{
    // Without all texts the rows stay empty.
    internal override void Cells(int first, int count, int columns, ulong to) =>
        Ui.Compute(() =>
        {
            try
            {
                var all = new List<string>();
                for (var place = first; place < first + count; place++)
                {
                    all.AddRange(TextsOf(place, columns));
                }
                PassOn(all, to);
            }
            catch (Exception e)
            {
                Failed(e);
            }
            return true;
        });

    private string[] TextsOf(int place, int columns)
    {
        var of = $"as for the record \"{Items.Keys[place]}\"";
        var made = texts(Items.All[place])
            ?? throw new Refused($"the function has to return texts, not null, {of}");
        string[] row = [.. made];
        if (row.Length != columns)
        {
            throw new Refused(
                "the function has to return a text for each column, of which there are "
                + $"{columns}, not {row.Length} {of}");
        }
        foreach (var text in row)
        {
            try
            {
                Utf8.Check(text);
            }
            catch (Refused e)
            {
                var reason = e.Message.Replace("takes", "the function has to return");
                throw new Refused($"{reason}, {of}");
            }
        }
        return row;
    }
}

// The rows of a List, which a function of the application builds.
internal sealed unsafe class ListRows<T>(
    List list, RecordItems<T> items, Func<Signal<T>, IChild> row, string method, string file,
    int line)
    : ShownRecords<T>(list, items, method, file, line)
{
    private readonly string method = method;

    internal override void Row(int place, ulong record, ulong list) =>
        Ui.BuildRow(() =>
        {
            try
            {
                Build(place, record, list);
            }
            catch (Exception e)
            {
                Failed(e);
                Fail();
            }
        });

    private void Build(int place, ulong record, ulong list)
    {
        var computed = new RowSignal<T>(Ui, Items, place, method, File, Line);
        var made = Native.nva_derived_new(
            Ui.Handle, &record, 1, &Callbacks.Recompute,
            Callbacks.Keep(computed, GCHandleType.Weak), &Callbacks.Release);
        if (made == 0)
        {
            Check(Native.nva_last_error());
            Fail();
            return;
        }
        var node = row(new Signal<T>(Ui, made, computed.Cell))
            ?? throw new Refused("the function has to return a node, not null");
        // One that could not be made has been reported.
        if (node.Node.Handle == 0)
        {
            return;
        }
        if (node.Node.Ui != Ui)
        {
            throw new Refused(Foreign);
        }
        var status = Native.nva_node_append(list, node.Node.Handle);
        if (status != 0)
        {
            Check(status);
            Fail();
        }
    }

    // Has the library destroy what was made. It was told of already, so no one sees the text.
    private static void Fail()
    {
        ReadOnlySpan<byte> reason = "the row could not be built"u8;
        fixed (byte* text = reason)
        {
            _ = Native.nva_callback_fail(text, (nuint)reason.Length);
        }
    }
}

// Reads the record of a row by its key, for the signal that the function gets.
internal sealed class RowSignal<T> : Computed
{
    private readonly RecordItems<T> items;
    private readonly string key;

    internal RowSignal(
        Ui ui, RecordItems<T> items, int place, string method, string file, int line)
        : base(ui, [], method, file, line)
    {
        this.items = items;
        key = items.Keys[place];
        Cell = new Cell<T> { Value = items.All[place], Has = true, Source = this };
    }

    internal Cell<T> Cell { get; }

    // One that is put again may have been changed in place, so it counts as changed each time.
    protected override bool Compute()
    {
        var place = items.Place(key);
        // The row is about to go, and keeps what it had.
        if (place < 0)
        {
            return false;
        }
        Cell.Value = items.All[place];
        return true;
    }
}
