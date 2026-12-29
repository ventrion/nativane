"""Operates a finished application as a user and compares it with task.md: `judge.py
<language>`.

A record of how the applications of the fourth milestone were judged, not a test of this
repository. As the judge of the second milestone, it expects next to the folder of this
file a folder with the name of the language, in which the started application has put
its process id into `.pid` and what it prints into `output.txt`, and the script
`tools/app.sh`, which `app.sh <language> start|stop` starts and stops it. The variable
NATIVANE_JUDGE_APP, a command as a JSON list, takes the place of that script, so that
the applications can be started on other systems. The application saves and opens files
where the judge can read them: in a new folder, or in the one that NATIVANE_JUDGE_FILES
names, if the application cannot see that folder otherwise.

It asks the command `nativane`, which has to be on the path. It needs Python 3.11 or
later.

Each group of checks begins with a new start of the application, so that a fault is not
reported again by all that follows. The last line says how many checks passed, how many
failed and how many were not reached, because what they needed was not there.
"""

import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time

# How many checks a complete run makes.
TOTAL = 128
# Seconds that the whole run may take; what is left then is not reached.
LIMIT = 170

HERE = pathlib.Path(__file__).resolve().parent.parent
LANGUAGE = sys.argv[1]
APP = json.loads(os.environ.get("NATIVANE_JUDGE_APP", "null")) or [
    str(HERE / "tools/app.sh")
]
OWN_FILES = not os.environ.get("NATIVANE_JUDGE_FILES")
FILES = pathlib.Path(
    os.environ.get("NATIVANE_JUDGE_FILES") or tempfile.mkdtemp(prefix="seeds-")
)
DEADLINE = time.monotonic() + LIMIT

passed, failed = 0, []
group_name = ""


class Abort(Exception):
    """The rest of a group cannot be judged."""


class Unusable(Exception):
    """The application does not start at all, so nothing can be judged."""


started_once = False


def check(name, ok, expected="", got=""):
    global passed
    if time.monotonic() > DEADLINE:
        raise TimeoutError
    if ok:
        passed += 1
        print(f"ok    {name}")
    else:
        failed.append(f"{group_name}: {name}: expected {expected!r}, got {got!r}")
        print(f"WRONG {name}: expected {expected!r}, got {got!r}")
    return bool(ok)


def equal(name, got, expected):
    return check(name, got == expected, expected, got)


def command(*arguments):
    try:
        pid = (HERE / LANGUAGE / ".pid").read_text().strip()
    except OSError:
        pid = "0"
    done = subprocess.run(
        ["nativane", "--pid", pid, "--json", *arguments],
        capture_output=True,
        encoding="utf-8",
        errors="replace",
        timeout=60,
    )
    return done.returncode, done.stdout, done.stderr


def plain(text):
    """What a user reads alike is alike here."""
    return (
        text.replace("\u2026", "...").replace("\u2212", "-")
        if isinstance(text, str)
        else text
    )


class Tree:
    """The nodes of one moment: those of the windows and of context menus."""

    def __init__(self, roots):
        self.roots = roots
        self.nodes = []
        for root in roots:
            self.walk(root)
        self.ids = {}
        for node in self.nodes:
            if node.get("id"):
                self.ids.setdefault(node["id"], node)

    def walk(self, node):
        self.nodes.append(node)
        for child in node.get("children", []):
            self.walk(child)
        if node.get("context_menu"):
            self.walk(node["context_menu"])


def tree():
    code, out, _ = command("tree")
    if code:
        return None
    return Tree(json.loads(out)["roots"])


def running():
    return tree() is not None


def find(identifier):
    now = tree()
    return None if now is None else now.ids.get(identifier)


def node(identifier):
    found = find(identifier)
    if found is None:
        check(f"`{identifier}` is there", False, "a node with this id", "none")
        raise Abort
    return found


def prop(identifier, name, default=None):
    found = find(identifier)
    if found is None:
        return "(no such node)"
    return plain(found["properties"].get(name, default))


def text(identifier):
    return prop(identifier, "text", "")


def value(identifier):
    return prop(identifier, "value", "")


def shown(identifier):
    found = find(identifier)
    return found is not None and found["visible"]


