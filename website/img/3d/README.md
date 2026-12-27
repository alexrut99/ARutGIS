# The city's data

`city.bin`, `city-names.json` and `city-ground*.webp` hold central Bangkok, 4.4 × 4.4 km, for
`js/city.js`. They are made from the 2026-12-16.0 release of [Overture Maps](https://overturemaps.org)
(buildings, building parts, water, land use, roads) and are available under the
[Open Database License](https://opendatacommons.org/licenses/odbl/1-0/):
© OpenStreetMap contributors, Overture Maps Foundation, Microsoft; Google Open Buildings and
Google Open Buildings 2.5D Temporal, 2023 (CC BY 4.0).

- 113 buildings have a height in the data and 6,029 a number of storeys (taken as 3.4 m each). For
  23,158 more it is the upper quartile of Google's 2.5D heights inside the outline, as the app's
  3D Buildings tool reads it. The last 839 have none: theirs is a guess from the size of the
  footprint. The page says which when a building is tapped. A height of more than 7 m a storey is taken as a mistake and the storeys used.
- `city.bin` is zlib-packed: the number of buildings and of corner steps (32-bit), then 16-bit
  numbers, all low bytes before all high bytes, a column at a time: corners, height, base,
  where the height is from (0 height, 1 storeys, 2 Google 2.5D, 3 a guess), number in `city-names.json`, change
  in x and y of the first corner, then x and y steps between corners. Lengths are decimetres.
- `city-ground.webp` holds water in red, parks in green and roads in blue. The part of Taksin
  Bridge's road that is off the ground is left out, as the bridge itself stands there.

Taksin Bridge and the BTS Silom Line are built in `js/bridge.js`:

- From the map data: the centre lines of both carriageways and of the railway, and where the bridge
  begins and ends on land.
- From [Ramkhamhaeng University Library](https://www.lib.ru.ac.th/journal/bangkok/kingtaksin.html):
  two bridges 15 m apart, river spans of 66 + 92 + 66 m, each 12.85 m wide with three lanes of
  3.25 m and a footway of 1.6 m, and 12 m clear above the water.
- Estimated: the depth and curve of the girders, the shape of the piers, the spacing of those on
  land, the street lamps, and the railway's height, width and piers.

## The scene round Rama VIII Bridge

`rama8.bin`, `rama8-names.json` and `rama8-ground*.webp` are the same, 4.4 × 4.4 km further up the
river, from the same sources. 987 buildings there have a guessed height. `rama8-roads.json` has the
raised roads and the MRT Blue Line as [name, lanes, then x, y and height of each point], in metres
from the north-west corner; where they run is from the map data, and the heights are estimated from
the distance to where each meets the ground. The bridges are built in `js/rama8.js`:

- Rama VIII: [475 m long, a river span of 300 m, an upside-down Y of 160 m, 28 pairs of cables over
  the river and 28 behind, 10.4 m clear](https://en.wikipedia.org/wiki/Rama_VIII_Bridge); [29.2 m
  wide with 5.3 m footways, and a golden lotus bud on
  top](https://www.roadsbridges.com/bridges/article/10583098/soaring-on-the-feet-of-an-elephant).
- [Phra Pin-klao and Krung Thon](https://www.lib.ru.ac.th/journal2/?p=18449): 83 + 110 + 83 m,
  26.6 m wide and 11.5 m clear; six steel trusses of 366 m together, 7.5 m clear.
- Estimated: where the cables are fixed, where the pylon's legs meet, the outline of the trusses,
  the width of Krung Thon Bridge, girders, piers and lamps.

## The scenes round the other bridges

`bhumibol`, `kanchana` and `phut` are three more areas of 4.4 × 4.4 km in the same form and from the
same sources. `*-roads.json` also has the centre lines of the big bridges as `main`.

`js/bhumibol.js`:

- Bhumibol 1 and 2: [river spans of 326 and 398 m, 582 and 702 m
  together](https://www.thansettakij.com/property/107581); [diamond-shaped pylons of 173 and 164 m,
  seven lanes, 50 m above the water](https://en.wikipedia.org/wiki/Bhumibol_Bridge). That the taller
  pylons are those of the longer bridge is assumed.
- Rama IX: [782 m with a span of 450 m, 33 m wide, 41 m clear, pylons of 87 m and four sets of 17
  cables](https://www.lib.ru.ac.th/journal2/?p=18449).
- Thotsamarachan: [the same span and clearance, 42 m wide, eight lanes, pylons of 87 m in
  pairs](https://www.thaipbs.or.th/now/content/2176).
- Estimated: the number of cables of Bhumibol and Thotsamarachan, the width of Bhumibol, how the
  pylons' legs lean, spires, piers and lamps.

`js/kanchana.js`: Kanchanaphisek has [a span of 500 m, a width of 36.7 m, A-shaped pylons of 187.6 m
and 168 cables](https://www.researchgate.net/publication/233494043_Kanchanapisek_Bridge_Over_the_Chao_Phraya_River_Thailand).
Estimated: the spread of the legs, cross-beams, the spires' shape, the cables' colour, and piers.

`js/phut.js`:

- Memorial Bridge: [229.76 m long, 16.68 m wide, 7.3 m
  clear](https://museumlinks.museumsiam.org/view-resource.php?l_id=73), with a longest span of 78 m.
- Phra Pok Klao: [two bridges 13.2 m wide and 15 m apart, 56 + 100 + 56 m, 8.9 m
  clear](https://www.lib.ru.ac.th/journal2/?p=18449).
- Estimated: the outline and colour of the trusses, the pier houses, the ramps, and the garden
  between the two bridges.

`js/temples.js` builds the temples and palaces of the old town in the `phut` scene. The generic
buildings they stand in for are left out of `phut.bin`. `phut-temples.json` has where each stands as
[x, y, length, width, angle], from the map data, and the outlines of the palace wall, the cloister
and the Golden Mount.

- Published heights: [Wat Arun's great prang 81.85 m](https://mgronline.com/travel/detail/9660000012697);
  [Wat Pho's four great chedis 42 m each, in green, white, yellow and dark
  blue](https://www.watpho.com/en/architecture/detail/262); [the Golden Mount 76.5 m with 344
  steps](https://www.thaizer.com/golden-mount-and-wat-saket-bangkok/), where others give 77 to 80;
  [Loha Prasat 36 m with 24, 12 and 1 spires](https://en.wikipedia.org/wiki/Wat_Ratchanatdaram);
  [the Giant Swing 21.15 m](https://en.wikipedia.org/wiki/Giant_Swing); Phra Suwannachedi 16 m.
- [The colours of the eight prangs, the gold chedi and the ubosot's
  roof](https://en.wikipedia.org/wiki/Wat_Phra_Kaew) are as described there.
- Estimated: every other height, the shape of each storey, roofs, colours and ornament.
