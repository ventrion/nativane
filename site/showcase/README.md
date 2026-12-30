# Applications to look at

Two applications of real size, made with Nativane. The website shows them, and their source is meant to be read.

- **Fieldbook** ([src/bin/fieldbook](src/bin/fieldbook/main.rs)): a field guide to the birds of the north, with a diary of those that were seen. Tables that sort and filter, pictures, tabs, menus, a dialog with a form, a file to export.
- **Tremor** ([src/bin/tremor](src/bin/tremor/main.rs)): all 89,878 earthquakes of magnitude 5 and more from 1973 to 2026 in one table, and a map that is drawn anew for each letter of the filter.

```sh
cargo run --release -p nativane-showcase --bin fieldbook
cargo run --release -p nativane-showcase --bin tremor
```

`scripts/site-showcase.sh` takes their pictures on GTK4 and records Tremor, `.github/workflows/site-pictures.yml` takes those of Windows and macOS, and `publish.py` makes the files of the website of them.

Each letter that is typed into Tremor goes through all earthquakes, fills the table and draws the map again. On Linux (4 cores of an Ampere Neoverse-N1, GTK 4.18 on a virtual display that draws in software) that took 65 to 90 ms, from the command `nativane set-value` to its answer, on 2026-12-30: `scripts/site-showcase.sh --record` prints it for each step.

## Where the data and pictures are from