def enabled(identifier):
    found = find(identifier)
    return found is not None and found["enabled"]


def title():
    return prop("main", "title", "")


def until(condition, limit=3.0):
    end = min(time.monotonic() + limit, DEADLINE)
    while True:
        if condition():
            return True
        if time.monotonic() > end:
            return False
        time.sleep(0.05)


def becomes(name, read, expected, limit=3.0):
    until(lambda: read() == expected, limit)
    return equal(name, read(), expected)


def click(identifier, *more):
    return command("click", identifier, *more)


def set_value(identifier, *values):
    return command("set-value", identifier, "--", *values)


def page(name):
    """Shows the page with this text on its tab."""
    tabs = node("tabs")
    for tab in tabs.get("children", []):
        if tab["properties"].get("text") == name:
            key = tab["properties"].get("key") or name
            if tabs["properties"].get("value", "") != key:
                set_value("tabs", key)
            return
    check(f"`tabs` has the page {name!r}", False, name, tabs.get("children"))
    raise Abort


def rows():
    """The rows of the table: key, texts, whether selected."""
    code, out, _ = command("node", "packets", "--rows", "0-99")
    if code:
        return []
    answer = json.loads(out)
    table = answer.get("node", answer)
    return [
        (row["key"], row["cells"], bool(row.get("selected")))
        for row in table.get("rows", {}).get("shown", [])
    ]


def names():
    return [cells[0] for _, cells, _ in rows()]


def chosen():
    return [cells[0] for _, cells, is_selected in rows() if is_selected]


def select(name):
    page("Packets")
    for key, cells, _ in rows():
        if cells[0] == name:
            set_value("packets", key)
            return
    check(f"the table has a row for {name!r}", False, name, names())
    raise Abort


def add(name, kind, seeds):
    page("Packets")
    set_value("name", name)
    set_value("kind", kind)
    set_value("seeds", seeds)
    click("add")


def three():
    """Basil is packet 1, apple mint 2, Carrot 3."""
    add("Basil", "Herb", "40")
    add("apple mint", "Herb", "7")
    add("Carrot", "Vegetable", "300")


def plan_of(*numbers):
    page("Plan")
    return [text(f"plan-{n}") if shown(f"plan-{n}") else None for n in numbers]


def plan_order():
    """The numbers of the packets on the page of the plan, from top to bottom."""
    page("Plan")
    now = tree()
    labels = [
        (n["window_frame"][1], int(n["id"][5:]))
        for n in now.nodes
        if n.get("id", "").startswith("plan-")
        and n["id"][5:].isdigit()
        and n["visible"]
        and n["window_frame"]
    ]
    return [number for _, number in sorted(labels)]


def messages():
    now = tree()
    return [] if now is None else [r for r in now.roots if r["kind"] == "Message"]


def asked():
    return until(lambda: len(messages()) == 1, 2)


def answer(button):
    click("discard", button)


def no_issues(name):
    code, out, _ = command("issues")
    check(name, code == 0, "no issues", out.strip()[:600])


def app(what):
    return subprocess.run(
        [*APP, LANGUAGE, what],
        capture_output=True,
        encoding="utf-8",
        errors="replace",
        timeout=600,
    )


printed = []


def keep_output():
    try:
        printed.append((HERE / LANGUAGE / "output.txt").read_text("utf-8", "replace"))
    except OSError:
        pass


def fresh():
    global started_once
    keep_output()
    started = app("start")
    if started.returncode or not running():
        said = (started.stdout + started.stderr).strip()[-1500:]
        check("the application starts", False, "it runs", said)
        if not started_once:
            raise Unusable
        raise Abort
    started_once = True


def menu_of(menu_text):
    now = tree()
    main = now.ids.get("main", {})
    for child in main.get("children", []):
        if child["kind"] == "Menu" and child["properties"].get("text") == menu_text:
            return [c for c in child["children"] if c["kind"] == "MenuItem"]
    return []


def items_are(name, items):
    found, expected = [], []
    for identifier, label, shortcut in items:
        properties = node(identifier)["properties"]
        keys = properties.get("shortcut", "").lower()
        found.append((plain(properties.get("text")), keys))
        expected.append((plain(label), shortcut.lower()))
    equal(name, found, expected)


