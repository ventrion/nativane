"""Operates a finished application as a user and compares it with task.md: `judge.py <language>`.

A record of how the three applications were judged, not a test of this repository: it expects the
folders and the script `tools/app.sh` of the trial, which started them in the container. The
variable NATIVANE_JUDGE_APP, a command as a JSON list, takes the place of that script.
"""
import json, os, subprocess, sys, time, pathlib
F = pathlib.Path(__file__).resolve().parent.parent; lang = sys.argv[1]
N = "nativane"
APP = json.loads(os.environ.get("NATIVANE_JUDGE_APP", "null")) or [F/"tools/app.sh"]
results = []
def cmd(*a):
    p = subprocess.run([N, "--pid", (F/lang/".pid").read_text().strip(), "--json", *a], capture_output=True, text=True)
    return p.returncode, p.stdout, p.stderr
def nodes():
    code, out, err = cmd("tree")
    if code: return None
    found, order = {}, []
    def walk(n, parent=None):
        n["parent"] = parent
        if n.get("id") and (n["visible"] or not n["id"].startswith("text-")): found[n["id"]] = n; order.append(n["id"])
        for c in n["children"]: walk(c, n)
    for r in json.loads(out)["roots"]: walk(r)
    found["_order"] = order
    return found
def text(i):
    n = (nodes() or {}).get(i)
    if n is None: return None
    if not n["visible"]: return "(hidden)"
    return n["properties"].get("text", "")
def value(i): n = nodes().get(i); return n and n["properties"].get("value", "")
def enabled(i): n = (nodes() or {}).get(i); return n is not None and n["enabled"]
def check(name, ok, got=""):
    results.append(bool(ok)); print(("ok    " if ok else "WRONG ") + name + ("" if ok else f"   got: {got!r}"))
def eq(name, got, want): check(name, got == want, got)
def start():
    r = subprocess.run([*APP, lang, "start"], capture_output=True, text=True)
    if r.returncode: print(r.stdout); sys.exit("it does not start")
def add(what, amount, enter=False):
    cmd("set-value", "what", what); cmd("set-value", "amount", amount)
    return cmd("submit", "amount") if enter else cmd("click", "add")
def until(f, limit):
    end = time.monotonic() + limit
    while time.monotonic() < end:
        if f(): return True
        time.sleep(0.05)
    return False
start()
t = nodes()
eq("title", t["main"]["properties"].get("title"), "Trip expenses")
want = ["what", "amount", "add", "total", "people", "fewer", "more", "each", "undo", "convert", "dollars", "quit", "warning"]
check("all ids are there", all(i in t for i in want), [i for i in want if i not in t])
code, out, _ = cmd("issues"); check("no issues at the start", code == 0, out)
eq("total at first", text("total"), "Total: 0.00"); eq("people at first", text("people"), "People: 2"); eq("each at first", text("each"), "Each pays: 0.00")
check("add is disabled at first", not enabled("add")); check("undo is disabled at first", not enabled("undo")); eq("warning is hidden", text("warning"), "(hidden)")
cmd("set-value", "what", "Dinner")
for bad in ["", "abc", "-3", "0", "0.00", "1.234", "12,5", "1e3", "nan", "inf", " "]:
    cmd("set-value", "amount", bad); check(f"amount {bad!r} is refused", not enabled("add"), "enabled")
cmd("submit", "amount"); check("Enter with a wrong amount adds nothing", "text-1" not in nodes())
for good in ["12", "12.5", "12.50", "0.01"]:
    cmd("set-value", "amount", good); check(f"amount {good!r} is accepted", enabled("add"), "disabled")
