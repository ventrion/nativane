# The C ABI has one typed function per property

`vey_button_set_text(button, ...)` instead of `vey_set(node, "text", ...)`. String attributes, as in IUP, keep a C API small but move every mistake to run time, and agents in particular benefit from a compiler that rejects a wrong name. The large number of functions costs little because they are generated.

Nodes are generational handles instead of pointers, so that using a destroyed node is a reported error and not memory corruption, whatever the memory model of the host language.