# The groups. Each starts the application anew.


def at_the_start():
    equal("the title", title(), "Seed box")
    pages = [t["properties"].get("text") for t in node("tabs").get("children", [])]
    equal("the pages of `tabs`", pages, ["Packets", "Plan"])
    columns = [
        plain(node(f"col-{c}")["properties"].get("text"))
        for c in ("name", "kind", "seeds")
    ]
    equal("the headers", columns, ["Name", "Kind", "Seeds"])
    equal("the table is empty", node("packets").get("rows", {}).get("count"), 0)
    equal(
        "the name column shows its arrow", prop("col-name", "sort", "none"), "ascending"
    )
    equal(
        "`kind` offers three", prop("kind", "options"), ["Vegetable", "Herb", "Flower"]
    )
    equal("Vegetable is chosen", value("kind"), "Vegetable")
    equal("`add` says Add", text("add"), "Add")
    usable = [i for i in ("add", "test") if enabled(i)]
    equal("`add` and `test` cannot be used", usable, [])
    node("progress")
    equal(
        "`status` and `result` are empty, the bar at 0",
        (text("status"), text("result"), prop("progress", "value", 0)),
        ("", "", 0),
    )
    equal("the bar goes to 100", prop("progress", "maximum", 100), 100)
    equal(
        "the menu File",
        [n.get("id") for n in menu_of("File")],
        ["new", "open", "save", "quit"],
    )
    equal(
        "the menu Packet",
        [n.get("id") for n in menu_of("Packet")],
        ["menu-plan", "menu-remove"],
    )
    items_are(
        "the texts and shortcuts of File",
        [
            ("new", "New", "Ctrl+N"),
            ("open", "Open\u2026", "Ctrl+O"),
            ("save", "Save as\u2026", "Ctrl+S"),
        ],
    )
    equal("`quit` is the system's item", prop("quit", "role"), "quit")
    items_are(
        "the texts and shortcuts of Packet",
        [("menu-plan", "Add to plan", "Ctrl+P"), ("menu-remove", "Remove", "Delete")],
    )
    menu = node("packets").get("context_menu") or {}
    equal(
        "the table's context menu",
        [c.get("id") for c in menu.get("children", []) if c["kind"] == "MenuItem"],
        ["ctx-plan", "ctx-remove"],
    )
    needing = ["menu-plan", "menu-remove", "ctx-plan", "ctx-remove"]
    equal("they need a selection", [i for i in needing if enabled(i)], [])
    no_issues("no issues on Packets")
    page("Plan")
    equal(
        "`copy` and `paste`",
        (text("copy"), text("paste")),
        ("Copy plan", "Paste into notes"),
    )
    equal("`notes` is named", prop("notes", "accessible_label"), "Notes")
    check("`copy` needs a plan", not enabled("copy"), "disabled", "enabled")
    in_tabs = [n.get("id") for n in Tree([node("tabs")]).nodes]
    check("`status` is below both pages", "status" not in in_tabs, "outside", "inside")
    no_issues("no issues on Plan")


