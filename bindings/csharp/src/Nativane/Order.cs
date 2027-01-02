using System;
using System.Collections.Generic;

namespace Nativane;

internal static class Ordering
{
    internal const string NotAsync =
        "a function that gives an order cannot be async, as what is compared has to be there when "
        + "it returns: load in a handler, and put the records then";

    // The places of these in order, where equal ones stay as they are, also if the order is
    // reversed. That of .NET throws for a comparison that contradicts itself, as a wrong one of
    // the application does, and puts an exception of its own around that of a comparison. This
    // merges pieces that are sorted, and loses none.
    internal static int[] Places<T>(
        IReadOnlyList<T> items, IComparer<T> comparer, bool isReversed)
    {
        var from = new int[items.Count];
        for (var i = 0; i < from.Length; i++)
        {
            from[i] = i;
        }
        var to = new int[from.Length];
        for (long width = 1; width < from.Length; width *= 2)
        {
            for (long start = 0; start < from.Length; start += 2 * width)
            {
                var middle = (int)Math.Min(start + width, from.Length);
                var end = (int)Math.Min(start + (2 * width), from.Length);
                Merge((int)start, middle, end);
            }
            (from, to) = (to, from);
        }
        return from;

        void Merge(int first, int middle, int end)
        {
            // Those that are in order already, as most are after a small change.
            if (middle == end || !IsBefore(from[middle], from[middle - 1]))
            {
                Array.Copy(from, first, to, first, end - first);
                return;
            }
            var (left, right) = (first, middle);
            for (var at = first; at < end; at++)
            {
                var isRight = left == middle || (right < end && IsBefore(from[right], from[left]));
                to[at] = isRight ? from[right++] : from[left++];
            }
        }

        bool IsBefore(int one, int other) =>
            (isReversed
                ? comparer.Compare(items[other], items[one])
                : comparer.Compare(items[one], items[other])) < 0;
    }
}

// How the application compares records.
internal abstract class Ordering<T>
{
    // Null if there is no function, which the method reports.
    internal static Ordering<T>? By(IComparer<T>? comparer) =>
        comparer is null ? null : new ByComparer(comparer);

    internal static Ordering<T>? By(Comparison<T>? comparison) =>
        comparison is null ? null : new ByComparer(Comparer<T>.Create(comparison));

    internal static Ordering<T>? By<TKey>(Func<T, TKey>? key, IComparer<TKey>? comparer) =>
        key is null ? null : new ByKey<TKey>(key, comparer ?? Comparer<TKey>.Default);

    internal abstract int Compare(T one, T other);

    internal abstract int[] Places(IReadOnlyList<T> records, bool isReversed);

    private sealed class ByComparer(IComparer<T> comparer) : Ordering<T>
    {
        internal override int Compare(T one, T other) => comparer.Compare(one, other);

        internal override int[] Places(IReadOnlyList<T> records, bool isReversed) =>
            Ordering.Places(records, comparer, isReversed);
    }

    private sealed class ByKey<TKey>(Func<T, TKey> key, IComparer<TKey> comparer) : Ordering<T>
    {
        internal override int Compare(T one, T other) => comparer.Compare(key(one), key(other));

        internal override int[] Places(IReadOnlyList<T> records, bool isReversed)
        {
            // Once for each, as `OrderBy` does.
            var keys = new TKey[records.Count];
            for (var i = 0; i < keys.Length; i++)
            {
                keys[i] = key(records[i]);
            }
            return Ordering.Places(keys, comparer, isReversed);
        }
    }
}

// The order in which records are kept. `Column` was named or clicked for it, and the order stays
// without it.
internal sealed class KeptOrder<T>(
    ulong column, WeakReference<ColumnClick> clicked, Ordering<T> by, bool isReversed)
{
    internal ulong Column => column;

    internal WeakReference<ColumnClick> Clicked => clicked;

    internal bool IsReversed => isReversed;

    internal int[] Places(IReadOnlyList<T> records) => by.Places(records, isReversed);

    // After those that are equal to it.
    internal int PlaceOfNew(List<T> records, T record) =>
        First(0, records.Count, place => IsBefore(record, records[place]));

    // Where the record at `place` belongs when it is `record`: no further than it has to go.
    internal int PlaceOfChanged(List<T> records, int place, T record)
    {
        if (place > 0 && IsBefore(record, records[place - 1]))
        {
            return First(0, place, other => IsBefore(record, records[other]));
        }
        if (place + 1 < records.Count && IsBefore(records[place + 1], record))
        {
            return First(
                place + 1, records.Count, other => !IsBefore(records[other], record)) - 1;
        }
        return place;
    }

    private bool IsBefore(T one, T other) =>
        (isReversed ? by.Compare(other, one) : by.Compare(one, other)) < 0;

    // The first place from `low` to `high` for which `isThere`, which is so for all after it.
    // `high` if there is none.
    private static int First(int low, int high, Func<int, bool> isThere)
    {
        while (low < high)
        {
            var middle = low + ((high - low) / 2);
            if (isThere(middle))
            {
                high = middle;
            }
            else
            {
                low = middle + 1;
            }
        }
        return low;
    }
}
