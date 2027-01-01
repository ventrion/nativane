// Records: many items with keys, which change in place (ADR 0022). Part of
// nativane.hpp, which has the documentation.
//
// Who holds what: `record_items` has the records and finds them by their keys, and
// nothing else. The `records` that the application gets has these, the function that
// makes a key, and the number of the signal that tells of a change. What the library
// has for a Table is `rows`: the items and the function that makes the texts of a row.
// What it has for a List is `list_rows`: the items and the function that builds a row.
// So records live as long as a handle, a signal, a Table or a List needs them, and
// nothing keeps itself alive through the library.
//
// The record that a row follows is a signal of the binding, computed from the one that
// the library has for the row. It reads the record by its key, so it goes with the row
// and keeps its last value once the record is gone.
//
// The functions of the application that read the records run while a `computing`
// lives, or in a callback that computes a signal. Nothing changes then, so none of
// them sees a record move.
#ifndef NATIVANE_RECORDS_HPP
#define NATIVANE_RECORDS_HPP

#include <algorithm>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <initializer_list>
#include <iterator>
#include <memory>
#include <numeric>
#include <optional>
#include <ranges>
#include <source_location>
#include <string>
#include <string_view>
#include <type_traits>
#include <unordered_map>
#include <utility>
#include <vector>

#include "error.hpp"
#include "property.hpp"
#include "signal.hpp"
#include "sorted.hpp"

namespace nativane {

template <class T>
class records;

class table_column;

/// Declared here, defined with the other handles.
class child;

namespace detail {

/// What can be a record. Records take each other's places, so it is not enough that
/// they can be made of another one.
template <class T>
concept record = std::movable<T> && !std::is_same_v<T, bool>;

/// What makes the key of a record: a function, or a pointer to a member.
template <class F, class T>
concept key_of = std::is_invocable_v<std::decay_t<F>&, const T&>
    && transfer<std::string>::accepts<std::decay_t<std::invoke_result_t<std::decay_t<F>&, const T&>>>;

/// A function of a record, or a member of it, that gives something else than a key.
template <class F, class T>
concept key_of_no_text = std::is_invocable_v<std::decay_t<F>&, const T&> && !key_of<F, T>;

/// What makes the texts of a record: a range of texts, such as a `std::vector` or a
/// `std::array` of `std::string`.
template <class F, class T>
concept row_of = std::is_invocable_v<std::decay_t<F>&, const T&>
    && text_range<std::decay_t<std::invoke_result_t<std::decay_t<F>&, const T&>>>;

/// What builds the row of a record in a List: a function of the signal of that record,
/// which returns a node that can be in another one.
template <class F, class T>
concept builds_rows = requires(std::decay_t<F>& function, signal<T> record) {
    { function(std::move(record)) } -> std::convertible_to<child>;
};

/// What records are sorted by: a function of one, or a pointer to a member.
template <class F, class T>
concept sort_key_of = std::is_invocable_v<std::decay_t<F>&, const T&>
    && requires(F& by, const T& a) {
           static_cast<bool>(std::invoke(by, a) < std::invoke(by, a));
       };

/// What a Table takes: `MAX_RECORDS` of the library.
inline constexpr std::size_t most_records = 100'000'000;

inline std::string quoted(std::string_view key)
{
    return std::string("\"").append(key).append("\"");
}

/// Whether the text is UTF-8: no byte out of place, nothing longer than it needs to
/// be, no surrogate and nothing past U+10FFFF. The standard library cannot be asked.
inline bool is_utf8(std::string_view text) noexcept
{
    for (std::size_t at = 0; at < text.size();) {
        const auto lead = static_cast<unsigned char>(text[at++]);
        if (lead < 0x80)
            continue;
        if (lead < 0xC2 || lead > 0xF4)
            return false;
        // How many bytes follow, and between what the first of them is.
        int follow = lead < 0xE0 ? 1 : lead < 0xF0 ? 2 : 3;
        unsigned low = lead == 0xE0 ? 0xA0 : lead == 0xF0 ? 0x90 : 0x80;
        unsigned high = lead == 0xED ? 0x9F : lead == 0xF4 ? 0x8F : 0xBF;
        for (; follow > 0; --follow, ++at, low = 0x80, high = 0xBF) {
            if (at == text.size())
                return false;
            const auto next = static_cast<unsigned char>(text[at]);
            if (next < low || next > high)
                return false;
        }
    }
    return true;
}

/// Quoted text that may be any bytes: all but ASCII is written as `\xff`.
inline std::string escaped(std::string_view bytes)
{
    constexpr std::string_view digits = "0123456789abcdef";
    std::string all = "\"";
    for (const char one : bytes) {
        const auto byte = static_cast<unsigned char>(one);
        if (byte >= 0x20 && byte < 0x7F)
            all += one;
        else
            all.append({'\\', 'x', digits[byte >> 4], digits[byte & 0xF]});
    }
    return all += '"';
}

/// The records in their order with their keys.
template <class T>
class record_list {
    struct hash {
        using is_transparent = void;
        std::size_t operator()(std::string_view text) const noexcept
        {
            return std::hash<std::string_view>{}(text);
        }
    };
    using places = std::unordered_map<std::string, std::size_t, hash, std::equal_to<>>;
    /// A key and the place of its record. It stays where it is.
    using entry = typename places::value_type;

public:
    std::size_t size() const noexcept { return all_.size(); }
    const std::vector<T>& all() const noexcept { return all_; }
    const std::string& key(std::size_t place) const noexcept { return order_[place]->first; }

