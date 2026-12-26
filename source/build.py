"""Writes index.html: the source of the counter is taken from the example."""
import html, re, sys
source, out = sys.argv[1:3]
code = open(source).read().rstrip("\n")
token = re.compile(r'(?P<c>//[^\n]*)|(?P<s>"(?:[^"\\]|\\.)*")|\b(?P<k>use|fn|let|move|mut)\b')
def paint(text):
    result, at = [], 0
    for m in token.finditer(text):
        result += [html.escape(text[at:m.start()], quote=False),
                   f'<span class="{m.lastgroup}">{html.escape(m.group(), quote=False)}</span>']
        at = m.end()
    return "".join(result) + html.escape(text[at:], quote=False)
# Output of `nativane tree`. A frame is relative to the parent; the picture
# needs it relative to the window.
tree, parents = [], {-1: (0, 0)}
for line in open(sys.argv[4]).read().splitlines():
    depth = (len(line) - len(line.lstrip())) // 2
    x, y, width, height = map(int, re.search(r"  (\d+),(\d+) (\d+)x(\d+)", line).groups())
    parents[depth] = (parents[depth - 1][0] + x, parents[depth - 1][1] + y)
    tree.append((line, (*parents[depth], width, height)))
rows = "\n".join(
    f'<li><button type="button" data-frame="{",".join(map(str, frame))}">{html.escape(line, quote=False)}</button></li>'
    for line, frame in tree)
page = open(sys.argv[3]).read()
open(out, "w").write(page.replace("@CODE@", paint(code)).replace("@TREE@", rows))
