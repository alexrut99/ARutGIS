"""Reads GeographicLib's geoid grids (.pgm), such as egm2008-1.pgm: NGA's EGM2008 geoid heights."""
import struct


def load(path):
    with open(path, 'rb') as f:
        f.readline()  # P5
        off = scale = None
        while True:
            line = f.readline().decode()
            if line.startswith('#'):
                if 'Offset' in line:
                    off = float(line.split()[-1])
                if 'Scale' in line:
                    scale = float(line.split()[-1])
                continue
            w, h = map(int, line.split())
            break
        f.readline()  # maxval
        return w, h, off, scale, f.read()


def value(grid, lat, lon):
    """The value at a grid point (lat, lon on the grid's own step)."""
    w, h, off, scale, data = grid
    step = 360 / w
    i = round((90 - lat) / step)
    j = round((lon % 360) / step)
    v = struct.unpack('>H', data[2 * (i * w + j):2 * (i * w + j) + 2])[0]
    return off + scale * v
