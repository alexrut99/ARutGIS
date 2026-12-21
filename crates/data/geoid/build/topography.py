"""Mean heights above sea level over each arc-minute around the grid's points, from Copernicus
GLO-90 (copernicus-dem-90m on AWS Open Data), sea and missing tiles 0, negative heights 0.

Usage: topography.py tiles_dir out.bin
"""
import numpy as np, tifffile, glob, os, sys
# mosaic lat 4..22 (pixel centres top-down), lon 96..107, 3" pixels; missing=0
LAT_TOP, LAT_BOT, LON_W, LON_E = 22, 4, 96, 107
R = 1200
H = np.zeros(((LAT_TOP-LAT_BOT)*R, (LON_E-LON_W)*R), dtype=np.float32)
for p in glob.glob(os.path.join(sys.argv[1], '*.tif')):
    b = os.path.basename(p)
    la = int(b.split('_N')[1][:2]); lo = int(b.split('_E')[1][:3])
    with tifffile.TiffFile(p) as t:
        pg = t.pages[0]
        a = pg.asarray().astype(np.float32)
        tp = pg.tags.get('ModelTiepointTag').value; sc = pg.tags.get('ModelPixelScaleTag').value
    if a.shape != (R, R):
        # higher latitudes have fewer columns; not expected here
        print('shape', b, a.shape, file=sys.stderr); continue
    # pixel (0,0) top-left corner at tp[3],tp[4]; centre = corner + half
    top_centre = tp[4] - sc[1]/2
    r0 = int(round((LAT_TOP - top_centre) * R)); c0 = int(round(((tp[3] + sc[0]/2) - LON_W) * R))
    H[r0:r0+R, c0:c0+R] = np.where(np.isfinite(a), a, 0)
np.maximum(H, 0, out=H)
print('mosaic done', file=sys.stderr)
from grid import LAT_N as lat_n, LAT_S as lat_s, LON_W as lon_w, LON_E as lon_e, STEP as step
out = sys.argv[2]
nlat = round((lat_n-lat_s)/step)+1; nlon = round((lon_e-lon_w)/step)+1
half = round(step*R/2)  # pixels each side
# integral image
I = np.zeros((H.shape[0]+1, H.shape[1]+1), dtype=np.float64)
I[1:,1:] = np.cumsum(np.cumsum(H, axis=0, dtype=np.float64), axis=1)
res = np.zeros((nlat, nlon))
for i in range(nlat):
    lat = lat_n - i*step
    rc = (LAT_TOP - lat) * R  # fractional row index of node (pixel centre index)
    r0 = int(round(rc)) - half; r1 = int(round(rc)) + half  # [r0, r1)
    for j in range(nlon):
        lon = lon_w + j*step
        cc = (lon - LON_W) * R
        c0 = int(round(cc)) - half; c1 = int(round(cc)) + half
        s = I[r1, c1] - I[r0, c1] - I[r1, c0] + I[r0, c0]
        res[i, j] = s / ((r1-r0)*(c1-c0))
with open(out, 'wb') as f:
    f.write(f"{nlat} {nlon} {lat_n} {lon_w} {step}\n".encode()); f.write(res.astype('<f8').tobytes())
print('max H', res.max(), file=sys.stderr)
