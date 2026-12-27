# The page of Nativane

This branch is what <https://nativane.dev/> serves. The code of Nativane is on the other branches.

`CNAME` connects the domain; GitHub needs it on this branch.

`index.html` is written by `python3 source/build.py` from `source/page.html`, the example `counter` in each language and the output of `nativane tree`.

`demo/` is that example for the browser: built with `opt-level = "z"`, LTO, one codegen unit and stripped symbols for `wasm32-unknown-unknown`, then `wasm-bindgen --target web`. The size on the page is that of its two files, compressed with gzip, which `build.py` works out.
