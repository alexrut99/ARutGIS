"""NGA's EGM2008 geoid heights from GeographicLib's egm2008-1.pgm at the grid's points.

Usage: egm2008.py egm2008-1.pgm out.npy
"""
import sys
import numpy as np
import pgm
from grid import LAT_N, LON_W, ROWS, COLS, STEP

g = pgm.load(sys.argv[1])
N = np.array([[pgm.value(g, LAT_N - i * STEP, LON_W + j * STEP) for j in range(COLS)] for i in range(ROWS)])
np.save(sys.argv[2], N)
print('EGM2008', N.min(), N.max())