def the_form():
    page("Packets")

    def accepted(identifier, values):
        result = []
        for entered in values:
            set_value(identifier, entered)
            if enabled("add"):
                result.append(entered)
        return result

    set_value("seeds", "5")
    equal("these names are refused", accepted("name", ["", "   ", "Pea;x"]), [])
    set_value("name", "Pea")
    refused = ["", "0", "10000", "-3", "1.5", "+5", "1e3", " 7", "abc"]
    equal("these seeds are refused", accepted("seeds", refused), [])
    equal("these seeds are accepted", accepted("seeds", ["1", "9999"]), ["1", "9999"])
    set_value("seeds", "abc")
    command("submit", "name")
    equal("Enter adds nothing that is refused", names(), [])
    set_value("name", "  Sweet pea  ")
    set_value("kind", "Flower")
    set_value("seeds", "25")
    command("focus", "seeds")
    click("add")
    equal(
        "a row, without spaces", [r[1] for r in rows()], [["Sweet pea", "Flower", "25"]]
    )
    equal("name and seeds are empty", (value("name"), value("seeds")), ("", ""))
    check("`name` has the focus", node("name")["focused"], "focused", "not focused")
    equal("`kind` keeps its choice", value("kind"), "Flower")
    equal("the title has its mark", title(), "Seed box *")
    set_value("name", "Kale")
    set_value("seeds", "8")
    command("submit", "seeds")
    equal("Enter in `seeds` adds", names(), ["Kale", "Sweet pea"])
    set_value("name", "Dill")
    set_value("seeds", "9")
    command("submit", "name")
    equal("Enter in `name` adds", names(), ["Dill", "Kale", "Sweet pea"])
    fields = [node(i)["window_frame"] for i in ("name", "kind", "seeds")]
    labels = {
        n["properties"].get("text"): n["window_frame"]
        for n in tree().nodes
        if n["kind"] == "Label" and n["visible"]
    }
    lefts = [f[0] for f in fields]
    check(
        "the fields stand in one column",
        max(lefts) - min(lefts) <= 2,
        "one left edge",
        lefts,
    )
    beside = []
    for number, word in enumerate(("Name", "Kind", "Seeds")):
        x, y, width, height = labels.get(word, (0, 0, 0, 0))
        left, top, _, deep = fields[number]
        if (
            word in labels
            and x + width <= left + 1
            and y < top + deep < y + height + deep
        ):
            beside.append(word)
    equal("each has its label at the left", beside, ["Name", "Kind", "Seeds"])


def sorting():
    add("pear", "Vegetable", "100")
    add("Beet", "Vegetable", "9")
    add("aster", "Flower", "100")
    add("Mint", "Herb", "20")
    equal("by name, case aside", names(), ["aster", "Beet", "Mint", "pear"])
    select("Mint")
    click("col-name")
    equal("a second click turns it round", names(), ["pear", "Mint", "Beet", "aster"])
    equal("the arrow points down", prop("col-name", "sort", "none"), "descending")
    equal("the selection stays", (chosen(), enabled("menu-remove")), (["Mint"], True))
    click("col-seeds")
    equal("by seeds, as numbers", names(), ["Beet", "Mint", "aster", "pear"])
    equal(
        "the arrow has moved",
        (prop("col-name", "sort", "none"), prop("col-seeds", "sort", "none")),
        ("none", "ascending"),
    )
    click("col-seeds")
    equal("by seeds, descending", names(), ["aster", "pear", "Mint", "Beet"])
    click("col-kind")
    equal("by kind", names(), ["aster", "Mint", "Beet", "pear"])
    equal("the selection has stayed", chosen(), ["Mint"])
    add("Chive", "Herb", "5")
    equal(
        "a new packet takes its place",
        names(),
        ["aster", "Chive", "Mint", "Beet", "pear"],
    )
    click("col-name")
    equal(
        "by name again, ascending",
        (names(), prop("col-name", "sort", "none")),
        (["aster", "Beet", "Chive", "Mint", "pear"], "ascending"),
    )


def plan():
    three()
    select("Basil")
    four = ["menu-plan", "ctx-plan", "menu-remove", "ctx-remove"]
    equal("adding and removing are offered", [i for i in four if enabled(i)], four)
    click("menu-plan")
    equal("not twice", [i for i in ("menu-plan", "ctx-plan") if enabled(i)], [])
    select("Carrot")
    click("ctx-plan")
    equal("both are in the plan, with 1", plan_of(1, 3), ["Basil: 1", "Carrot: 1"])
    equal("in the order they were put there", plan_order(), [1, 3])
    equal(
        "the buttons of a row",
        (text("less-1"), text("more-1"), text("drop-1")),
        ("-", "+", "Remove from plan"),
    )
    check("`less` cannot go below 1", not enabled("less-1"), "disabled", "enabled")
    click("more-1")
    click("more-1")
    equal("`more` counts up", text("plan-1"), "Basil: 3")
    click("less-1")
    equal("`less` counts down", text("plan-1"), "Basil: 2")
    equal("the other count stays", text("plan-3"), "Carrot: 1")
    select("apple mint")
    click("menu-plan")
    page("Plan")
    for _ in range(8):
        click("more-2")
    equal("no more than its seeds", text("plan-2"), "apple mint: 7")
    check("`more` cannot be used then", not enabled("more-2"), "disabled", "enabled")
    no_issues("no issues with a plan")
    click("drop-1")
    equal("`drop` takes out of the plan", plan_order(), [3, 2])
    select("Basil")
    equal(
        "the packet is still there, not in the plan",
        (chosen(), enabled("menu-plan")),
        (["Basil"], True),
    )
    click("menu-plan")
    equal(
        "put there again, it is last, with 1",
        (plan_order(), text("plan-1")),
        ([3, 2, 1], "Basil: 1"),
    )
    select("Carrot")
    click("menu-remove")
    equal("removed from the table", names(), ["apple mint", "Basil"])
    page("Plan")
    equal("and from the plan", plan_order(), [2, 1])
    page("Packets")
    equal(
        "nothing is selected then",
        [i for i in ("menu-remove", "test") if enabled(i)],
        [],
    )
    select("Basil")
    click("ctx-remove")
    equal("removed by the context menu", names(), ["apple mint"])
    add("Dill", "Herb", "3")
    select("Dill")
    click("menu-plan")
    page("Plan")
    equal("a number is not used twice", plan_order(), [2, 4])


