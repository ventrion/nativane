# Signals: ordering in the core, values in the host language

Applications bind properties to changing state (`label.text = counter.map(str)`). The core keeps the dependency graph and decides what is recomputed and in which order, but it never sees the values: it only calls back into the host language to recompute.

Implementing signals separately in each binding would produce six slightly different sets of rules for batching and ordering. Keeping the values in the core would force every application type through the C ABI. Dependencies are explicit (`map`, `combine`) instead of being tracked automatically, because automatic tracking needs hidden global state and behaves differently across languages.
