# Layout means CSS flexbox, computed by Taffy or by the browser

Layout needs one meaning on all platforms, but Win32 has no layout system, GTK and AppKit have different ones, and on the web the browser should do the work. We define layout as a subset of CSS flexbox. Native backends get frames from Taffy, a Rust implementation of the CSS algorithms, inside the core; the web backend writes the equivalent CSS and reports the result.

## Considered options

- **Each platform's own containers**: the most native approach, but the same tree would size differently on each platform and nothing could be specified or tested in common.
- **Core layout everywhere, absolute positions on the web**: a single engine, but it needs a round trip for every text measurement and breaks text zoom and browser developer tools.

## Consequences

Two engines can disagree. The conformance suite compares them, and the subset stays small so that they can agree.