def clipboard():
    three()
    select("Basil")
    click("menu-plan")
    select("Carrot")
    click("menu-plan")
    page("Plan")
    click("more-3")
    set_value("notes", "Sow in March.\nWater well.")
    equal("`notes` has several lines", value("notes"), "Sow in March.\nWater well.")
    click("copy")
    equal("`status` says so", text("status"), "Copied")
    click("paste")
    becomes(
        "the plan arrives in the notes, on a new line",
        lambda: value("notes"),
        "Sow in March.\nWater well.\nBasil: 1\nCarrot: 2",
    )
    set_value("notes", "")
    click("paste")
    becomes(
        "into empty notes without one", lambda: value("notes"), "Basil: 1\nCarrot: 2"
    )


def germination():
    three()
    add("aster", "Flower", "100")
    select("Basil")
    check("`test` can be used with a selection", enabled("test"), "enabled", "disabled")
    began = time.monotonic()
    click("test")
    equal("`result` says that it tests", text("result"), "Testing Basil ...")
    check("`test` cannot be used meanwhile", not enabled("test"), "disabled", "enabled")
    select("Carrot")
    check("not for another packet either", not enabled("test"), "disabled", "enabled")
    set_value("name", "Leek")
    equal("the window stays usable", value("name"), "Leek")
    steps = []

    def done():
        now = tree()
        steps.append(now.ids.get("progress", {}).get("properties", {}).get("value", 0))
        return (
            now.ids.get("result", {}).get("properties", {}).get("text")
            != "Testing Basil ..."
        )

    until(done, 8)
    took = time.monotonic() - began
    equal(
        "the result is of the packet at the start",
        text("result"),
        "Basil: 80 % germinate",
    )
    check("it took about two seconds", 1.6 <= took <= 6, "about 2 s", round(took, 2))
    check(
        "the bar moved on in steps",
        steps == sorted(steps) and len(set(steps)) >= 4,
        "rising values",
        steps,
    )
    equal("the bar is full", prop("progress", "value", 0), 100)
    check("`test` can be used again", enabled("test"), "enabled", "disabled")
    click("test")
    becomes("a vegetable", lambda: text("result"), "Carrot: 90 % germinate", 6)
    select("aster")
    click("test")
    until(lambda: text("result").endswith("germinate") and "aster" in text("result"), 6)
    equal("a flower", text("result"), "aster: 70 % germinate")