    /// Where the record with this key is.
    std::optional<std::size_t> find(std::string_view key)
    {
        const auto found = places_.find(key);
        if (found == places_.end())
            return std::nullopt;
        if (found->second >= settled_)
            settle();
        return found->second;
    }

    void reserve(std::size_t count)
    {
        all_.reserve(count);
        order_.reserve(count);
        places_.reserve(count);
    }

    /// Before `add`: what can fail for lack of memory is done then.
    void make_room()
    {
        if (all_.size() == all_.capacity())
            all_.reserve(all_.size() * 2 + 8);
        if (order_.size() == order_.capacity())
            order_.reserve(order_.size() * 2 + 8);
    }

    /// Puts another record at this place. False if there is one with this key.
    bool add(std::size_t place, T&& record, std::string&& key)
    {
        const auto [added, is_new] = places_.try_emplace(std::move(key), place);
        if (!is_new)
            return false;
        const bool is_settled_end = place == settled_ && place == all_.size();
        // In parentheses, as <windows.h> has a macro `min`.
        settled_ = is_settled_end ? place + 1 : (std::min)(settled_, place);
        all_.insert(all_.begin() + difference(place), std::move(record));
        order_.insert(order_.begin() + difference(place), &*added);
        return true;
    }

    /// Puts a record in the place of another one, which it returns.
    T replace(std::size_t place, T&& record)
    {
        return std::exchange(all_[place], std::move(record));
    }

    T take(std::size_t place)
    {
        settled_ = (std::min)(settled_, place);
        T record = std::move(all_[place]);
        all_.erase(all_.begin() + difference(place));
        const entry* const old = order_[place];
        order_.erase(order_.begin() + difference(place));
        places_.erase(places_.find(old->first));
        return record;
    }

    /// Puts the record at `from` at `to`, and those between one further.
    void move(std::size_t from, std::size_t to) noexcept
    {
        settled_ = (std::min)({settled_, from, to});
        const auto turn = [from, to](auto& one) {
            const auto at = [&one](std::size_t place) { return one.begin() + difference(place); };
            if (to < from)
                std::rotate(at(to), at(from), at(from + 1));
            else
                std::rotate(at(from), at(from + 1), at(to + 1));
        };
        turn(all_);
        turn(order_);
    }

    /// Puts at each place the record that was at the one that `from` has for it.
    void reorder(const std::vector<std::size_t>& from)
    {
        std::vector<T> all;
        std::vector<entry*> order;
        all.reserve(from.size());
        order.reserve(from.size());
        for (const std::size_t place : from) {
            all.push_back(std::move(all_[place]));
            order.push_back(order_[place]);
        }
        all_.swap(all);
        order_.swap(order);
        settled_ = 0;
    }

private:
    static std::ptrdiff_t difference(std::size_t place) noexcept
    {
        return static_cast<std::ptrdiff_t>(place);
    }

    void settle() noexcept
    {
        for (; settled_ < order_.size(); ++settled_)
            order_[settled_]->second = settled_;
    }

    std::vector<T> all_;
    std::vector<entry*> order_;
    places places_;
    /// The places before this one are right. Those of the records after it are at least
    /// as large as this, and are set again when one of them is looked for. So many
    /// records can come in at the front with little work for each.
    std::size_t settled_ = 0;
};

/// A Table or a List that shows some records.
struct shown_in {
    nva_node node;
};

/// A call of `update` that is under way.
struct update_frame {
    std::string_view key;
    bool is_replaced;
    update_frame* outer;
};

template <class T>
struct record_items {
    record_list<T> list;
    std::optional<kept_order<T>> kept;
    /// Each ends with what the library has for it.
    std::vector<const shown_in*> shown;
    update_frame* updating = nullptr;

    /// Tells the calls of `update` that their record is not the one they have a copy of.
    void has_replaced(std::string_view key) const noexcept
    {
        for (update_frame* one = updating; one != nullptr; one = one->outer)
            one->is_replaced |= one->key == key;
    }
    void has_replaced_all() const noexcept
    {
        for (update_frame* one = updating; one != nullptr; one = one->outer)
            one->is_replaced = true;
    }
};

/// Makes the key of a record.
template <class T>
struct key_maker {
    key_maker() = default;
    key_maker(const key_maker&) = delete;
    key_maker& operator=(const key_maker&) = delete;
    virtual ~key_maker() = default;
    /// False for a null pointer in place of text.
    virtual bool make(const T& record, std::string& key) = 0;
};

inline bool copy_text(const transfer<std::string>::raw& text, std::string& to)
{
    if (text.start == nullptr && text.size != 0)
        return false;
    if (text.size == NVA_STRLEN)
        to = text.start;
    else
        to.assign(text.start == nullptr ? "" : text.start, text.size);
    return true;
}

template <class T, class F>
struct key_maker_of final : key_maker<T> {
    explicit key_maker_of(F given) : function(std::move(given)) {}
    bool make(const T& record, std::string& key) override
    {
        const auto& made = std::invoke(function, record);
        return copy_text(transfer<std::string>::from(made), key);
    }
    F function;
};

/// What the application holds of its records.
template <class T>
struct records_handle {
    records_handle(nva_app in, nva_signal signal, std::unique_ptr<key_maker<T>> maker)
        : app(in), id(signal), key(std::move(maker)), items(std::make_shared<record_items<T>>())
    {
    }
    records_handle(const records_handle&) = delete;
    records_handle& operator=(const records_handle&) = delete;
    ~records_handle() { release_signal(app, id); }

