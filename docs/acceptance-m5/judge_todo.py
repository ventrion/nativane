"""Judges the application of task-todo.md: `judge_todo.py <language>`, started as judging.py
says."""

import os
import pathlib

from judging import (LANGUAGE, becomes, check, command, equal, no_issues, nodes, prop, run,
                     shown)


def installed():
    """Only the reference of the language, put there by the command."""
    skill = pathlib.Path(os.environ["TRIAL_PROJECT"]) / ".agents/skills/nativane"
    if not check("the skill is installed", (skill / ".installed.json").is_file(), "installed",
                 "nothing"):
        return
    there = sorted(path.name for path in (skill / "reference").glob("*.md"))
    equal("only its language", there, sorted([f"{LANGUAGE}.md", f"own-control-{LANGUAGE}.md"]))


def count():
    return prop("count", "text")


def things():
    return sorted(i for i, node in nodes().items() if i.startswith("done-") and node["visible"])


def judge():
    installed()
    no_issues()
    equal("the title", prop("main", "title"), "To do")
    for identifier in ("new", "add", "filter", "count"):
        check(f"`{identifier}` is there", identifier in nodes(), "a node", "none")
    becomes("nothing is open at first", count, "0 open")

    command("set-value", "new", "--", "Buy milk")
    command("click", "add")
    becomes("Add adds a thing", things, ["done-1"])
    equal("the checkbox carries its text", prop("done-1", "text"), "Buy milk")
    check("it has a button to remove it", shown("remove-1"), "remove-1", "none")
    equal("the field is empty again", prop("new", "value", ""), "")
    becomes("one is open", count, "1 open")

    command("set-value", "new", "--", "Water plants")
    command("submit", "new")
    becomes("Enter adds a thing", things, ["done-1", "done-2"])
    becomes("two are open", count, "2 open")

    command("set-value", "new", "--", "")
    command("click", "add")
    command("submit", "new")
    becomes("an empty field adds nothing", things, ["done-1", "done-2"])

    command("toggle", "done-1")
    becomes("a thing is done", count, "1 open")
    for choice, expected in (("Open", ["done-2"]), ("Done", ["done-1"]),
                             ("All", ["done-1", "done-2"])):
        code, _, err = command("set-value", "filter", "--", choice)
        becomes(f"the choice {choice} shows the right ones", things, expected)
        check(f"the choice {choice} is taken", code == 0, "no refusal", err[-300:])
    command("set-value", "filter", "--", "Open")
    command("toggle", "done-2")
    becomes("a thing that is done leaves the open ones", things, [])
    becomes("none is open", count, "0 open")
    command("set-value", "filter", "--", "All")

    command("click", "remove-1")
    becomes("Remove removes", things, ["done-2"])
    command("set-value", "new", "--", "Call")
    command("click", "add")
    becomes("an id is not used again", things, ["done-2", "done-3"])
    becomes("the count follows", count, "1 open")
    command("toggle", "done-2")
    becomes("a thing is open again", count, "2 open")
    no_issues()


run(judge)
