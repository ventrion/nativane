# The API spec is data, and generated code is committed

Widget kinds, properties, events and enums are defined once in `spec/nativane.toml`. The core's types, the C header, all bindings and the reference documentation are generated from it. We chose data files over deriving the API from annotated Rust code because the generators for other languages should not have to parse Rust, and because a change to the public API then shows up as a change to one file.

Generated code is committed instead of being produced in `build.rs`: people and agents can read and search it, reviews show the effect of a spec change, and users of a binding do not need the generator. A check fails when it is out of date.