    const nva_app app;
    /// 0 if they could not be made. That was reported, so what is done with them is not.
    const nva_signal id;
    const std::unique_ptr<key_maker<T>> key;
    const std::shared_ptr<record_items<T>> items;
};

/// What the library asks a Table and a List for in the same way: the keys of their
/// records and the places of keys.
template <class T>
struct record_source : shown_in {
    record_source(nva_node in_node, nva_app in, const call& given,
        std::shared_ptr<record_items<T>> of)
        : shown_in{in_node}, app(in), from(given), items(std::move(of))
    {
    }
    record_source(const record_source&) = delete;
    record_source& operator=(const record_source&) = delete;
    ~record_source() { std::erase(items->shown, this); }

    void keys(std::size_t first, std::size_t count, nva_value out) const
    {
        using texts = transfer<std::vector<std::string>>;
        texts::raw list;
        list.starts.reserve(count);
        list.sizes.reserve(count);
        for (std::size_t place = first; place < first + count && place < items->list.size(); ++place)
            texts::add(list, transfer<std::string>::from(items->list.key(place)));
        check(texts::pass(out, list), from);
    }

    void find(const char* const* wanted, const std::size_t* lengths, std::size_t count,
        std::int64_t* places) const
    {
        for (std::size_t i = 0; i < count; ++i)
            if (const auto place = items->list.find(std::string_view(wanted[i], lengths[i])))
                places[i] = static_cast<std::int64_t>(*place);
    }

    const nva_app app;
    const call from;
    const std::shared_ptr<record_items<T>> items;
};

/// What the library asks for the rows of a Table.
template <class T, class F>
struct rows : record_source<T> {
    rows(nva_node in_table, nva_app in, const call& given, F row, std::shared_ptr<record_items<T>> of)
        : record_source<T>(in_table, in, given, std::move(of)), function(std::move(row))
    {
    }

    /// Passes on the texts of some records. Without that they stay empty.
    void cells(std::size_t first, std::size_t count, std::size_t columns, nva_value out)
    {
        using row = std::decay_t<std::invoke_result_t<F&, const T&>>;
        using texts = transfer<std::vector<std::string>>;
        const computing now(this->app);
        const std::vector<T>& all = this->items->list.all();
        // The library reads them when all are there.
        std::vector<row> made;
        made.reserve(count);
        texts::raw list;
        for (std::size_t place = first; place < first + count && place < all.size(); ++place) {
            const row& last = made.emplace_back(std::invoke(function, all[place]));
            const std::size_t before = list.starts.size();
            for (auto&& each : last)
                texts::add(list, transfer<std::string>::from(each));
            const std::size_t added = list.starts.size() - before;
            if (added != columns) {
                fail(this->from,
                    "the function has to return a text for each column, of which there are "
                        + std::to_string(columns) + ", not " + std::to_string(added)
                        + " as for the record " + detail::quoted(this->items->list.key(place)));
                return;
            }
        }
        check(texts::pass(out, list), this->from);
    }

    F function;
};

/// What the library asks for the rows of a List.
template <class T, class F>
struct list_rows : record_source<T> {
    list_rows(nva_node in_list, nva_app in, const call& given, F row,
        std::shared_ptr<record_items<T>> of)
        : record_source<T>(in_list, in, given, std::move(of)), function(std::move(row))
    {
    }

    /// Builds the row of the record at this place and puts it into the List. What
    /// is made for a row that stays empty goes with it.
    void build(std::size_t place, nva_signal record, nva_node list)
    {
        if (place >= this->items->list.size())
            return;
        auto compute = [items = this->items, key = this->items->list.key(place)](
                           bool&) -> std::shared_ptr<const T> {
            const auto found = items->list.find(key);
            if (!found)
                return nullptr;
            return std::make_shared<const T>(items->list.all()[*found]);
        };
        // A record that was put again, or changed where `==` does not look, is a change.
        auto follows = derive<T>(this->app, {record, 0}, std::move(compute), this->from,
            [](const T&, const T&) { return false; });
        const auto made = std::invoke(function, std::move(follows));
        if (made.handle() != 0 && nva_node_append(list, made.handle()) < 0) {
            // Said once, after this function, and what it has made goes at once.
            const std::string why = nva_last_error_message();
            this_thread.told = nullptr;
            fail(this->from, why);
        }
    }

