# A property can be spelled differently in the API

The contract is in section 2 of the architecture document.

The spec defines a property once, with one type, and the generators, the C ABI and the inspection go by its name. The text of a TextInput is its `value`, and so is the number of a Slider or a ProgressBar, for everybody who writes an application: `.value(30)`, `on_change` with the new value, `set-value` for the tool.

**A property may have `spelled`, which is what the API calls it.** `number` in the spec is `value` in every API: `ui.slider().value(30)`, `nva_slider_set_value`, `"value"` in the tree of the inspection. `name` stays what tells the two properties apart, also in code: `PropertyId::Number`, whose `name()` is `value`.

- Another word for the number, such as `position`, would have saved the generators some lines, and everybody who writes an application would have had to learn it.
- A property with a type for each kind would have made `value` one property. Then every place that takes a property would have to ask for the kind, and the types of the bindings could not follow from the property alone.

The spec refuses two properties of one kind with the same spelling. Kinds that share a spelling may differ in type and documentation, so both are generated for each kind.
