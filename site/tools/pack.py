# SPDX-FileCopyrightText: 2026 MaxLens contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""model.npz and light.npy (see camera.py) to what the page loads.
<blender's python> site/tools/pack.py <dir>   → model.bin and light.ppm"""
import gzip, sys
import numpy as np
D = sys.argv[1]; z = np.load(D + '/model.npz'); off = z['off']; V = []; T = []
lo = z['s_pos'].min(0); hi = z['s_pos'].max(0); L = float((hi - lo).max()); base = 0
for k in 'sg':
    p = np.round((z[k + '_pos'] - lo) / L * 65535).astype(np.int64)
    # Blender is Z up: (x, y, z) becomes (x, z, -y)
    p = np.stack([p[:, 0], p[:, 2], round((hi - lo)[1] / L * 65535) - p[:, 1]], 1); n = z[k + '_nrm'][:, [0, 2, 1]] * [1, 1, -1]
    row = np.concatenate([z[k + '_part'][:, None], p, np.round(n * 127).astype(np.int64), np.round(np.clip(z[k + '_uv'], 0, 1) * 65535).astype(np.int64), np.round(z[k + '_rough'] * 255).astype(np.int64)[:, None]], 1)
    u, inv = np.unique(row, axis=0, return_inverse=True); t = inv.reshape(-1)[z[k + '_tri']]; t = t[(t[:, 0] != t[:, 1]) & (t[:, 1] != t[:, 2]) & (t[:, 0] != t[:, 2])]
    t = np.stack([np.roll(r, -int(r.argmin())) for r in t]); t = t[np.lexsort((t[:, 1], t[:, 0]))]; V.append(u); T.append(t + base); base += len(u)
v = np.concatenate(V); t = np.concatenate(T); assert len(v) < 65536
def planes(a, kind):
    o = []
    for c in range(a.shape[1]): d = np.diff(a[:, c].astype(np.int64), prepend=0).astype(kind); b = d.view(np.uint8).reshape(len(d), -1); o += [b[:, i].tobytes() for i in range(b.shape[1])]
    return b''.join(o)
s = hi - lo; raw = np.array([len(v), t.size, T[0].size, len(off)], np.uint32).tobytes() + (np.array([s[0], s[2], s[1]]) / L).astype(np.float32).tobytes() + (np.stack([off[:, 0], off[:, 2], -off[:, 1]], 1) / L).astype(np.float32).tobytes()
raw += planes(v[:, 1:4], np.uint16) + planes(v[:, 4:7], np.uint8) + planes(v[:, 7:9], np.uint16) + planes(v[:, :1], np.uint16) + planes(v[:, 9:], np.uint8) + planes(t.reshape(-1, 1), np.uint16)
b = gzip.compress(raw, 9, mtime=0); open(D + '/model.bin', 'wb').write(b); print('vertices', len(v), 'triangles', len(t), 'parts', len(off), 'bytes', len(b))
x = np.maximum(np.load(D + '/light.npy'), 0) * 1.5; y = x @ [.2126, .7152, .0722]; m = (1 + y / 9) / (1 + y); x = x * m[..., None]; x = np.where(x <= .0031308, x * 12.92, 1.055 * np.clip(x, 1e-9, 1) ** (1 / 2.4) - .055)
i = (np.clip(x, 0, 1) * 255 + .5).astype(np.uint8); open(D + '/light.ppm', 'wb').write(b'P6\n%d %d\n255\n' % (i.shape[1], i.shape[0]) + i.tobytes())