    F function;
};

template <class Rows>
void row_of_list(void* user_data, std::size_t place, nva_signal record, nva_node list) noexcept
{
    const in_computation now;
    auto& rows = *static_cast<Rows*>(user_data);
    guard(rows.from, [&] { rows.build(place, record, list); });
}

template <class Rows>
void cells_of_rows(void* user_data, std::size_t first, std::size_t count, std::size_t columns,
    nva_value out) noexcept
{
    const in_computation now;
    auto& rows = *static_cast<Rows*>(user_data);
    guard(rows.from, [&] { rows.cells(first, count, columns, out); });
}

template <class Rows>
void keys_of_rows(void* user_data, std::size_t first, std::size_t count, nva_value out) noexcept
{
    const in_computation now;
    const auto& rows = *static_cast<const Rows*>(user_data);
    guard(rows.from, [&] { rows.keys(first, count, out); });
}

template <class Rows>
void find_rows(void* user_data, const char* const* keys, const std::size_t* lengths,
    std::size_t count, std::int64_t* places) noexcept
{
    const in_computation now;
    const auto& rows = *static_cast<const Rows*>(user_data);
    guard(rows.from, [&] { rows.find(keys, lengths, count, places); });
}

/// The elements of a range. Those of a container that nobody needs any more are moved.
template <class T, class R>
std::vector<T> list_of(R&& range)
{
    if constexpr (std::is_same_v<R, std::vector<T>>) {
        return std::move(range);
    } else {
        std::vector<T> all;
        if constexpr (std::ranges::sized_range<R>)
            all.reserve(static_cast<std::size_t>(std::ranges::size(range)));
        const auto end = std::ranges::end(range);
        for (auto at = std::ranges::begin(range); at != end; ++at) {
            if constexpr (!std::is_lvalue_reference_v<R> && !std::ranges::view<std::remove_cvref_t<R>>)
                all.emplace_back(std::ranges::iter_move(at));
            else
                all.emplace_back(*at);
        }
        return all;
    }
}

} // namespace detail

/// Many items of the application, each with a key, which a `table` or a `list` shows.
/// `ui::records` makes them:
///
///     auto files = ui.records(read_folder(), [](const file& f) { return f.path; });
///     ui.label().text(files.map(
///         [](const std::vector<file>& all) { return std::to_string(all.size()) + " files"; }));
///     ui.table()
///         .child(ui.table_column().text("Name").grow(1))
///         .child(ui.table_column().text("Size").width(90))
///         .records(files, [](const file& f) {
///             return std::vector{f.name, std::to_string(f.size) + " kB"};
///         });
///
///     files.update("src/main.rs", [](file& f) { f.size = 12; });
///     files.sort_by(&file::size);
///
/// They read like a `state` with a list. But a change copies and compares nothing
/// except the record that it is about, and finds it by its key without a search. So
/// 100,000 records are no more trouble than ten.
///
/// The key is a text that belongs to one record alone and stays the same, such as a
/// path or the number in a database. Two records with the same key are an error, and
/// so is a key that is empty or no UTF-8, as a file name may be.
///
/// The functions that make a key, the texts of a row or an order only compute: they
/// change nothing, like that of `map`. A change from there is an error, as it is on
/// another thread than that of the application, and once that has ended. So it is from
/// the function that builds a row of a `list`. An exception that a function throws
/// leaves the method that it was given to, and changes nothing; that of the functions
/// for the rows goes to the handler for errors.
///
/// `insert` and `remove` move every record after the one they are about. So take many
/// records out with one `set` of those that stay, and put many in in the same way.
///
/// Copies refer to the same records. These live as long as a copy, a signal, a Table or
/// a List needs them, so these go on to show them when the last copy is gone. A record
/// that is replaced or removed is destroyed at once, but a row of a List has a copy of
/// its own, which goes with the row.
///
/// T can be of any type that can be moved and assigned; `get`, `all`, `selected` and
/// `update` need a copy.
template <class T>
class records {
    static_assert(detail::record<T>, "a record can be moved and assigned, and is no bool");

public:
    using value_type = T;

    /// A copy of the record with this key, or nothing if there is none. On another
    /// thread than that of the application it is an error, and nothing.
    ///
    /// In a function that computes a signal it is an error, as that would not follow the
    /// record: `selected` gives a signal of it. So is `all`, for which there is `map`.
    std::optional<T> get(const detail::listed_text& key,
        std::source_location where = std::source_location::current()) const
        requires std::copy_constructible<T>
    {
        const detail::call from{"records", "get", where};
        detail::reads(handle_->app, handle_->id, no_input);
        if (handle_->id != 0 && nva_signal_refresh(handle_->id) == NVA_ERROR_THREAD) {
            detail::report(NVA_ERROR_THREAD, from);
            return std::nullopt;
        }
        const auto place = find(key, from);
        if (!place)
            return std::nullopt;
        // Nothing changes while a constructor of the application runs.
        const detail::computing now(handle_->app);
        return list().all()[*place];
    }

    /// A copy of all records, in their order. On another thread than that of the
    /// application it is an error, and none.
    std::vector<T> all(std::source_location where = std::source_location::current()) const
        requires std::copy_constructible<T>
    {
        const detail::call from{"records", "all", where};
        detail::reads(handle_->app, handle_->id, no_input);
        if (handle_->id != 0 && nva_signal_refresh(handle_->id) == NVA_ERROR_THREAD) {
            detail::report(NVA_ERROR_THREAD, from);
            return {};
        }
        // Nothing changes while a constructor of the application runs.
        const detail::computing now(handle_->app);
        return list().all();
    }

