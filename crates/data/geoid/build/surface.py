"""Geoid heights from the model's disturbing potential at the Earth's surface.

synth writes, for each ellipsoidal height level, T and the free-air gravity anomaly on the grid.
At each point they are interpolated (quadratic, in height) to the surface, h = H + N (N from
EGM2008, near enough for the height), and

    zeta = T / gamma(H)                         (Bruns, at the surface: the height anomaly)
    N    = zeta + (dg - 2 pi G rho H) H / gbar  (the Bouguer correction from zeta to N)
           + N0                                 (EGM2008's zero-degree term, -0.41 m)

The model is not evaluated inside the topography, where its degree-11000 series diverges.

Usage: surface.py levels_prefix topography.bin egm2008.npy out.npy
"""
import sys
import numpy as np
from grid import LAT_N, STEP

pre, topo, egm, out = sys.argv[1:5]
LEVELS = [-100 + 250 * k for k in range(12)]


def read(path):
    with open(path, 'rb') as f:
        h = f.readline().split()
        return np.frombuffer(f.read(), '<f8').reshape(-1, int(h[0]), int(h[1]))


T = np.array([read(f'{pre}.{l}')[0] for l in LEVELS])
G = np.array([read(f'{pre}.{l}')[1] for l in LEVELS])
H = read(topo)[0]
E = np.load(egm)
lat = LAT_N - np.arange(H.shape[0]) * STEP
sp = np.sin(np.radians(lat))[:, None]
e2, a, f, m = 0.00669437999014, 6378137.0, 1 / 298.257223563, 0.00344978600308
g0 = 9.7803253359 * (1 + 0.00193185265241 * sp**2) / np.sqrt(1 - e2 * sp**2)


def gamma(h):
    return g0 * (1 - 2 * h / a * (1 + f + m - 2 * f * sp**2) + 3 * h**2 / a**2)


ht = H + E
L = np.array(LEVELS, float)
k = np.clip(np.round((ht - L[0]) / 250).astype(int), 1, len(L) - 2)
x = (ht - L[k]) / 250.0
ii, jj = np.indices(H.shape)


def at_surface(A):
    y0, y1, y2 = A[k - 1, ii, jj], A[k, ii, jj], A[k + 1, ii, jj]
    return y1 + 0.5 * x * (y2 - y0) + 0.5 * x * x * (y2 - 2 * y1 + y0)


zeta = at_surface(T) / gamma(H)
N = zeta + (at_surface(G) - 2 * np.pi * 6.67428e-11 * 2670.0 * H) * H / gamma(H / 2) - 0.41
np.save(out, N)
D = N - E
print('N %.3f to %.3f; minus EGM2008: mean %.3f std %.3f' % (N.min(), N.max(), D.mean(), D.std()))
