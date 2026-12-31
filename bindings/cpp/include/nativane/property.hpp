// What a property can be given: a value or a signal.
// Part of nativane.hpp, which has the documentation.
#ifndef NATIVANE_PROPERTY_HPP
#define NATIVANE_PROPERTY_HPP

#include <cstddef>
#include <cstdint>
#include <initializer_list>
#include <memory>
#include <ranges>
#include <string>
#include <string_view>
#include <type_traits>
#include <vector>

#include "signal.hpp"

namespace nativane {

namespace detail {

/// Any type of number, but no truth value and no character.
template <class V>
concept number = std::is_arithmetic_v<V> && !std::is_same_v<V, bool> && !std::is_same_v<V, char>
    && !std::is_same_v<V, signed char> && !std::is_same_v<V, unsigned char>
    && !std::is_same_v<V, wchar_t> && !std::is_same_v<V, char8_t> && !std::is_same_v<V, char16_t>
    && !std::is_same_v<V, char32_t>;

} // namespace detail

/// A width or height: a number of logical pixels, or `length::auto_`.
class length {
public:
    /// The layout decides. (`auto` is a keyword.)
    static const length auto_;

    template <detail::number N>
    constexpr length(N pixels) noexcept // NOLINT: a number stands for a length
        : value_(static_cast<double>(pixels))
    {
    }

    friend constexpr bool operator==(const length&, const length&) noexcept = default;

private:
    friend struct detail_access;
    struct automatic {};
    constexpr explicit length(automatic) noexcept : value_(NVA_AUTO) {}

    double value_;
};

inline constexpr length length::auto_{length::automatic{}};

/// A distance for each side, in logical pixels. A number stands for insets that
/// are equal on all sides.
struct insets {
    double top = 0;
    double right = 0;
    double bottom = 0;
    double left = 0;

    friend constexpr bool operator==(const insets&, const insets&) noexcept = default;
};

/// For the binding itself.
struct detail_access {
    static constexpr double pixels(const length& value) noexcept { return value.value_; }
};

namespace detail {

using bind_fn = nva_status (*)(
    nva_node, const nva_signal*, std::size_t, nva_value_fn, void*, nva_release_fn);

/// How the values of a property of type T go to the library: `accepts` says which
/// types stand for one, `from` makes a `raw` of them, `set` hands it to the
/// function for the property, and `pass` to that for a bound property.
template <class T>
struct transfer;

template <>
struct transfer<bool> {
    template <class V>
    static constexpr bool accepts = std::is_same_v<V, bool>;
    using raw = bool;
    using set_fn = nva_status (*)(nva_node, nva_bool);

    static bool from(bool value) noexcept { return value; }
    static nva_status set(set_fn to, nva_node node, bool value) { return to(node, value ? 1 : 0); }
    static nva_status pass(nva_value out, bool value) { return nva_value_set_bool(out, value ? 1 : 0); }
};

template <>
struct transfer<double> {
    template <class V>
    static constexpr bool accepts = number<V>;
    using raw = double;
    using set_fn = nva_status (*)(nva_node, double);

    template <number N>
    static double from(N value) noexcept
    {
        return static_cast<double>(value);
    }
    static nva_status set(set_fn to, nva_node node, double value) { return to(node, value); }
    static nva_status pass(nva_value out, double value) { return nva_value_set_f64(out, value); }
};

template <>
struct transfer<std::string> {
    template <class V>
    static constexpr bool accepts
        = std::is_convertible_v<const V&, std::string_view> && !std::is_null_pointer_v<V>;
    /// The library copies the text, so it is only looked at.
    struct raw {
        const char* start = nullptr;
        std::size_t size = 0;
    };
    using set_fn = nva_status (*)(nva_node, const char*, std::size_t);

    template <class V>
    static raw from(const V& value)
    {
        if constexpr (std::is_convertible_v<const V&, const char*>) {
            // The library finds the end, and refuses a null pointer.
            return {value, NVA_STRLEN};
        } else {
            const std::string_view text = value;
            return {text.data(), text.size()};
        }
    }
    static nva_status set(set_fn to, nva_node node, raw value)
    {
        return to(node, value.start, value.size);
    }
    static nva_status pass(nva_value out, raw value)
    {
        return nva_value_set_string(out, value.start, value.size);
    }
};

/// A text in a list such as {"A4", "Letter"}: what stands for one text. A list of
/// these, and not of `std::string_view`, lets the library refuse a null pointer,
/// and makes two texts of two pointers in braces.
struct listed_text {
    template <class V>
        requires transfer<std::string>::accepts<V>
    listed_text(const V& value) : text(transfer<std::string>::from(value)) // NOLINT: stands for one
    {
    }