    /// A signal whose value is `function` of all records, in their order. It is
    /// computed again after every change of one of them:
    ///
    ///     auto open = tasks.map([](const std::vector<task>& all) {
    ///         return std::ranges::count(all, false, &task::is_done);
    ///     });
    template <class F>
        requires detail::callable<std::decay_t<F>, const std::vector<T>&>
    [[nodiscard]] auto map(
        F&& function, std::source_location where = std::source_location::current()) const
    {
        using U = detail::stored_t<decltype(
            std::declval<std::decay_t<F>&>()(std::declval<const std::vector<T>&>()))>;
        auto compute = [items = handle_->items, f = std::decay_t<F>(std::forward<F>(function))](
                           bool& is_null) mutable -> std::shared_ptr<const U> {
            return detail::keep<U>(f(items->list.all()), is_null);
        };
        return detail::derive<U>(
            handle_->app, {handle_->id, 0}, std::move(compute), {"records", "map", where});
    }

    /// A signal of the records with these keys, such as those that are selected in a
    /// Table. They are in the order of the records, and a key that no record has, as that
    /// of one that was removed, is left out. The signal follows both, and copies only
    /// these records:
    ///
    ///     auto title = tasks.selected(chosen).map([](const std::vector<task>& found) {
    ///         return found.empty() ? std::string("Nothing is selected") : found.front().title;
    ///     });
    ///
    /// Records are not compared, so it counts as changed with every change of a record,
    /// unless none is selected.
    [[nodiscard]] signal<std::vector<T>> selected(const signal<std::vector<std::string>>& keys,
        std::source_location where = std::source_location::current()) const
        requires std::copy_constructible<T>
    {
        using found = std::vector<T>;
        auto compute = [items = handle_->items, chosen = keys.handle_->value](
                           bool&) -> std::shared_ptr<const found> {
            const std::shared_ptr<const std::vector<std::string>> wanted = chosen->value;
            if (wanted == nullptr)
                return nullptr;
            std::vector<std::size_t> places;
            for (const std::string& key : *wanted)
                if (const auto place = items->list.find(key))
                    places.push_back(*place);
            std::ranges::sort(places);
            const auto twice = std::ranges::unique(places);
            places.erase(twice.begin(), twice.end());
            found copies;
            copies.reserve(places.size());
            for (const std::size_t place : places)
                copies.push_back(items->list.all()[place]);
            return std::make_shared<const found>(std::move(copies));
        };
        return detail::derive<found>(handle_->app, {handle_->id, keys.handle_->id},
            std::move(compute), {"records", "selected", where},
            [](const found& a, const found& b) { return a.empty() && b.empty(); });
    }

    /// Puts a record in the place of the one with the same key, or after all others if
    /// there is none.
    void put(T record, std::source_location where = std::source_location::current()) const
    {
        const detail::call from{"records", "put", where};
        std::string key;
        if (!is_open(from) || !make_key(record, key, from))
            return;
        if (const auto place = list().find(key)) {
            const std::size_t to = place_of_changed(*place, record);
            replace(*place, to, std::move(record), from);
        } else {
            const std::size_t to = place_of_new(record);
            add(to, std::move(record), std::move(key), from);
        }
    }

    /// Puts another record in, so that it is at `index` afterwards, counted from 0.
    ///
    /// An error, which changes nothing, if there is one with the same key, if `index`
    /// is past the end, or if the records are kept sorted.
    void insert(std::size_t index, T record,
        std::source_location where = std::source_location::current()) const
    {
        const detail::call from{"records", "insert", where};
        std::string key;
        if (!is_open(from) || is_kept(from) || !make_key(record, key, from))
            return;
        const std::size_t count = list().size();
        if (list().find(key))
            complain(from, equal_keys(key));
        else if (index > count)
            complain(from,
                "there is no record " + std::to_string(index) + ", counted from 0, among "
                    + std::to_string(count));
        else
            add(index, std::move(record), std::move(key), from);
    }

    /// Changes the record with this key: `change` gets a copy by reference, which then
    /// takes its place, and returns nothing: `[](file& f) { f.size = 12; }`. Returns
    /// whether there was one; `change` does not run if not. Does nothing either if
    /// `change` itself removes it.
    ///
    /// The key has to stay the same. Another one is an error, which changes nothing. So
    /// is a record that was replaced meanwhile, as by an `update` of the same one within
    /// `change`: the copy would take that change away.
    template <class F>
        requires detail::handler_of<F, T&> && (!detail::callable<std::decay_t<F>, T>)
        && std::copy_constructible<T>
    bool update(const detail::listed_text& key, F&& change,
        std::source_location where = std::source_location::current()) const
    {
        const detail::call from{"records", "update", where};
        if (!is_open(from))
            return false;
        const auto found = find(key, from);
        if (!found)
            return false;
        // Copies, as `change` may take the record away.
        const std::string old_key = list().key(*found);
        T record = copy(*found);
        bool is_replaced = false;
        {
            const updating frame(*handle_->items, old_key);
            change(record);
            is_replaced = frame.is_replaced();
        }
        std::string new_key;
        if (!make_key(record, new_key, from, old_key))
            return true;
        const auto place = list().find(old_key);
        if (!place)
            return true;
        if (is_replaced)
            complain(from,
                "the record " + detail::quoted(old_key)
                    + " was replaced while `update` changed a copy of it: make all of the "
                      "change in one `update`");
        else {
            const std::size_t to = place_of_changed(*place, record);
            replace(*place, to, std::move(record), from);
        }
        return true;
    }

