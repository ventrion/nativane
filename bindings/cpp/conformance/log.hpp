// What the handlers have been told, for the suite to see: the text of a label
// that is not visible.
#ifndef LOG_HPP
#define LOG_HPP

#include <nativane.hpp>

#include <sstream>
#include <string>
#include <vector>

class event_log {
public:
    explicit event_log(nativane::ui ui) : ui_(ui), lines_(ui.state("")) {}

    /// It has to be somewhere in a window.
    nativane::label label() const
    {
        return ui_.label().id("log").visible(false).text(lines_);
    }

    /// Says that the handler of `event` at the node `id` runs.
    void event(const std::string& id, const std::string& event) const
    {
        write(id + "." + event);
    }

    void event(const std::string& id, const std::string& event, const std::string& value) const
    {
        write(id + "." + event + ": " + value);
    }

    void event(const std::string& id, const std::string& event, double value) const
    {
        // As the other languages write it: a whole number without a point.
        std::ostringstream number;
        number << value;
        write(id + "." + event + ": " + number.str());
    }

    void event(const std::string& id, const std::string& event, bool value) const
    {
        write(id + "." + event + ": " + (value ? "true" : "false"));
    }

    void event(const std::string& id, const std::string& event,
        const std::vector<std::string>& value) const
    {
        std::string all;
        for (const std::string& one : value)
            all += (all.empty() ? "" : " ") + one;
        write(id + "." + event + ": " + all);
    }

    /// Without it, a text in quotes would become a bool.
    void event(const std::string&, const std::string&, const char*) const = delete;

private:
    void write(const std::string& line) const
    {
        lines_.update([&](std::string& all) { all += line + "\n"; });
    }

    nativane::ui ui_;
    nativane::state<std::string> lines_;
};

#endif