- **The plates** are by the brothers Magnus, Wilhelm and Ferdinand von Wright (1805 to 1906), from *Svenska fåglar*. They are in the public domain and come from Wikimedia Commons, each marked as such there; the list is below. `plates.py` puts them on paper of one colour.
- **The sightings** and their places are invented. The descriptions were written for this application.
- **The earthquakes** are the catalogue of the U.S. Geological Survey, which is in the public domain: `https://earthquake.usgs.gov/fdsnws/event/1/`, fetched on 2026-12-30. `quakes.py` packs them.
- **The coasts** are those of [Natural Earth](https://www.naturalearthdata.com/), 1:110 million, in the public domain.

| Plate | Bird | File on Wikimedia Commons |
|---|---|---|
| 00 | Eurasian Skylark | [Alauda arvensis.jpg](https://commons.wikimedia.org/wiki/File:Alauda_arvensis.jpg) |
| 02 | Lapland Longspur | [Calcarius lapponicus m.jpg](https://commons.wikimedia.org/wiki/File:Calcarius_lapponicus_m.jpg) |
| 03 | Common Linnet | [Carduelis cannabina 2.jpg](https://commons.wikimedia.org/wiki/File:Carduelis_cannabina_2.jpg) |
| 04 | European Goldfinch | [Carduelis carduelis 2.jpg](https://commons.wikimedia.org/wiki/File:Carduelis_carduelis_2.jpg) |
| 06 | European Greenfinch | [Carduelis chloris m.jpg](https://commons.wikimedia.org/wiki/File:Carduelis_chloris_m.jpg) |
| 07 | Common Redpoll | [Carduelis flammea 3.jpg](https://commons.wikimedia.org/wiki/File:Carduelis_flammea_3.jpg) |
| 08 | Twite | [Carduelis flavirostris 2.jpg](https://commons.wikimedia.org/wiki/File:Carduelis_flavirostris_2.jpg) |
| 10 | Eurasian Siskin | [Carduelis spinus m.jpg](https://commons.wikimedia.org/wiki/File:Carduelis_spinus_m.jpg) |
| 11 | Common Rosefinch | [Carpodacus erythrinus.jpg](https://commons.wikimedia.org/wiki/File:Carpodacus_erythrinus.jpg) |
| 12 | Black Guillemot | [Cepphus grylle.jpg](https://commons.wikimedia.org/wiki/File:Cepphus_grylle.jpg) |
| 13 | Stock Dove | [Columba oenas 2.jpg](https://commons.wikimedia.org/wiki/File:Columba_oenas_2.jpg) |
| 14 | Western Jackdaw | [Corvus monedula 2.jpg](https://commons.wikimedia.org/wiki/File:Corvus_monedula_2.jpg) |
| 15 | Black Woodpecker | [Dryocopus martius.jpg](https://commons.wikimedia.org/wiki/File:Dryocopus_martius.jpg) |
| 18 | Yellowhammer | [Emberiza citrinella m.jpg](https://commons.wikimedia.org/wiki/File:Emberiza_citrinella_m.jpg) |
| 19 | Ortolan Bunting | [Emberiza hortulana 1.jpg](https://commons.wikimedia.org/wiki/File:Emberiza_hortulana_1.jpg) |
| 21 | Common Reed Bunting | [Emberiza schoeniclus.jpg](https://commons.wikimedia.org/wiki/File:Emberiza_schoeniclus.jpg) |
| 23 | Merlin | [Falco aesalon male.jpg](https://commons.wikimedia.org/wiki/File:Falco_aesalon_male.jpg) |
| 24 | Gyrfalcon | [Falco rusticolus f.jpg](https://commons.wikimedia.org/wiki/File:Falco_rusticolus_f.jpg) |
| 25 | Common Kestrel | [Falco tinnunculus m.jpg](https://commons.wikimedia.org/wiki/File:Falco_tinnunculus_m.jpg) |
| 26 | Atlantic Puffin | [Fratercula arctica.jpg](https://commons.wikimedia.org/wiki/File:Fratercula_arctica.jpg) |
| 28 | Common Chaffinch | [Fringilla coelebs m.jpg](https://commons.wikimedia.org/wiki/File:Fringilla_coelebs_m.jpg) |
| 31 | Brambling | [Fringilla montifringilla m.jpg](https://commons.wikimedia.org/wiki/File:Fringilla_montifringilla_m.jpg) |
| 32 | Red Crossbill | [Loxia curvirostra.jpg](https://commons.wikimedia.org/wiki/File:Loxia_curvirostra.jpg) |
| 33 | Parrot Crossbill | [Loxia pytyopsittacus, male.jpg](https://commons.wikimedia.org/wiki/File:Loxia_pytyopsittacus,_male.jpg) |
| 34 | Woodlark | [Lullula arborea.jpg](https://commons.wikimedia.org/wiki/File:Lullula_arborea.jpg) |
| 36 | Corn Bunting | [Miliaria calandra.jpg](https://commons.wikimedia.org/wiki/File:Miliaria_calandra.jpg) |
| 37 | Spotted Nutcracker | [Nucifraga caryocatactes.jpg](https://commons.wikimedia.org/wiki/File:Nucifraga_caryocatactes.jpg) |
| 38 | Eurasian Golden Oriole | [Oriolus oriolus.jpg](https://commons.wikimedia.org/wiki/File:Oriolus_oriolus.jpg) |
| 39 | Grey-headed Chickadee | [Parus cinctus.jpg](https://commons.wikimedia.org/wiki/File:Parus_cinctus.jpg) |
| 41 | House Sparrow | [Passer domesticus m.jpg](https://commons.wikimedia.org/wiki/File:Passer_domesticus_m.jpg) |
| 42 | Eurasian Tree Sparrow | [Passer montanus 2.jpg](https://commons.wikimedia.org/wiki/File:Passer_montanus_2.jpg) |
| 43 | Siberian Jay | [Perisoreus infaustus.jpg](https://commons.wikimedia.org/wiki/File:Perisoreus_infaustus.jpg) |
| 44 | Eurasian Magpie | [Pica pica.jpg](https://commons.wikimedia.org/wiki/File:Pica_pica.jpg) |
| 45 | Grey-headed Woodpecker | [Picus canus 2.jpg](https://commons.wikimedia.org/wiki/File:Picus_canus_2.jpg) |
| 46 | Pine Grosbeak | [Pinicola enucleator.jpg](https://commons.wikimedia.org/wiki/File:Pinicola_enucleator.jpg) |
| 48 | Snow Bunting | [Plectrophenax nivalis 1.jpg](https://commons.wikimedia.org/wiki/File:Plectrophenax_nivalis_1.jpg) |
| 50 | European Golden Plover | [Pluvialis apricaria 2.jpg](https://commons.wikimedia.org/wiki/File:Pluvialis_apricaria_2.jpg) |
| 53 | Eurasian Bullfinch | [Pyrrhula pyrrhula male.jpg](https://commons.wikimedia.org/wiki/File:Pyrrhula_pyrrhula_male.jpg) |
| 55 | Common Starling | [Sturnus vulgaris m.jpg](https://commons.wikimedia.org/wiki/File:Sturnus_vulgaris_m.jpg) |
| 57 | Greater White-fronted Goose | [Svenska Fåglar (Anser albifrons).jpg](https://commons.wikimedia.org/wiki/File:Svenska_Fåglar_%28Anser_albifrons%29.jpg) |
| 58 | Greylag Goose | [Svenska Fåglar (Anser anser).jpg](https://commons.wikimedia.org/wiki/File:Svenska_Fåglar_%28Anser_anser%29.jpg) |
| 59 | Pink-footed Goose | [Svenska Fåglar (Anser brachyrhynchus).jpg](https://commons.wikimedia.org/wiki/File:Svenska_Fåglar_%28Anser_brachyrhynchus%29.jpg) |
| 60 | Lesser White-fronted Goose | [Svenska Fåglar (Anser erythropus).jpg](https://commons.wikimedia.org/wiki/File:Svenska_Fåglar_%28Anser_erythropus%29.jpg) |
| 61 | Bean Goose | [Svenska Fåglar (Anser fabalis).jpg](https://commons.wikimedia.org/wiki/File:Svenska_Fåglar_%28Anser_fabalis%29.jpg) |
| 62 | Common Pochard | [Svenska Fåglar (Aythya ferina).jpg](https://commons.wikimedia.org/wiki/File:Svenska_Fåglar_%28Aythya_ferina%29.jpg) |
| 63 | Brent Goose | [Svenska Fåglar (Branta bernicla).jpg](https://commons.wikimedia.org/wiki/File:Svenska_Fåglar_%28Branta_bernicla%29.jpg) |
| 64 | Barnacle Goose | [Svenska Fåglar (Branta leucopsis).jpg](https://commons.wikimedia.org/wiki/File:Svenska_Fåglar_%28Branta_leucopsis%29.jpg) |
| 65 | Red-breasted Goose | [Svenska Fåglar (Branta ruficollis).jpg](https://commons.wikimedia.org/wiki/File:Svenska_Fåglar_%28Branta_ruficollis%29.jpg) |
| 66 | Whooper Swan | [Svenska Fåglar (Cygnus cygnus).jpg](https://commons.wikimedia.org/wiki/File:Svenska_Fåglar_%28Cygnus_cygnus%29.jpg) |
| 67 | Garden Warbler | [Sylvia borin.jpg](https://commons.wikimedia.org/wiki/File:Sylvia_borin.jpg) |
| 68 | Lesser Whitethroat | [Sylvia curruca.jpg](https://commons.wikimedia.org/wiki/File:Sylvia_curruca.jpg) |
| 69 | Mistle Thrush | [Turdus viscivorus.jpg](https://commons.wikimedia.org/wiki/File:Turdus_viscivorus.jpg) |
| 70 | Common Murre | [Uria aalge.jpg](https://commons.wikimedia.org/wiki/File:Uria_aalge.jpg) |