    /// Takes the record with this key out, and returns whether there was one.
    bool remove(const detail::listed_text& key,
        std::source_location where = std::source_location::current()) const
    {
        const detail::call from{"records", "remove", where};
        if (!is_open(from))
            return false;
        const auto place = find(key, from);
        if (!place)
            return false;
        if (announce(from)) {
            const std::string removed = list().key(*place);
            // It goes at the end, when all is as it will be.
            [[maybe_unused]] const T old = list().take(*place);
            handle_->items->has_replaced(removed);
            tell(from);
        }
        return true;
    }

    /// Sorts the records by what `by` returns for each, from the smallest on, or by the
    /// member that it points to. With two parameters, `by` says whether the first of two
    /// records comes before the second:
    ///
    ///     files.sort_by(&file::name);
    ///     files.sort_by([](const file& a, const file& b) { return a.size > b.size; });
    ///
    /// Those that are equal keep their order, as in `std::stable_sort`, whose rules for
    /// an order hold here too. Records that come later are not sorted in: `keep_sorted`
    /// does that. For records that it keeps sorted this is an error.
    template <class F>
        requires detail::order_of<F, T> || detail::sort_key_of<F, T>
    void sort_by(F by, std::source_location where = std::source_location::current()) const
    {
        const detail::call from{"records", "sort_by", where};
        if (!is_open(from) || is_kept(from))
            return;
        const std::vector<T>& all = list().all();
        std::vector<std::size_t> places(all.size());
        std::iota(places.begin(), places.end(), std::size_t{0});
        {
            const detail::computing now(handle_->app);
            std::stable_sort(places.begin(), places.end(), [&](std::size_t a, std::size_t b) {
                if constexpr (detail::order_of<F, T>)
                    return static_cast<bool>(std::invoke(by, all[a], all[b]));
                else
                    return static_cast<bool>(std::invoke(by, all[a]) < std::invoke(by, all[b]));
            });
        }
        if (std::is_sorted(places.begin(), places.end()) || !announce(from))
            return;
        list().reorder(places);
        tell(from);
    }

    /// Has a click on the header of `column` sort the records by `by`, which is as for
    /// `sort_by`, and keeps them sorted. Call it once for each column:
    ///
    ///     files.keep_sorted(by_name, &file::name);
    ///     files.keep_sorted(by_size, &file::size);
    ///
    /// The first column named sorts at the start. A click on another one sorts by that,
    /// a second click on the same one reverses the order, and the arrow of the column
    /// shows it. The `on_click` of the column runs after that. Records that are equal
    /// keep their order, also when it is reversed.
    ///
    /// A record that `put`, `update` or `set` gives goes to its place; the selection
    /// stays with it. So `sort_by` and `insert` are errors from now on. A record that
    /// may stay where it is stays, at the cost of two comparisons; one that has to move
    /// costs a search and moves those between. `by` only computes, and may be called at
    /// any change. It is kept with the records, so it must not hold them itself: they
    /// would never be freed.
    ///
    /// The column may be that of any `table`, or of none yet; a click on it sorts these
    /// records. They have one order, and only the column that gave it has an arrow.
    /// Named again, a column has the new order. A column sorts one set of records, that
    /// which named it last. Without its column an order stays.
    template <class Column, class F>
        requires std::same_as<Column, table_column>
        && (detail::order_of<F, T> || detail::sort_key_of<F, T>)
    void keep_sorted(Column column, F by,
        std::source_location where = std::source_location::current()) const
    {
        const detail::call from{"records", "keep_sorted", where};
        const nva_node node = column.handle();
        if (!is_open(from) || node == 0)
            return;
        auto made = detail::make_order<T>(std::move(by));
        made.column = node;
        const auto& kept = handle_->items->kept;
        if (!kept || kept->column == node) {
            detail::kept_order<T> now = made;
            now.is_reversed = kept && kept->is_reversed;
            if (!sort_from(std::move(now), from))
                return;
        } else if (!detail::check(nva_table_column_set_sort(node, NVA_SORT_ORDER_NONE), from)) {
            return;
        }
        const auto click = detail::column_click_of(node, from);
        if (!click)
            return;
        auto clicked = [self = *this, made = std::move(made), from] {
            if (!self.is_open(from))
                return;
            detail::kept_order<T> now = made;
            const auto& before = self.handle_->items->kept;
            now.is_reversed = before && before->column == now.column && !before->is_reversed;
            self.sort_from(std::move(now), from);
        };
        using kept_click = detail::kept<decltype(clicked)>;
        click->sort = std::shared_ptr<void>(
            new kept_click{from, std::move(clicked)}, &detail::release<kept_click>);
        click->run_sort = &detail::run_clicked<kept_click>;
        click->sorts = handle_->id;
    }

