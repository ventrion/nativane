# The core reads the header of a picture, the platform decodes it

An Image shows the picture in a file, PNG or JPEG, whose bytes the application gives. The layout has to know how large the picture is. GTK4, Windows and macOS know that when they have decoded it. A browser decodes later, and tells of it with an event. A picture of 8,000 by 8,000 pixels takes a good part of a second to decode, in which the interface must not stand still.

**Decision.** The core reads the width, the height and, for a JPEG, the orientation from the header of the file (`ImageFile` in `nativane-core`). The backend decodes the rest with what its platform has.

**What follows from that:**

- The layout is right at once and the same on all platforms, also before a browser or a thread has decoded anything. Nothing on the page moves when the picture comes.
- What is no PNG or JPEG, or claims to be too large, is refused before the platform sees it, by the same rule everywhere. So a GIF or an SVG shows nothing on any platform, and the decoders of other formats are out of reach of a hostile file.
- Only what follows the header can still turn out to be damaged later. Then the Image is nothing by nature from that moment on, and its root is not current until this is known.

**The alternatives.** To ask the backend for the size, as for a Label, means to decode in the turn or to lay out twice, and on the web always twice. A decoder in the core would make each program larger, and the web would have two.

**Two small libraries** read the headers: `imagesize` (MIT), of which only the parts for PNG and JPEG are built, and `kamadak-exif` (BSD-2-Clause) for the orientation. Neither decodes a pixel or needs an operating system.

**Limits.** At most 32,767 pixels on a side, which is what cairo can address, and 100,000,000 in all, which are 400 MB in memory. That is above what cameras of today store, and a file of some bytes that claims more costs nothing.

**A thread for large ones.** Up to 300,000 pixels are decoded in the turn, so that a logo is there when its window opens; larger ones on another thread. Measured with libpng and libjpeg-turbo through Pillow on an Ampere Neoverse-N1, while other work ran, with a picture like a photo:

| Pixels | PNG | JPEG |
|---|---|---|
| 256 x 256 | 3 ms | 1 ms |
| 1,000 x 1,000 | 39 ms | 13 ms |
| 8,000 x 8,000 | 1,550 ms | 400 ms |

An Image shows nothing while its file is decoded.

**Decoded once.** A hundred rows of a List with the same PNG of 256 by 256 pixels would take 300 ms and 26 MB. So Images that show the same bytes share what the platform has made of them, wherever these bytes come from: the function for a row of a List that says `data(include_bytes!(...))` copies them for each row. Two files count as the same if all their bytes are, for which a hash of both ends finds the candidates. When the last Image lets go, the memory is given back; nothing is kept for later.

**The orientation** of a JPEG in its EXIF data counts, as in every browser. GTK4 leaves it to the program, so the core turns the pixels there. Colour profiles are up to the platform.

**The size by nature is also the smallest width `auto`,** as CSS has it for `<img>`. So a logo beside a long text does not get smaller, and a photo that is to give way to its window needs `width(0)` and `grow` in a Row. The other choice, 0, would have pressed each icon together that shares a Row with a text.

**The web** has a `blob:` address for each file. A page whose Content Security Policy does not allow `blob:` for `img-src` shows no Images, and the inspection calls them broken. The size comes from two elements without content next to the `<img>`, as CSS would give an `<img>` with only a `height` another width than the other platforms have.
