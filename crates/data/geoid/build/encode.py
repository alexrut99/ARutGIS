"""Writes a geoid grid file as rustgis_data::geoid::GeoidGrid::decode reads it.

Usage: encode.py N.npy out.geoid
"""
import numpy as np, zlib, struct, sys
from grid import LAT_N, LON_W
N=np.load(sys.argv[1]); out=sys.argv[2]
rows,cols=N.shape
mm=np.round(N*1000).astype(np.int64)
d=np.empty_like(mm)
d[:,1:]=mm[:,1:]-mm[:,:-1]
d[0,0]=0; d[1:,0]=mm[1:,0]-mm[:-1,0]
assert np.abs(d).max()<32767, np.abs(d).max()
raw=d.astype('<i2').tobytes()
hdr=b'RGGEOID1'+struct.pack('<6i',LAT_N*60,LON_W*60,1,rows,cols,int(mm[0,0]))
open(out,'wb').write(hdr+zlib.compress(raw,9))
print(out, len(hdr)+len(zlib.compress(raw,9)), 'bytes; max delta', np.abs(d[:,1:]).max())