    /// Replaces all records by those of a range, such as a `std::vector`. Two with the
    /// same key are an error, which changes nothing.
    ///
    /// A Table and a List keep their position by number, and a Table shows those as
    /// selected whose key is selected.
    template <std::ranges::input_range R>
        requires std::constructible_from<T, std::ranges::range_reference_t<R>>
        || std::constructible_from<T, std::ranges::range_rvalue_reference_t<R>>
    void set(R&& all, std::source_location where = std::source_location::current()) const
    {
        set_all(detail::list_of<T>(std::forward<R>(all)), {"records", "set", where});
    }

    void set(std::initializer_list<T> all,
        std::source_location where = std::source_location::current()) const
    {
        set_all(std::vector<T>(all), {"records", "set", where});
    }

    /// The signal in the library that tells of a change, for tools and tests that work
    /// below this API. 0 if it could not be made, which is an error of its own.
    nva_signal handle() const noexcept { return handle_->id; }

    /// For the binding itself: shows them in a Table.
    template <class F>
    void show_in(nva_node table, F&& row, const detail::call& from) const
    {
        using rows = detail::rows<T, std::decay_t<F>>;
        give<rows>(table, std::forward<F>(row), from, [](nva_node node, std::size_t count,
                                                          rows* made) {
            return nva_table_set_records(node, count, &detail::cells_of_rows<rows>,
                &detail::keys_of_rows<rows>, &detail::find_rows<rows>, made,
                &detail::release<rows>);
        });
    }

    /// For the binding itself: shows them in a List.
    template <class F>
    void build_in(nva_node list, F&& row, const detail::call& from) const
    {
        using rows = detail::list_rows<T, std::decay_t<F>>;
        give<rows>(list, std::forward<F>(row), from, [](nva_node node, std::size_t count,
                                                         rows* made) {
            return nva_list_set_records(node, count, &detail::row_of_list<rows>,
                &detail::keys_of_rows<rows>, &detail::find_rows<rows>, made,
                &detail::release<rows>);
        });
    }

private:
    friend class detail::ui_base;

    /// `all` is empty if the signal could not be made.
    records(nva_app app, nva_signal id, std::unique_ptr<detail::key_maker<T>> key, std::vector<T> all,
        const detail::call& from)
        : handle_(std::make_shared<const detail::records_handle<T>>(app, id, std::move(key)))
    {
        detail::record_list<T> made;
        if (fill(made, std::move(all), from))
            std::swap(list(), made);
    }

    /// While the function of `update` runs. It goes with its call, also after an exception.
    class updating {
    public:
        updating(detail::record_items<T>& items, std::string_view key)
            : items_(items), frame_{key, false, items.updating}
        {
            items.updating = &frame_;
        }
        updating(const updating&) = delete;
        updating& operator=(const updating&) = delete;
        ~updating() { items_.updating = frame_.outer; }
        bool is_replaced() const noexcept { return frame_.is_replaced; }

    private:
        detail::record_items<T>& items_;
        detail::update_frame frame_;
    };

    static constexpr const char* no_input
        = "these records are read but are no input: name what `selected` or `map` makes of "
          "them with `combine`";

    detail::record_list<T>& list() const noexcept { return handle_->items->list; }

    void complain(const detail::call& from, const std::string& message) const
    {
        detail::complain(handle_->app, from, message.c_str());
    }

    static std::string equal_keys(const std::string& key)
    {
        return "two records have the key " + detail::quoted(key);
    }

    /// Gives a Table or a List these records, with `set` of the library.
    template <class Rows, class F, class Set>
    void give(nva_node node, F&& row, const detail::call& from, Set set) const
    {
        if (node == 0 || handle_->id == 0)
            return;
        // Before anything of the records is looked at: another thread may be changing
        // them, and the library only asks for the thread of the node.
        if (!detail::check(nva_signal_refresh(handle_->id), from))
            return;
        auto& shown = handle_->items->shown;
        shown.reserve(shown.size() + 1);
        auto* const made
            = new Rows(node, handle_->app, from, std::forward<F>(row), handle_->items);
        const std::size_t count = list().size();
        // The library releases it also if it refuses the call.
        if (detail::check(set(node, count, made), from))
            shown.push_back(made);
    }

    /// Whether they can be changed here: on this thread, and not by a function that only
    /// computes.
    bool is_open(const detail::call& from) const
    {
        if (handle_->id == 0 || !detail::check(nva_signal_refresh(handle_->id), from))
            return false;
        return !detail::computing::refuses(handle_->app, from);
    }

    std::optional<std::size_t> find(const detail::listed_text& key, const detail::call& from) const
    {
        const auto& text = key.text;
        if (text.start == nullptr && text.size != 0) {
            detail::complain(handle_->app, from, detail::null_text);
            return std::nullopt;
        }
        return list().find(text.size == NVA_STRLEN ? std::string_view(text.start)
                                                   : std::string_view(text.start, text.size));
    }

    T copy(std::size_t place) const
    {
        const detail::computing now(handle_->app);
        return list().all()[place];
    }

    /// False if there is no key that a record can have, or another one than `expected`.
    bool make_key(const T& record, std::string& key, const detail::call& from,
        std::optional<std::string_view> expected = std::nullopt) const
    {
        bool is_text = false;
        {
            const detail::computing now(handle_->app);
            is_text = handle_->key->make(record, key);
        }
        if (!is_text)
            complain(from, std::string("the key of a record: ") + detail::null_text);
        else if (!detail::is_utf8(key))
            complain(from, "the key of a record has to be UTF-8, not " + detail::escaped(key));
        else if (expected && key != *expected)
            complain(from,
                "the key of a record cannot change from " + detail::quoted(*expected) + " to "
                    + detail::quoted(key) + ", put another record in");
        else if (key.empty())
            complain(from, "the key of a record cannot be empty");
        else
            return true;
        return false;
    }