cmd("set-value", "what", "   "); check("a blank name is refused", not enabled("add"))
add("Dinner", "42.5")
eq("first row", text("text-1"), "Dinner: 42.50"); eq("inputs are empty again", (value("what"), value("amount")), ("", ""))
check("the focus is in `what`", nodes()["what"]["focused"]); check("shared at first", nodes()["shared-1"]["properties"].get("checked") is True)
eq("total", text("total"), "Total: 42.50"); eq("each of 2", text("each"), "Each pays: 21.25")
cmd("focus", "amount"); check("the focus can go to `amount`", nodes()["amount"]["focused"])
add("Museum", "0.10", enter=True); check("and is back in `what`", nodes()["what"]["focused"]); add("Taxi", "0.20")
eq("row by Enter", text("text-2"), "Museum: 0.10"); eq("cents add up", text("total"), "Total: 42.80")
code, out, _ = cmd("issues"); check("no issues with rows", code == 0, out)
cmd("click", "more"); eq("people 3", text("people"), "People: 3"); eq("each of 3", text("each"), "Each pays: 14.27")
cmd("toggle", "shared-1"); eq("only shared ones are divided", text("each"), "Each pays: 0.10"); eq("the total has all", text("total"), "Total: 42.80")
cmd("click", "fewer"); cmd("click", "fewer"); eq("people 1", text("people"), "People: 1"); check("fewer is disabled at 1", not enabled("fewer"))
for _ in range(8): cmd("click", "more")
eq("people 9", text("people"), "People: 9"); check("more is disabled at 9", not enabled("more"))
for _ in range(7): cmd("click", "fewer")
add("Cent", "0.05"); eq("half a cent is rounded up", text("each"), "Each pays: 0.18")
cmd("click", "delete-1"); check("the row is gone", "text-1" not in nodes()); eq("total after delete", text("total"), "Total: 0.35")
cmd("click", "delete-3"); cmd("click", "undo")
t = nodes(); order = [i for i in t["_order"] if i.startswith("text-")]; eq("undo puts it back at its place", order, ["text-2", "text-3", "text-4"])
cmd("click", "undo"); t = nodes(); order = [i for i in t["_order"] if i.startswith("text-")]; eq("undo again", order, ["text-1", "text-2", "text-3", "text-4"])
eq("undo keeps the check mark", t["shared-1"]["properties"].get("checked", False), False); check("undo is disabled then", not enabled("undo")); eq("total after undo", text("total"), "Total: 42.85")
cmd("click", "delete-2"); cmd("click", "delete-3"); cmd("click", "delete-1"); cmd("click", "undo"); cmd("click", "undo"); cmd("click", "undo")
order = [i for i in nodes()["_order"] if i.startswith("text-")]; eq("three deleted and back in order", order, ["text-1", "text-2", "text-3", "text-4"])
cmd("toggle", "shared-1"); eq("a row that came back works", text("each"), "Each pays: 21.43")
cmd("click", "convert"); began = time.monotonic()
eq("fetching", text("dollars"), "Fetching the rate ..."); check("convert is disabled meanwhile", not enabled("convert"))
add("Tea", "1.00"); check("the window works meanwhile", text("text-5") == "Tea: 1.00" and time.monotonic() - began < 1.8, time.monotonic() - began)
check("the rate arrives", until(lambda: text("dollars") == "48.24 USD", 6), text("dollars")); check("it took about two seconds", 1.5 < time.monotonic() - began < 5, time.monotonic() - began)
check("convert is enabled again", enabled("convert")); add("Tip", "10"); eq("dollars follow the total", text("dollars"), "59.24 USD")
a = cmd("close", "main"); t = nodes(); check("closing asks first", t is not None)
if t:
    eq("the warning", text("warning"), "Close again to discard 6 expenses")
    add("Late", "1"); eq("a change takes the question back", text("warning"), "(hidden)")
    cmd("close", "main"); check("it asks anew", nodes() is not None); eq("and counts anew", text("warning"), "Close again to discard 7 expenses")
    code, out, _ = cmd("issues"); check("no issues at the end", code == 0, out)
    cmd("close", "main"); check("the second time it closes", until(lambda: nodes() is None, 5))
eq("it has printed nothing", (F/lang/"output.txt").read_text(), "")
start(); add("One", "1"); cmd("close", "main"); eq("one expense", text("warning"), "Close again to discard 1 expense")
cmd("click", "quit"); check("Quit ends at once", until(lambda: nodes() is None, 5))
start(); cmd("close", "main"); check("without expenses it closes at once", until(lambda: nodes() is None, 5))
subprocess.run([*APP, lang, "stop"])
print(f"{lang}: {sum(results)} of {len(results)}")
