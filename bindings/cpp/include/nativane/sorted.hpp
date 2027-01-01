// Records that a click on a header sorts, and that stay sorted: the order, and what a
// click on a column does.

#ifndef NATIVANE_SORTED_HPP
#define NATIVANE_SORTED_HPP

#include <algorithm>
#include <concepts>
#include <cstddef>
#include <functional>
#include <memory>
#include <numeric>
#include <type_traits>
#include <unordered_map>
#include <utility>
#include <vector>

#include "error.hpp"

namespace nativane::detail {

/// Whether the first of two records comes before the second.
template <class F, class T>
concept order_of = std::is_invocable_r_v<bool, std::decay_t<F>&, const T&, const T&>;

/// A stable merge sort of `count` places, with room in `left` for half of them. That
/// of the standard library may not get an order that contradicts itself, as with a NaN.
template <class Before>
void merge_sort(std::size_t* places, std::size_t count, std::size_t* left, const Before& before)
{
    // Few are put in one by one, which is quicker.
    if (count <= 8) {
        for (std::size_t next = 1; next < count; ++next) {
            const std::size_t place = places[next];
            std::size_t to = next;
            for (; to > 0 && before(place, places[to - 1]); --to)
                places[to] = places[to - 1];
            places[to] = place;
        }
        return;
    }
    const std::size_t middle = count / 2;
    merge_sort(places, middle, left, before);
    merge_sort(places + middle, count - middle, left, before);
    // Nothing to do for what is in order.
    if (!before(places[middle], places[middle - 1]))
        return;
    // All of the second half comes first, as when an order is reversed.
    if (before(places[count - 1], places[0])) {
        std::rotate(places, places + middle, places + count);
        return;
    }
    std::copy(places, places + middle, left);
    std::size_t first = 0, second = middle, to = 0;
    while (first < middle && second < count) {
        if (before(places[second], left[first]))
            places[to++] = places[second++];
        else
            places[to++] = left[first++];
    }
    std::copy(left + first, left + middle, places + to);
}

/// The order in which records are kept.
template <class T>
struct kept_order {
    /// That which was named or clicked for it. The order stays without it.
    nva_node column = 0;
    /// Whether the first comes before the second, ascending.
    std::function<bool(const T&, const T&)> order;
    /// The places of all in this order, compiled for the function of the application.
    std::function<std::vector<std::size_t>(const std::vector<T>&, bool)> places;
    bool is_reversed = false;

    bool before(const T& a, const T& b) const
    {
        // Turned round, so that equal ones stay equal.
        return is_reversed ? order(b, a) : order(a, b);
    }

    /// After those that are equal to it.
    std::size_t place_of_new(const std::vector<T>& all, const T& record) const
    {
        const auto found = std::partition_point(
            all.begin(), all.end(), [&](const T& one) { return !before(record, one); });
        return static_cast<std::size_t>(found - all.begin());
    }

    /// Where the record at `place` belongs when it is `record`: no further than it has
    /// to go.
    std::size_t place_of_changed(const std::vector<T>& all, std::size_t place,
        const T& record) const
    {
        const auto at = all.begin() + static_cast<std::ptrdiff_t>(place);
        if (place > 0 && before(record, all[place - 1])) {
            const auto found = std::partition_point(
                all.begin(), at, [&](const T& one) { return !before(record, one); });
            return static_cast<std::size_t>(found - all.begin());
        }
        if (place + 1 < all.size() && before(all[place + 1], record)) {
            const auto found = std::partition_point(
                at + 1, all.end(), [&](const T& one) { return before(one, record); });
            return static_cast<std::size_t>(found - all.begin()) - 1;
        }
        return place;
    }
};

template <class T, class F>
kept_order<T> make_order(F by)
{
    const auto held = std::make_shared<std::decay_t<F>>(std::move(by));
    const auto order = [held](const T& a, const T& b) -> bool {
        if constexpr (order_of<F, T>)
            return static_cast<bool>(std::invoke(*held, a, b));
        else
            return static_cast<bool>(std::invoke(*held, a) < std::invoke(*held, b));
    };
    kept_order<T> made;
    made.order = order;
    made.places = [order](const std::vector<T>& all, bool is_reversed) {
        std::vector<std::size_t> places(all.size()), left(all.size() / 2);
        std::iota(places.begin(), places.end(), std::size_t{0});
        merge_sort(places.data(), places.size(), left.data(),
            [&](std::size_t a, std::size_t b) {
                return is_reversed ? order(all[b], all[a]) : order(all[a], all[b]);
            });
        return places;
    };
    return made;
}

/// Runs what a click on a column does with records, as `run_event` does a handler.
template <class Kept>
void run_clicked(void* user_data, nva_node) noexcept
{
    auto& clicked = *static_cast<Kept*>(user_data);
    guard(clicked.from, [&] { clicked.function(); });
}

/// What a click on a `table_column` does: first records are sorted, then the
/// application hears of it. The library has one callback for both.
struct column_click {
    /// What the application has set, with the function that runs it.
    std::shared_ptr<void> heard;
    nva_event_fn run_heard = nullptr;
    /// Of the records that named the column last, which are told by their signal.
    std::shared_ptr<void> sort;
    nva_event_fn run_sort = nullptr;
    nva_signal sorts = 0;
};

/// The columns whose clicks are heard or sort. Those of an application are used on its
/// thread only.
inline std::unordered_map<nva_node, std::weak_ptr<column_click>>& columns() noexcept
{
    thread_local std::unordered_map<nva_node, std::weak_ptr<column_click>> all;
    return all;
}

inline void run_column(void* user_data, nva_node node) noexcept
{
    const auto click = *static_cast<std::shared_ptr<column_click>*>(user_data);
    // Copies, as each may set another one.
    const std::shared_ptr<void> sort = click->sort, heard = click->heard;
    const nva_event_fn run_sort = click->run_sort, run_heard = click->run_heard;
    if (sort)
        run_sort(sort.get(), node);
    if (heard)
        run_heard(heard.get(), node);
}

/// That of this column, or nothing if the library has refused it.
inline std::shared_ptr<column_click> column_click_of(nva_node node, const call& from)
{
    auto& all = columns();
    if (const auto found = all.find(node); found != all.end())
        if (auto click = found->second.lock())
            return click;
    auto click = std::make_shared<column_click>();
    using held = std::shared_ptr<column_click>;
    // The library releases it also if it refuses the call.
    if (!check(nva_table_column_on_click(node, &run_column, new held(click), &release<held>), from))
        return nullptr;
    // Those of columns that are gone, with their handlers.
    std::erase_if(all, [](const auto& one) { return one.second.expired(); });
    all.insert_or_assign(node, click);
    return click;
}

} // namespace nativane::detail

#endif
