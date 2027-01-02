# A trial on GNOME, KDE and X11 without a screen

For a person, or an agent, who looks for what the GTK4 backend gets wrong on a real desktop: GNOME
Shell or KWin with Wayland, each headless in a container, with a pointer and keyboard from outside
of the application and pictures of the whole screen. There is also `x11`, a virtual screen without a
window manager, for the input methods. It is not a part of the checks. The images are the image of
the GTK checks with about 900 MB (GNOME, 3.5 GB in all), 800 MB (KDE) or 400 MB (X11) on top, and
the build of the examples takes 2 GB in `target/desktops`.

```sh
scripts/desktops.sh build gnome
scripts/desktops.sh start gnome 1.5           # a scale of 1, 1.5 or 2; KDE has only 1
scripts/desktops.sh run gnome sh -c 'counter > /tmp/app.log 2>&1 &'
scripts/desktops.sh run gnome nativane tree
scripts/desktops.sh run gnome seat shot counter   # target/desktops-out/counter.png
scripts/desktops.sh run gnome seat click 640 512
scripts/desktops.sh stop
scripts/desktops.sh clean
```

The examples of `crates/nativane/examples` are on the path. Stop an application by its process
before the next one, or give the command `nativane` its `--pid`.

## seat

Places are logical pixels of the screen, so at a scale of 2 half those of a picture.

| Command | Does |
|---|---|
| `move x y`, `click [x y [left\|right\|middle]]`, `down [button]`, `up [button]` | the pointer |
| `drag x1 y1 x2 y2`, `wheel steps` | |
| `key Control+c Alt+F4 ...`, `press name`, `release name`, `type text` | the keyboard, US layout with KDE |
| `shot name` | the whole screen with the pointer, `/out/name.png` |
| `eval javascript` | GNOME only, in the Shell: `global.display.focus_window.get_frame_rect()` |

## With input methods

`im ibus|fcitx pinyin|anthy|hangul|none` starts IBus or Fcitx 5 and turns an engine on, Hangul and
Anthy with their own letters on. GNOME runs IBus by itself, KWin runs Fcitx 5 as its input method,
and X11 runs either, as a module of GTK, which the application is told with `GTK_IM_MODULE`.

```sh
scripts/desktops.sh run gnome im ibus pinyin      # Wayland
scripts/desktops.sh run kde im fcitx hangul       # Wayland
scripts/desktops.sh run x11 sh -c 'GTK_IM_MODULE=ibus contacts > /tmp/app.log 2>&1 &'
scripts/desktops.sh run x11 im ibus anthy         # or GTK_IM_MODULE=fcitx and `im fcitx anthy`
scripts/desktops.sh run x11 seat type nihon
scripts/desktops.sh run x11 seat shot candidates
```

On X11, `seat` has only `move`, `click`, `key`, `type` and `shot`, with the names of keys of
`xdotool`, and the keyboard goes to the window under the pointer. A scale of 2 is `start x11 2`.

## With the screen reader

The image of GNOME has Orca. Its voice says nothing: what it would say is in its debug log, and
`hear` prints it, utterance by utterance, in order.

```sh
scripts/desktops.sh run gnome sh -c 'contacts > /tmp/app.log 2>&1 &'
scripts/desktops.sh run gnome hear start          # Orca, once for each session
scripts/desktops.sh run gnome hear key Tab        # any command of seat, then what Orca says
scripts/desktops.sh run gnome hear wait 5         # what it says by itself
scripts/desktops.sh run gnome atree contacts      # the tree that it reads
```

The flat review and "where am I" are on the number pad: `hear key KP_7`, `KP_8`, `KP_9` for the
line before, this one and the next, `KP_Enter` for where the focus is. The whole log is in
`target/desktops-out/orca-debug.log`. Its echo of a key, such as `tab`, is among the utterances.
Orca sometimes says a name of the program before. Start it again (`pkill -x orca`) before taking
such a line for true.

## Settings of the desktop

With GNOME, `gsettings set org.gnome.desktop.interface color-scheme prefer-dark`,
`text-scaling-factor`, `enable-animations`, and
`org.gnome.desktop.a11y.interface high-contrast`. KWin alone has none of the settings of a Plasma
session, but the portal of KDE gives applications the colour scheme of `~/.config/kdeglobals`, when
it is told of a change (the title bar, which KWin draws, keeps its colours):

```sh
cp /usr/share/color-schemes/BreezeDark.colors ~/.config/kdeglobals
gdbus emit --session --object-path /KGlobalSettings --signal org.kde.KGlobalSettings.notifyChange 0 0
```

## What is not as on a real desktop

- The session is that of root, so GNOME says so once, over the screen.
- There is no logind, no graphics card (GNOME draws with the processor) and no session of Plasma.
- KWin alone gives no pictures without a graphics card. It draws into an X server, and `shot`
  reads that one's screen: the pointer in the picture is not where `seat` has it.
- KWin alone keeps no clipboard after a program has ended; a Plasma session has Klipper for that.
- Wait a few seconds after starting an application before a picture: the first frame is slow.

## What was tried

On 2027-01-02, with Orca 48.1 on GNOME, by keyboard: `contacts`, `signup`, `progress`, the canvas
(`chart`, `stars`), and a program in Python with a Dialog over a Dialog, Messages, a Slider, a
ProgressBar, and a Table and a List of 1000 rows, each compared with plain GTK where something was
missing. Also saving a file through the portal to the end, Dialogs over each other in dark and high
contrast, an agent's `drag`, `press`, `wheel`, `key` and `type` with `dots`, and a look at the
other examples and the programs of the guides. `press`, `drag` and `wheel` are refused until the
desktop has a pointer: `seat move` once.

Before that, on the same day, with GTK 4.18, GNOME Shell 48.7 and KWin 6.3.6, without a graphics card: the examples
`contacts` and `dots`, with Windows, menus, popups, the dialogs for files, Messages, the clipboard
and an agent beside the person. With GNOME also scales of 1.5 and 2, high contrast, a larger font
and no animations. What was found is in [docs/state.md](../../docs/state.md).

On 2027-01-02 also the input methods: IBus and Fcitx 5 with Pinyin, Anthy and Hangul, on X11, with
IBus on GNOME and with Fcitx 5 on KWin, in a TextInput, a TextArea, a Dialog, rows of a List, with a
Select and a widget of one's own, with scales of 1 and 2 (KWin only 1). Dead keys and Compose on
X11 without an input method.

Not with KWin: other scales than 1, and the settings of a desktop but the dark colours. Not at all: a session of Plasma,
GTK 4.20 or later, X11 desktops, two monitors, Braille, and Orca with KDE.
