# A trial on GNOME and KDE without a screen

For a person, or an agent, who looks for what the GTK4 backend gets wrong on a real desktop: GNOME
Shell or KWin with Wayland, each headless in a container, with a pointer and keyboard from outside
of the application and pictures of the whole screen. It is not a part of the checks. The images are
the image of the GTK checks with about 600 MB (GNOME, 3.1 GB in all) or 500 MB (KDE) on top, and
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

On 2027-01-02, with GTK 4.18, GNOME Shell 48.7 and KWin 6.3.6, without a graphics card: the examples
`contacts` and `dots`, with Windows, menus, popups, the dialogs for files, Messages, the clipboard
and an agent beside the person. With GNOME also scales of 1.5 and 2, high contrast, a larger font
and no animations. What was found is in [docs/state.md](../../docs/state.md).

Not with KWin: other scales than 1, and the settings of a desktop but the dark colours. Not at all: a session of Plasma,
two monitors, screen readers, input methods, saving a file through the portal, and the other examples.