def saving():
    three()
    select("Carrot")
    click("menu-plan")
    select("Basil")
    click("menu-plan")
    page("Plan")
    click("more-1")
    set_value("notes", "Erbse; 1\n\nzweite Zeile\n\u00fc")
    click("save")
    dialog = node("save-dialog")
    equal(
        "the save dialog suggests a name",
        dialog["properties"].get("file_name"),
        "seeds.txt",
    )
    command("close", "save-dialog")
    equal("cancelled, nothing is saved", (title(), text("status")), ("Seed box *", ""))
    click("save")
    path = FILES / "seeds.txt"
    set_value("save-dialog", str(path))
    becomes("`status` says that it is saved", lambda: text("status"), "Saved seeds.txt")
    try:
        written = path.read_bytes()
    except OSError as error:
        written = str(error)
    equal(
        "the file is as the task says",
        written,
        "seeds 1\nBasil;Herb;40;2\napple mint;Herb;7;0\nCarrot;Vegetable;300;1\n\n"
        "Erbse; 1\n\nzweite Zeile\n\u00fc".encode(),
    )
    equal("the mark is gone", title(), "Seed box")
    page("Plan")
    set_value("notes", "changed")
    equal("typing in the notes is a change", title(), "Seed box *")
    click("save")
    set_value("save-dialog", str(FILES / "no" / "such.txt"))
    becomes(
        "a file that cannot be written", lambda: text("status"), "Cannot save such.txt"
    )
    equal("the changes are still unsaved", title(), "Seed box *")


GOOD = (
    "seeds 1\nZinnia;Flower;12;0\nleek;Vegetable;80;5\nSage;Herb;30;30\n\n"
    "First line\n\nthird; line\n"
)


def open_file(path):
    click("open")
    until(lambda: messages() or find("open-dialog") is not None, 2)
    if messages():
        answer("confirm")
        until(lambda: find("open-dialog") is not None, 2)
    node("open-dialog")
    set_value("open-dialog", str(path))


def opening():
    (FILES / "good.txt").write_bytes(GOOD.encode())
    click("open")
    node("open-dialog")
    command("close", "open-dialog")
    equal("a cancelled dialog changes nothing", (title(), names()), ("Seed box", []))
    add("Basil", "Herb", "40")
    open_file(FILES / "good.txt")
    becomes(
        "`status` says that it is opened", lambda: text("status"), "Opened good.txt"
    )
    equal(
        "the packets are those of the file",
        [r[1] for r in rows()],
        [
            ["leek", "Vegetable", "80"],
            ["Sage", "Herb", "30"],
            ["Zinnia", "Flower", "12"],
        ],
    )
    equal("and saved", title(), "Seed box")
    page("Plan")
    equal("the notes too", value("notes"), "First line\n\nthird; line\n")
    equal(
        "the plan, with new numbers",
        (plan_order(), plan_of(3, 4)),
        ([3, 4], ["leek: 5", "Sage: 30"]),
    )
    bad = {
        "another first line": "seeds 2\nPea;Herb;3;0\n\n",
        "too many fields": "seeds 1\nPea;Herb;3;0;1\n\n",
        "an unknown kind": "seeds 1\nPea;Tree;3;0\n\n",
        "seeds that are no number": "seeds 1\nKale;Herb;3;0\nPea;Herb;many;0\n\n",
        "more planned than there are": "seeds 1\nPea;Herb;3;4\n\n",
    }
    for number, (what, content) in enumerate(bad.items()):
        path = FILES / f"bad{number}.txt"
        path.write_bytes(content.encode())
        open_file(path)
        refused = f"Cannot open bad{number}.txt"
        until(lambda expected=refused: text("status") == expected, 2)
        page("Packets")
        equal(
            f"{what}: refused, nothing changes",
            (text("status"), names(), title()),
            (refused, ["leek", "Sage", "Zinnia"], "Seed box"),
        )
    page("Plan")
    equal(
        "nor the notes and the plan",
        (value("notes"), plan_order()),
        ("First line\n\nthird; line\n", [3, 4]),
    )
    open_file(FILES / "missing.txt")
    becomes(
        "a file that is not there", lambda: text("status"), "Cannot open missing.txt"
    )


