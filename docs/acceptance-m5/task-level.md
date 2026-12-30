I want a small window in which I set the recording level of a mixer, from 0 to 10. The window has the title "Level".

The level is a control of our own: a horizontal bar of ten segments, as on a mixing desk. The segments up to the level are filled, the others are not. It is not a slider of the toolkit and not a row of buttons.

- Pressing the mouse on it and dragging along it sets the level to where the pointer is, from 0 at the left end to 10 at the right end.
- Tab reaches it, and it shows when it has the focus. Right and Up raise the level by one, Left and Down lower it by one.
- A screen reader is told its name, "Recording level", that it is a slider, and its value.
- A line of text shows the current value, as "Level: 3". The level is 3 at the start.
- A button "Reset" sets it back to 3.
- A checkbox "Lock" disables the control while it is checked, and it can be seen on the control.
- While nothing changes, the program uses no processor time.

Give the nodes these ids: the window `main`, the control `level`, the line `value`, the button `reset`, the checkbox `lock`.
