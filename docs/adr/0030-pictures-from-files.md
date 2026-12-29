# The core reads the header of a picture, the platform decodes it

An Image shows the picture in a file, PNG or JPEG, whose bytes the application gives. The layout has to know how large the picture is. GTK4, Windows and macOS know that when they have decoded it. A browser decodes later, and tells of it with an event. A picture of 8,000 by 8,000 pixels takes a good part of a second to decode, in which the interface must not stand still.

**Decision.** The core reads the width, the height and, for a JPEG, the orientation from the header of the file (`ImageFile` in `nativane-core`). The backend decodes the rest with what its platform has.

**What follows from that:**

- The layout is right at once and the same on all platforms, also before a browser or a thread has decoded anything. Nothing on the page moves when the picture comes.
- What is no PNG or JPEG, or claims to be too large, is refused before the platform sees it, by the same rule everywhere. So a GIF or an SVG shows nothing on any platform, and the decoders of other formats are out of reach of a hostile file.
- Only what follows the header can still turn out to be damaged later. Then the Image is nothing by nature from that moment on, and its root is not current until this is known.

**The alternatives.** To ask the backend for the size, as for a Label, means to decode in the turn or to lay out twice, and on the web always twice. A decoder in the core would make each program larger, and the web would have two.

**Two small libraries** read the headers: `imagesize` (MIT), of which only the parts for PNG and JPEG are built, and `kamadak-exif` (BSD-2-Clause) for the orientation. Neither decodes a pixel or needs an operating system.

Of a JPEG they get only the segments before the pixels, without the fill bytes that may stand before a marker: `imagesize` does not know these, and the other would look for EXIF data among the pixels, to the end of the file. The header is read once for each file and remembered with its bytes, as each picture that the inspection takes asks for it.

**Limits.** At most 32,767 pixels on a side, which is what cairo can address, and 100,000,000 in all, which are 400 MB in memory. That is above what cameras of today store, and a file of some bytes that claims more costs nothing. The limit is that of one picture. Several at once have none together, as only the application knows which it needs.

**What is in memory,** in bytes for each pixel, measured with pictures of 12 million pixels in GTK, and of 48 million on macOS and Windows:

| | stays | for a moment |
|---|---|---|
| GTK, JPEG | 3 | 3, or 6 if it is turned |
| GTK, PNG with 16 bits a channel | 4 | 12 |
| Windows | 4 | 4, or 8 if it is turned |
| macOS | 4 | 8 |

GTK would keep 16 bits a channel. macOS decodes into a copy, because only that says whether it can decode a file, and then into the pixels that stay, whose layout it draws fastest.

**A thread for large ones.** Up to 300,000 pixels are decoded in the turn, so that a logo is there when its window opens; larger ones on another thread. A List of photos that is scrolled fast asks for many, and most of its rows are gone before their picture could be there. So on Windows and macOS only two threads decode at a time, as each needs memory for a whole picture, and one whose file nobody shows any more decodes nothing. Eight photos of 12 million pixels took 1.3 to 1.4 s one after the other on an Apple M2 Pro, 0.76 s two at a time and 0.67 s all at once; Windows was not measured. GTK has its pool of threads, which leaves those out in the same way. One picture that has been begun is decoded to its end. Measured with libpng and libjpeg-turbo through Pillow on an Ampere Neoverse-N1, while other work ran, with a picture like a photo:

| Pixels | PNG | JPEG |
|---|---|---|
| 256 x 256 | 3 ms | 1 ms |
| 1,000 x 1,000 | 39 ms | 13 ms |
| 8,000 x 8,000 | 1,550 ms | 400 ms |

An Image shows nothing while its file is decoded. On the web that means to hide the `<img>`, which would go on to show the picture before.

**What stays on the thread of the interface** is to draw. With GTK 4.18 the first drawing of a picture of 8,000 by 8,000 pixels held up the interface for 280 ms. This is GTK: its renderer without a graphics card (`GSK_RENDERER=cairo`) copies the whole picture whenever it draws a part of it, which took 200 to 550 ms, each time. With OpenGL it does that once and keeps the result, but on software that took 1.8 s; a real card was not measured. To cut large pictures into tiles would help, and is left out until somebody needs it. On Windows the scaler of the system makes the picture as large as its frame, on that thread: 23 ms from 48 million pixels to 200 by 150, and 78 ms to 1,600 by 1,200. This is kept, so that only a new size costs it again, up to 9,437,184 pixels of the scaled picture in the frame, which are 36 MB. Above that each drawing scales the part that it draws, unless the picture is as large as in its file and its pixels are only copied. The better cubic filter took 190 and 210 ms, and adds bright edges beside dark ones. On macOS `drawRect:` has Core Graphics scale the picture, and it keeps what comes of that. On an Apple M2 Pro the interface stood still for 42 to 53 ms when a picture of 12 million pixels came into a frame of 800 by 600 points, and for 150 to 175 ms with 48 million pixels in 200 by 150 or 800 by 600, against 12 ms for a small picture, on a screen of either scale. Drawing it again took less than a millisecond.

**Decoded once.** A hundred rows of a List with the same PNG of 256 by 256 pixels would take 300 ms and 26 MB. So Images that show the same bytes share what the platform has made of them, wherever these bytes come from: the function for a row of a List that says `data(include_bytes!(...))` copies them for each row. Two files count as the same if all their bytes are, for which a hash of both ends finds the candidates. When the last Image lets go, the memory is given back; nothing is kept for later.

**The orientation** of a JPEG in its EXIF data counts, as in every browser. GTK4, Windows and macOS leave it to the program, so the core turns the pixels there. Damaged fields beside it do not count, as programs that edit photos leave such. That in the EXIF data of a PNG counts nowhere, though Chromium looks at it: the web backend says `image-orientation: none` where the core has found nothing to turn. Colour profiles are up to the platform.

**Damage.** Windows decodes a PNG that is cut off without a word, and shows black or nothing in place of what is missing. So the backend looks for the last chunk of the file first. Damage in the middle of a PNG still goes unnoticed there. Image I/O says of a damaged PNG that it is complete, and has no pixels when it is asked for them.

**Why no `NSImage`, no `GtkPicture` and no `SS_BITMAP`.** An `NSImage` takes its size from the resolution that the file names and decodes when it is drawn; the others have a size and a place of their own. So each backend draws the picture itself, where the core says.

**The size by nature is also the smallest width `auto`,** as CSS has it for `<img>`. So a logo beside a long text does not get smaller, and a photo that is to give way to its window needs `width(0)` and `grow` in a Row. The other choice, 0, would have pressed each icon together that shares a Row with a text.

**The web** has a `blob:` address for each file. A page whose Content Security Policy does not allow `blob:` for `img-src` shows no Images, and the inspection calls them broken. The size comes from two elements without content next to the `<img>`, as CSS would give an `<img>` with only a `height` another width than the other platforms have.
