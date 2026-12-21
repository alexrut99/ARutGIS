# Geoid grids for Thailand

The two files here are the geoid grids `rustgis_data::geoid` builds into the app: geoid heights N
(metres above the WGS 84 ellipsoid) every arc-minute from 21°N to 5°N and 97°E to 106°E, 961 rows
of 541 points, in the tide-free system with EGM2008's zero-degree term (−0.41 m). The tools
Geoid Heights, Convert Raster Heights and Geoid Grid read them.

| File | Model | Size |
|---|---|---|
| `whu-casm-ugm2025-th.geoid` | WHU-CASM-UGM2025, degree and order 11000 (about 1.85 km) | 454 kB |
| `egm2008-th.geoid` | EGM2008, degree 2190 (about 9 km) | 250 kB |

The format: `RGGEOID1`, then six little-endian `i32`s (the first row's latitude and the first
column's longitude in arc-minutes, the step in arc-minutes, rows, columns, and N of the first
point in millimetres), then zlib-compressed little-endian `i16`s: N in millimetres, each row's
first point as the change from the row above's first, every other point as the change from the
point to its west (`GeoidGrid::decode`).

## WHU-CASM-UGM2025

Liu, Cong; Wang, Zhengtao; Jiang, Tao (2026): *WHU-CASM-UGM2025 The combined global gravity field
model up to degree and order 11000.* GFZ Data Services. <https://doi.org/10.5880/icgem.2026.002>,
CC BY 4.0. The coefficients are ICGEM's `WHU-CASM-UGM2025_11000.gfc` (60,516,501 coefficients,
GM 3.986004415e14, R 6378136.3 m, zero tide).

The model's notes say its series diverges inside the masses, and should be used on or above the
Earth's surface. Evaluated on the ellipsoid under a mountain, as the usual "height anomaly on the
ellipsoid plus a Bouguer term" geoid is, degree 11000 leaves bumps of tens of centimetres on the
peaks (0.4 m on Doi Inthanon). So the grid is made at the surface:

1. `synth.rs` (`rustc -C opt-level=3 synth.rs`) synthesizes the disturbing potential T and the
   free-air gravity anomaly Δg = GM/r² Σ (n−1)(R/r)ⁿ … on the grid at 12 ellipsoidal heights,
   −100 m to 2650 m every 250 m, to degree and order 11000. The WGS 84 normal field is taken off
   the even zonal terms C2,0 to C20,0; C2,0 is made tide-free (+4.1736e-9); the zero-degree term
   is left out. The fully normalized Legendre functions are built for each order by the recursion over the degree,
   starting from the sectoral term kept as a mantissa and a power of two, so they don't underflow;
   for degrees to 11000 at 5°, 13°, 21° and 60° they meet Σₘ P̄ₙₘ² = 2n + 1 to 4e-13. About 45
   minutes on 4 cores.

   ```text
   synth WHU-CASM-UGM2025_11000_new.gfc 11000 21 5 97 106 0.016666666666666666 lv 1 -100,150,400,650,900,1150,1400,1650,1900,2150,2400,2650
   ```

2. `topography.py` averages Copernicus GLO-90 (`copernicus-dem-90m` on AWS Open Data, heights
   above EGM2008) over the arc-minute around each point, the sea and negative heights 0.
3. `egm2008.py` takes NGA's EGM2008 geoid heights at the grid's points from GeographicLib's
   `egm2008-1.pgm` (also the EGM2008 file here).
4. `surface.py` interpolates T and Δg in height (quadratically, between the three nearest levels)
   to each point's surface, h = H + N (N from EGM2008, close enough for the height), and takes
   the height anomaly by Bruns' formula, ζ = T / γ(H), then the geoid height
   N = ζ + (Δg − 2πGρH) H / γ̄ + N₀, with ρ = 2670 kg/m³, γ̄ the normal gravity halfway up,
   and N₀ = −0.41 m, EGM2008's zero-degree term.
5. `encode.py` writes the file.

### Checks

- The same programs run on EGM2008's coefficients (degree 2190) give NGA's EGM2008 grid back:
  over the 20,000 five-minute points of the area, 1.6 mm standard deviation below 50 m of height
  (NGA's grid is rounded to 3 mm), 7 mm from 50 to 500 m, 2.3 cm from 500 to 1000 m and 4.6 cm
  above (NGA's topographic correction was made from its own 5′ heights).
- WHU-CASM-UGM2025 minus EGM2008 over the grid: mean 0.000 m, standard deviation 0.17 m,
  −1.29 m to +0.95 m; 0.12 m below 50 m of height and 0.27 m above 500 m.
- Bangkok −31.41 m (EGM2008 −31.48 m), Chiang Mai −39.43 m (−39.41 m), Doi Inthanon
  −39.07 m (−38.93 m), Phuket −25.43 m (−25.64 m), Hat Yai −15.58 m (−15.47 m).
- No public GNSS-levelling points for Thailand were at hand to test either model against.

Rebuilding from the same inputs gives the same bytes:
`8d4d905d8b61b7b1268f499bcb009e021226893f4efd96313dc0e4df918efbf6` (WHU-CASM-UGM2025) and
`b6d684db155068e05865f782cfe55283882b30651e3e9133f8d547b36ef080f5` (EGM2008), SHA-256.

## EGM2008

Pavlis, N. K., Holmes, S. A., Kenyon, S. C., Factor, J. K. (2012): The development and evaluation
of the Earth Gravitational Model 2008 (EGM2008). J. Geophys. Res., 117, B04406. NGA's geoid
heights (tide-free, zero-degree term −0.41 m), as GeographicLib's `egm2008-1.pgm` gives them
(3 mm steps), at the grid's points, unchanged.
