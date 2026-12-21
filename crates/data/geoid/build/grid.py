"""The grid both geoid files are on: 21°N to 5°N, 97°E to 106°E, every arc-minute."""
LAT_N, LAT_S, LON_W, LON_E = 21, 5, 97, 106
STEP = 1 / 60
ROWS = round((LAT_N - LAT_S) / STEP) + 1
COLS = round((LON_E - LON_W) / STEP) + 1
