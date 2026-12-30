# An application to look at

An application of real size, made with Nativane. The website shows it, and its source is meant to be read.

**Tremor** ([src/bin/tremor](src/bin/tremor/main.rs)) has all 89,878 earthquakes of magnitude 5 and more from 1973 to 2026 in one table, and a map that is drawn anew for each letter of the filter.

```sh
cargo run --release -p nativane-showcase
```

`scripts/site-showcase.sh` takes its pictures on GTK4 and records it, `.github/workflows/site-pictures.yml` takes those of Windows and macOS, `publish.py` makes the files of the website of them, and `sky.py` draws the light at the top of the front page from the same earthquakes.

Each letter that is typed into Tremor goes through all earthquakes, fills the table and draws the map again. On Linux (4 cores of an Ampere Neoverse-N1, GTK 4.18 on a virtual display that draws in software) that took 65 to 90 ms, from the command `nativane set-value` to its answer, on 2026-12-30: `scripts/site-showcase.sh --record` prints it for each step.

## Where the data are from

- **The earthquakes** are the catalogue of the U.S. Geological Survey, which is in the public domain: `https://earthquake.usgs.gov/fdsnws/event/1/`, fetched on 2026-12-30. `quakes.py` packs them.
- **The coasts** are those of [Natural Earth](https://www.naturalearthdata.com/), 1:110 million, in the public domain.
