# The core owns all state; backends only mirror it

Property values live in the core. Backends receive batches of ops and send input events through a queue; they never call application code from a platform callback, and setting a value from the application never emits a change event.

Toolkits differ exactly here: whether a programmatic change emits a signal, whether a callback may destroy its own widget, in which order updates arrive. If each backend passed its platform's behaviour through, every application would have to handle all variants. The price is a copy of every value and some care with text controls, where the user and the application edit the same value.
