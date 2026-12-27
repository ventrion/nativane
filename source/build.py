"""Writes index.html from page.html, the counter in each language and the
output of `nativane tree`."""
import gzip, html, pathlib, re
here = pathlib.Path(__file__).parent
string = r'(?P<s>"(?:[^"\\\n]|\\.)*")'
words = {
    "rs": (r"//[^\n]*", string, "use fn let move mut"),
    "cpp": (r"//[^\n]*|#include\b", string, "auto int return"),
    "py": (r'"""[^\n]*"""', r'(?P<s>f?"(?:[^"\\\n]|\\.)*")', "from import def if lambda"),
    "go": (r"//[^\n]*", string, "package import func return if string int error nil"),
}
def paint(language):
    comment, quoted, keywords = words[language]
    keywords = "|".join(keywords.split())
    token = re.compile(rf"(?P<c>{comment})|{quoted}|\b(?P<k>{keywords})\b")
    text = (here / f"counter.{language}").read_text().rstrip("\n").expandtabs(4)
    result, at = [], 0
    for m in token.finditer(text):
        result += [html.escape(text[at:m.start()], quote=False),
                   f'<span class="{m.lastgroup}">{html.escape(m.group(), quote=False)}</span>']
        at = m.end()
    return "".join(result) + html.escape(text[at:], quote=False)
# Output of `nativane tree`. A frame is relative to the parent; the picture
# needs it relative to the window.
tree, parents = [], {-1: (0, 0)}
for line in (here / "tree.txt").read_text().splitlines():
    depth = (len(line) - len(line.lstrip())) // 2
    x, y, width, height = map(int, re.search(r"  (\d+),(\d+) (\d+)x(\d+)", line).groups())
    parents[depth] = (parents[depth - 1][0] + x, parents[depth - 1][1] + y)
    tree.append((line, (*parents[depth], width, height)))
rows = "\n".join(
    f'<li><button type="button" data-frame="{",".join(map(str, frame))}">{html.escape(line, quote=False)}</button></li>'
    for line, frame in tree)
# What a visitor downloads for the demo, in KB.
demo = [here.parent / "demo" / name for name in ("counter.js", "counter_bg.wasm")]
size = round(sum(len(gzip.compress(file.read_bytes(), 6)) for file in demo) / 1000)
page = (here / "page.html").read_text().replace("@TREE@", rows).replace("@SIZE@", str(size))
for language in words:
    page = page.replace(f"@{language}@", paint(language))
(here.parent / "index.html").write_text(page)