    transfer<std::string>::raw text;
};

template <>
struct transfer<length> {
    template <class V>
    static constexpr bool accepts = std::is_same_v<V, length> || number<V>;
    using raw = double;
    using set_fn = nva_status (*)(nva_node, double);

    static double from(length value) noexcept { return detail_access::pixels(value); }
    static nva_status set(set_fn to, nva_node node, double value) { return to(node, value); }
    static nva_status pass(nva_value out, double value) { return nva_value_set_length(out, value); }
};

template <>
struct transfer<insets> {
    template <class V>
    static constexpr bool accepts = std::is_same_v<V, insets> || number<V>;
    using raw = insets;
    using set_fn = nva_status (*)(nva_node, double, double, double, double);

    static insets from(const insets& value) noexcept { return value; }
    template <number N>
    static insets from(N value) noexcept
    {
        const auto all = static_cast<double>(value);
        return {all, all, all, all};
    }
    static nva_status set(set_fn to, nva_node node, const insets& v)
    {
        return to(node, v.top, v.right, v.bottom, v.left);
    }
    static nva_status pass(nva_value out, const insets& v)
    {
        return nva_value_set_insets(out, v.top, v.right, v.bottom, v.left);
    }
};

/// What can be an element of a list of texts. A text that the range makes anew
/// would be gone before it is read, so it is none.
template <class R>
concept text_element = transfer<std::string>::accepts<std::remove_cvref_t<R>>
    && (std::is_lvalue_reference_v<R> || std::is_same_v<std::remove_cvref_t<R>, std::string_view>
        || std::is_convertible_v<R, const char*>);

template <class V>
concept text_range
    = std::ranges::forward_range<const V&> && text_element<std::ranges::range_reference_t<const V&>>;

template <>
struct transfer<std::vector<std::string>> {
    template <class V>
    static constexpr bool accepts = text_range<V>;
    /// The library copies the texts too, but wants them one after the other.
    struct raw {
        std::vector<const char*> starts;
        std::vector<std::size_t> sizes;
    };
    using set_fn = nva_status (*)(nva_node, const char* const*, const std::size_t*, std::size_t);

    template <text_range V>
    static raw from(const V& texts)
    {
        raw list;
        for (auto&& each : texts)
            add(list, transfer<std::string>::from(each));
        return list;
    }
    static raw from(std::initializer_list<listed_text> texts)
    {
        raw list;
        for (const listed_text& each : texts)
            add(list, each.text);
        return list;
    }
    static void add(raw& list, transfer<std::string>::raw text)
    {
        list.starts.push_back(text.start);
        list.sizes.push_back(text.size);
    }
    static nva_status set(set_fn to, nva_node node, const raw& list)
    {
        return to(node, list.starts.data(), list.sizes.data(), list.starts.size());
    }
    static nva_status pass(nva_value out, const raw& list)
    {
        return nva_value_set_strings(out, list.starts.data(), list.sizes.data(), list.starts.size());
    }
};

/// What holds bytes one after the other: a `std::vector` or an array of `std::byte`
/// or `unsigned char`. Not `char`, or the name of a file would be taken for one.
template <class V>
concept byte_range = std::ranges::contiguous_range<const V&> && std::ranges::sized_range<const V&>
    && (std::is_same_v<std::ranges::range_value_t<const V&>, std::byte>
        || std::is_same_v<std::ranges::range_value_t<const V&>, unsigned char>);

template <>
struct transfer<std::span<const std::byte>> {
    template <class V>
    static constexpr bool accepts = byte_range<V>;
    /// The library copies the bytes, so they are only looked at.
    using raw = std::span<const std::byte>;
    using set_fn = nva_status (*)(nva_node, const void*, std::size_t);

    template <byte_range V>
    static raw from(const V& value)
    {
        return std::as_bytes(std::span(std::ranges::data(value), std::ranges::size(value)));
    }
    static nva_status set(set_fn to, nva_node node, raw value)
    {
        return to(node, value.data(), value.size());
    }
    static nva_status pass(nva_value out, raw value)
    {
        return nva_value_set_bytes(out, value.data(), value.size());
    }
};

/// The enums have the numbers of the library.
template <class T>
    requires std::is_enum_v<T>
struct transfer<T> {
    template <class V>
    static constexpr bool accepts = std::is_same_v<V, T>;
    using raw = T;
    using set_fn = nva_status (*)(nva_node, std::int32_t);

