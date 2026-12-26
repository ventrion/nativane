# The page of Nativane

This branch is what <https://ventrion.github.io/nativane/> serves. The code of Nativane is on the other branches.

`index.html` is written by `source/build.py` from `source/page.html`, the example `counter.rs` and the output of `nativane tree`:

    sed "s/@SIZE@/114/" source/page.html > /tmp/page.html
    python3 source/build.py source/counter.rs index.html /tmp/page.html source/tree.txt

`demo/` is that example for the browser: built with `opt-level = "z"` and LTO for `wasm32-unknown-unknown`, then `wasm-bindgen --target web`. The size on the page is that of its two files, compressed with gzip.
