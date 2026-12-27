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