    bool fill(detail::record_list<T>& to, std::vector<T> all, const detail::call& from) const
    {
        if (!check_number(all.size(), from))
            return false;
        to.reserve(all.size());
        for (T& record : all) {
            std::string key;
            if (!make_key(record, key, from))
                return false;
            // The key stays if it is there already.
            if (!to.add(to.size(), std::move(record), std::move(key))) {
                complain(from, equal_keys(key));
                return false;
            }
        }
        return true;
    }

    bool check_number(std::size_t count, const detail::call& from) const
    {
        if (count <= detail::most_records)
            return true;
        complain(from,
            "a Table or List takes at most " + std::to_string(detail::most_records) + " records, not "
                + std::to_string(count));
        return false;
    }

    void set_all(std::vector<T> all, const detail::call& from) const
    {
        detail::record_list<T> made;
        if (!is_open(from) || !fill(made, std::move(all), from))
            return;
        if (const auto kept = handle_->items->kept) {
            const detail::computing now(handle_->app);
            made.reorder(kept->places(made.all(), kept->is_reversed));
        }
        if (!announce(from))
            return;
        // The old ones go at the end.
        std::swap(list(), made);
        handle_->items->has_replaced_all();
        tell(from);
    }

    void add(std::size_t place, T&& record, std::string&& key, const detail::call& from) const
    {
        if (!check_number(list().size() + 1, from))
            return;
        list().make_room();
        if (!announce(from))
            return;
        list().add(place, std::move(record), std::move(key));
        tell(from);
    }

    /// Puts the record where the one at `place` is, or at `to`.
    void replace(std::size_t place, std::size_t to, T&& record, const detail::call& from) const
    {
        if (!announce(from))
            return;
        // It goes at the end, when all is as it will be.
        [[maybe_unused]] const T old = list().replace(place, std::move(record));
        if (to != place)
            list().move(place, to);
        handle_->items->has_replaced(list().key(to));
        tell(from, to == place ? std::optional<std::size_t>(place) : std::nullopt);
    }

    std::size_t place_of_new(const T& record) const
    {
        // A copy, as for all calls of the function of an order.
        const auto kept = handle_->items->kept;
        if (!kept)
            return list().size();
        const detail::computing now(handle_->app);
        return kept->place_of_new(list().all(), record);
    }

    std::size_t place_of_changed(std::size_t place, const T& record) const
    {
        const auto kept = handle_->items->kept;
        if (!kept)
            return place;
        const detail::computing now(handle_->app);
        return kept->place_of_changed(list().all(), place, record);
    }

    /// Sorts by `made` from now on, and has the arrow on its column. False if it could
    /// not.
    bool sort_from(detail::kept_order<T> made, const detail::call& from) const
    {
        std::vector<std::size_t> places;
        {
            const detail::computing now(handle_->app);
            places = made.places(list().all(), made.is_reversed);
        }
        const nva_node column = made.column;
        // Before anything changes, as the column may be gone.
        if (!detail::check(nva_table_column_set_sort(column,
                               made.is_reversed ? NVA_SORT_ORDER_DESCENDING
                                                : NVA_SORT_ORDER_ASCENDING),
                from)
            || !announce(from))
            return false;
        auto& kept = handle_->items->kept;
        const nva_node old = kept ? kept->column : 0;
        kept = std::move(made);
        if (!std::is_sorted(places.begin(), places.end()))
            list().reorder(places);
        tell(from);
        if (old != 0 && old != column) {
            const auto found = detail::columns().find(old);
            if (found != detail::columns().end())
                if (const auto click = found->second.lock(); click && click->sorts == handle_->id)
                    // Fails if that column is gone, which is no matter.
                    static_cast<void>(nva_table_column_set_sort(old, NVA_SORT_ORDER_NONE));
        }
        return true;
    }

    /// Whether the records are kept sorted, which is an error for who gives an order.
    bool is_kept(const detail::call& from) const
    {
        if (!handle_->items->kept)
            return false;
        complain(from,
            "these records are kept sorted: put gives a record its place, and a click on a "
            "column sorts them");
        return true;
    }

    /// Says that they are about to change. False if they may not. The library runs nothing
    /// of the application in here or in the calls of `tell`, and asks in the next turn.
    bool announce(const detail::call& from) const
    {
        return detail::check(nva_source_changed(handle_->id), from);
    }

    /// Tells the Tables and Lists that the record at this place has another content, or
    /// without one that there are other records or that their order has changed.
    void tell(const detail::call& from, std::optional<std::size_t> place = std::nullopt) const
    {
        for (const detail::shown_in* const one : handle_->items->shown)
            detail::check(place ? nva_node_update_record(one->node, *place)
                                : nva_node_reset_records(one->node, list().size()),
                from);
    }

    std::shared_ptr<const detail::records_handle<T>> handle_;
};

} // namespace nativane

#endif
