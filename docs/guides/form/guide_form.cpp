// The program of the guide "A form": signing up for a course.

#include <nativane.hpp>

#include <string>

namespace {

using text_state = nativane::state<std::string>;

bool is_blank(const std::string& text)
{
    return text.find_first_not_of(" \t") == std::string::npos;
}

std::string trimmed(const std::string& text)
{
    if (is_blank(text))
        return "";
    const auto start = text.find_first_not_of(" \t");
    return text.substr(start, text.find_last_not_of(" \t") - start + 1);
}

// snippet: rows
// A label and its field: one row of the grid.
void add_row(nativane::ui ui, nativane::grid form, const char* label, nativane::child field)
{
    form.child(ui.label().text(label)).child(field);
}

// A row below a field that says what is missing there.
// Returns what a screen reader is to read with the field: the same line, while
// it is shown.
nativane::signal<std::string> add_hint(nativane::ui ui, nativane::grid form, const char* id,
    const char* text, nativane::signal<bool> is_missing)
{
    auto hint = ui.label().id(id).text(text).column_span(2);
    form.child(hint.visible(is_missing));
    return is_missing.map([text](bool missing) { return std::string(missing ? text : ""); });
}
// end: rows

// snippet: text-field
nativane::text_input text_field(
    nativane::ui ui, const char* id, const char* label, text_state value)
{
    return ui.text_input()
        .id(id)
        .accessible_label(label)
        .grow(1)
        .value(value)
        .on_change([=](const std::string& text) { value.set(text); });
}
// end: text-field

void build(nativane::ui ui)
{
    // snippet: state
    auto name = ui.state("");
    auto email = ui.state("");
    auto course = ui.state("");
    // Whether the button was pressed. Before that, nothing is missing yet.
    auto is_sent = ui.state(false);
    auto result = ui.state("");
    // end: state

    // snippet: window
    auto form = ui.grid().columns(2).gap(8).align(nativane::align::center);
    auto column = ui.column().padding(16).gap(12).align(nativane::align::stretch);
    auto window = ui.window().id("main").title("Sign up").width(360);
    window.child(column.child(form));
    // end: window

    // snippet: fields
    auto name_field = text_field(ui, "name", "Name", name).focus();
    auto email_field = text_field(ui, "email", "Email", email);
    auto course_field = ui.select()
                            .id("course")
                            .accessible_label("Course")
                            .options({"Cooking", "Drawing", "Gardening"})
                            .grow(1)
                            .value(course)
                            .on_change([=](const std::string& chosen) { course.set(chosen); });
    // end: fields

    // snippet: missing
    auto no_name = is_sent.combine(
        name, [](bool sent, const std::string& text) { return sent && is_blank(text); });
    auto no_email = is_sent.combine(email, [](bool sent, const std::string& text) {
        return sent && text.find('@') == std::string::npos;
    });
    auto no_course = is_sent.combine(
        course, [](bool sent, const std::string& text) { return sent && text.empty(); });

    add_row(ui, form, "Name", name_field);
    name_field.accessible_description(
        add_hint(ui, form, "name-hint", "Enter your name.", no_name));
    add_row(ui, form, "Email", email_field);
    email_field.accessible_description(
        add_hint(ui, form, "email-hint", "Enter an email address.", no_email));
    add_row(ui, form, "Course", course_field);
    course_field.accessible_description(
        add_hint(ui, form, "course-hint", "Choose a course.", no_course));
    // end: missing

    // snippet: send
    auto send = [=] {
        is_sent.set(true);
        result.set("");
        if (is_blank(name.get()))
            name_field.focus();
        else if (email.get().find('@') == std::string::npos)
            email_field.focus();
        else if (course.get().empty())
            course_field.focus();
        else
            result.set("Thank you, " + trimmed(name.get()) + ". Your course: " + course.get()
                + ".");
    };
    auto button = ui.button()
                      .id("send")
                      .text("Sign up")
                      .primary(true)
                      .align_self(nativane::align_self::end)
                      .on_click(send);
    column.child(button).child(ui.label().id("result").text(result));
    // end: send
}

} // namespace

// snippet: main
int main()
{
    return nativane::app("dev.nativane.GuideForm").run(build);
}
// end: main