def asking():
    add("Basil", "Herb", "40")
    click("new")
    check("`new` asks", asked(), "a question", "none")
    message = node("discard")
    equal("it is the system's question box", message["kind"], "Message")
    words = [
        plain(message["properties"].get(p, ""))
        for p in ("title", "text", "confirm", "cancel")
    ]
    question = "Discard the changes?"
    check(
        "its words",
        question in words[:2] and words[2:] == ["Discard", "Cancel"],
        [question, "Discard", "Cancel"],
        words,
    )
    answer("cancel")
    equal("`Cancel` changes nothing", (names(), title()), (["Basil"], "Seed box *"))
    click("open")
    check("`open` asks", asked(), "a question", "none")
    answer("cancel")
    check(
        "and then shows no dialog",
        find("open-dialog") is None,
        "no dialog",
        "open-dialog",
    )
    click("open")
    asked()
    answer("confirm")
    check(
        "after `Discard` it shows the dialog",
        until(lambda: find("open-dialog") is not None, 2),
        "open-dialog",
        "none",
    )
    command("close", "open-dialog")
    equal("cancelled, the packets are still there", names(), ["Basil"])
    command("close", "main")
    check("closing asks", asked() and running(), "a question", "none")
    answer("cancel")
    click("quit")
    check("`quit` asks", asked() and running(), "a question", "none")
    answer("cancel")
    check("`Cancel` keeps the window", running(), "running", "ended")
    select("Basil")
    click("menu-plan")
    page("Plan")
    set_value("notes", "x")
    click("new")
    asked()
    answer("confirm")
    page("Packets")
    equal("`new` empties the table", names(), [])
    page("Plan")
    equal("the plan and the notes", (plan_order(), value("notes")), ([], ""))
    equal("nothing is unsaved", title(), "Seed box")
    click("new")
    check(
        "without changes `new` does not ask",
        not messages(),
        "no question",
        "a question",
    )
    command("close", "main")
    check(
        "without changes it closes at once",
        until(lambda: not running(), 4),
        "ended",
        "running",
    )


def closing():
    add("Basil", "Herb", "40")
    command("close", "main")
    asked()
    answer("confirm")
    check(
        "after `Discard` it closes", until(lambda: not running(), 4), "ended", "running"
    )
    fresh()
    add("Basil", "Herb", "40")
    select("Basil")
    click("menu-plan")
    click("save")
    set_value("save-dialog", str(FILES / "one.txt"))
    until(lambda: title() == "Seed box", 2)
    page("Plan")
    click("more-1")
    equal("a change of the plan is one", title(), "Seed box *")
    click("save")
    set_value("save-dialog", str(FILES / "one.txt"))
    until(lambda: title() == "Seed box", 2)
    click("quit")
    check(
        "`quit` after saving ends at once",
        until(lambda: not running(), 4),
        "ended",
        "running",
    )


def layout():
    add("Basil", "Herb", "40")
    page("Packets")
    before = node("packets")["frame"][2]
    command("resize", "main", "900x")
    width = node("main")["frame"][2]
    table = node("packets")["frame"][2]
    check(
        "the table takes the width of a wider window",
        width >= 850 and table >= width - 80 and table > before,
        f"about {width}",
        table,
    )
    no_issues("no issues when wider")
    page("Plan")
    notes = node("notes")["frame"][2]
    check("and so do the notes", notes >= width - 80, f"about {width}", notes)


GROUPS = [
    at_the_start,
    the_form,
    sorting,
    plan,
    clipboard,
    germination,
    saving,
    opening,
    asking,
    closing,
    layout,
]


def main():
    global group_name
    try:
        for group in GROUPS:
            group_name = group.__name__.replace("_", " ")
            print(f"-- {group_name}", flush=True)
            try:
                fresh()
                group()
            except Abort:
                print(f"      the rest of {group_name!r} is not reached")
            except (TimeoutError, Unusable):
                raise
            except (
                Exception
            ) as error:  # A node is not of the kind that the check expects.
                check(f"{group_name} can be judged", False, "no surprise", repr(error))
        group_name = "at the end"
        keep_output()
        errors = [
            line
            for line in "\n".join(printed).splitlines()
            if line.startswith(("nativane:", "Traceback", "panic:"))
        ]
        equal("no error has been printed", errors[:5], [])
    except Unusable:
        print("      nothing else is reached")
    except (TimeoutError, subprocess.TimeoutExpired):
        print(f"      stopped after {LIMIT} seconds")
    finally:
        app("stop")
        if OWN_FILES:
            shutil.rmtree(FILES, ignore_errors=True)
    for line in failed:
        print(f"FAILED {line}")
    missing = max(TOTAL - passed - len(failed), 0)
    print(f"{LANGUAGE}: passed={passed} failed={len(failed)} not_reached={missing}")
    sys.exit(0 if passed == TOTAL and not failed else 1)


main()