    static T from(T value) noexcept { return value; }
    static nva_status set(set_fn to, nva_node node, T value)
    {
        return to(node, static_cast<std::int32_t>(value));
    }
    static nva_status pass(nva_value out, T value)
    {
        return nva_value_set_enum(out, static_cast<std::int32_t>(value));
    }
};

/// A type whose values a property of type T can have.
template <class V, class T>
concept value_for = transfer<T>::template accepts<V>;

/// What gives a bound property its value.
struct reader {
    std::shared_ptr<const void> cell;
    nva_status (*pass)(const void* cell, nva_value out) = nullptr;
};

template <class V, class T>
nva_status pass_value(const void* of, nva_value out)
{
    // Kept, as a conversion is code of the application.
    const std::shared_ptr<const V> value = static_cast<const cell<V>*>(of)->value;
    // Without a value the property stays as it is.
    return value == nullptr ? NVA_OK : transfer<T>::pass(out, transfer<T>::from(*value));
}

/// The same for the property of an extension, which has one of these types.
template <class V, class T>
bool read_value(const void* of, T& out)
{
    const std::shared_ptr<const V> value = static_cast<const cell<V>*>(of)->value;
    if (value == nullptr)
        return false;
    if constexpr (std::is_same_v<T, std::string>)
        out = std::string(std::string_view(*value));
    else if constexpr (std::is_same_v<T, bool> || std::is_same_v<T, double> || std::is_enum_v<T>)
        out = transfer<T>::from(*value);
    return true;
}

inline void bound_value(void* user_data, nva_value out) noexcept
{
    const auto& bound = *static_cast<const kept<reader>*>(user_data);
    guard(bound.from, [&] { check(bound.function.pass(bound.function.cell.get(), out), bound.from); });
}

} // namespace detail

/// What the method of a property takes, where T is the type of the property: a
/// value, or a signal of such values, which the property then follows.
///
/// | T             | Values                                                      |
/// |---------------|-------------------------------------------------------------|
/// | `std::string` | what converts to `std::string_view`, such as "text"; UTF-8  |
/// | `bool`        | `bool`, and nothing that only converts to it                |
/// | `double`      | any number                                                  |
/// | `length`      | `length`, or any number, in logical pixels                  |
/// | `insets`      | `insets`, or any number, for all four sides                 |
/// | `std::vector<std::string>` | a list such as {"A4", "Letter"}, or a range of  |
/// |               | texts that are there already, as in a `std::vector`, and    |
/// |               | that can be read while it is `const`, unlike a `filter`     |
/// | `std::span<const std::byte>` | what holds `std::byte` or `unsigned char` one |
/// |               | after the other, as a `std::vector` or an array; copied     |
/// | an enum       | its values                                                  |
///
/// It is made where a method is called, and is not to be kept.
template <class T>
class property {
    using transfer = detail::transfer<T>;

public:
    template <class V>
        requires detail::value_for<V, T>
    property(const V& value) : value_(transfer::from(value)) // NOLINT: stands for the property
    {
    }

    /// The texts of a list such as {"A4", "Letter"}.
    property(std::initializer_list<detail::listed_text> texts) // NOLINT: stands for the property
        requires std::is_same_v<T, std::vector<std::string>>
        : value_(transfer::from(texts))
    {
    }

    template <class V>
        requires detail::value_for<V, T>
    property(const signal<V>& follows) // NOLINT: stands for the property
        : signal_(follows.handle_->id),
          reader_{follows.handle_->value, &detail::pass_value<V, T>},
          read_(&detail::read_value<V, T>)
    {
    }

    /// For the binding itself, as is all that follows: what the handle of an extension
    /// takes out of it.
    bool is_followed() const { return reader_.pass != nullptr; }
    nva_signal signal() const { return signal_; }
    /// The present value of the signal. False if it has none.
    auto read() const
    {
        return [cell = reader_.cell, read = read_](T& out) { return read(cell.get(), out); };
    }
    /// False if the value is a null pointer in place of a text.
    bool is_text() const
    {
        if constexpr (std::is_same_v<T, std::string>)
            return value_.start != nullptr || value_.size == 0;
        else
            return true;
    }
    T value() const
    {
        if constexpr (!std::is_same_v<T, std::string>)
            return value_;
        else if (value_.size == NVA_STRLEN)
            return value_.start;
        else
            return std::string(value_.start == nullptr ? "" : value_.start, value_.size);
    }

    /// Gives it to a node.
    void apply(nva_node node, typename transfer::set_fn set, detail::bind_fn bind,
        const detail::call& from) const
    {
        if (node == 0)
            return;
        if (reader_.pass == nullptr) {
            detail::check(transfer::set(set, node, value_), from);
            return;
        }
        using kept = detail::kept<detail::reader>;
        // One that could not be made never changes, but may have a value.
        detail::check(bind(node, &signal_, signal_ == 0 ? 0 : 1, &detail::bound_value,
                          new kept{from, reader_}, &detail::release<kept>),
            from);
    }

private:
    typename transfer::raw value_{};
    nva_signal signal_ = 0;
    detail::reader reader_;
    bool (*read_)(const void* cell, T& out) = nullptr;
};

} // namespace nativane

#endif
