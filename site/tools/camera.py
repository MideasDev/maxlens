# SPDX-FileCopyrightText: 2026 MaxLens contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""The camera of the front page, made from scratch: no brand, but every piece a film camera has. Centimetres.
blender -b --factory-startup -P site/tools/camera.py -- <out dir> [samples] [preview.png] [explode] [cut]
Writes model.npz (geometry) and light.npy (baked light); pack.py turns them into what the page loads.
With `glb` in place of the samples it writes camera.glb, the file to try MaxLens with."""
import bpy, bmesh, math, random, sys
import numpy as np
from mathutils import Vector, Matrix
A = sys.argv[sys.argv.index('--') + 1:]
OUT, GLB = A[0], A[1:2] == ['glb']; SAMPLES = int(A[1]) if len(A) > 1 and not GLB else 64
bpy.ops.wm.read_factory_settings(use_empty=True); random.seed(7)
S = bpy.context.scene; pi, tau = math.pi, math.tau

def lin(h): return tuple(((int(h[i:i + 2], 16) / 255) ** 2.2) for i in (0, 2, 4)) + (1,)
MAT = {}
def mat(name, color, rough=.7, metal=0):
    m = bpy.data.materials.new(name); m.use_nodes = True; b = next(n for n in m.node_tree.nodes if n.type == 'BSDF_PRINCIPLED')
    # The light is baked without shine: metal is only metal in the file to try, and on the page.
    b.inputs['Base Color'].default_value = lin(color); b.inputs['Roughness'].default_value = rough; b.inputs['Metallic'].default_value = metal if GLB else 0
    m['rough'] = rough; m['metal'] = metal; MAT[name] = m
for a in [('leather', 'b8622f', .62), ('leather2', '9c4f25', .7), ('steel', 'd5dbdb', .24, 1), ('steel2', 'aab4b5', .34, 1), ('brass', 'e0a948', .28, 1), ('black', '20282b', .42), ('rubber', '161c1e', .78), ('cast', '39474b', .6), ('inner', '2a3437', .85), ('white', 'f4f1e8', .6), ('amber', 'f3a94f', .55), ('teal', '2fb0a8', .55), ('mint', 'a9e2d8', .5), ('red', 'd4573f', .5), ('film', '8a5226', .3), ('mirror', 'cfe3e4', .06, 1), ('mat', 'e8dfcd', .85), ('mat2', 'cfc3ab', .85)]: mat(*a)
mat('glass', '9fd8d6', .03)

PARTS = []  # name, offset
def part(name, x=0, y=0, z=0): PARTS.append((name, (x, y, z))); return len(PARTS) - 1
def put(me, m, p, sharp=32, bevel=0., seg=2):
    me.validate(); o = bpy.data.objects.new(me.name, me); S.collection.objects.link(o); me.materials.clear(); me.materials.append(MAT[m]); o['part'] = p; o['sharp'] = sharp
    if bevel: b = o.modifiers.new('b', 'BEVEL'); b.width = bevel; b.segments = seg; b.limit_method = 'ANGLE'; b.angle_limit = math.radians(40)
    return o
def mesh(v, f, name='m'):
    me = bpy.data.meshes.new(name); me.from_pydata(v, [], f); b = bmesh.new(); b.from_mesh(me); bmesh.ops.recalc_face_normals(b, faces=b.faces); b.to_mesh(me); b.free(); return me
def box(p, m, x0, x1, y0, y1, z0, z1, bevel=0., rot=None):
    v = [(x, y, z) for z in (z0, z1) for y in (y0, y1) for x in (x0, x1)]; me = mesh(v, [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (1, 3, 7, 5), (3, 2, 6, 7), (2, 0, 4, 6)], 'box')
    if rot: c = Vector(((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2)); me.transform(Matrix.Translation(c) @ Matrix.Rotation(rot[0], 4, rot[1]) @ Matrix.Translation(-c))
    return put(me, m, p, bevel=bevel)
def slab(p, m, pts, z0, z1, bevel=0., seg=2):
    """Flat outline pushed up."""
    n = len(pts); v = [(x, y, z0) for x, y in pts] + [(x, y, z1) for x, y in pts]
    return put(mesh(v, [tuple(range(n))[::-1], tuple(range(n, 2 * n))] + [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)], 'slab'), m, p, bevel=bevel, seg=seg)
def rounded(x0, x1, y0, y1, r, n=7):
    o = []
    for cx, cy, a in ((x1 - r, y1 - r, 0), (x0 + r, y1 - r, 1), (x0 + r, y0 + r, 2), (x1 - r, y0 + r, 3)): o += [(cx + r * math.cos((a + i / n) * pi / 2), cy + r * math.sin((a + i / n) * pi / 2)) for i in range(n + 1)]
    return o
def lathe(p, m, prof, at=(0, 0, 0), axis='z', n=48, ribs=None, closed=True, rib=.07, sharp=32):
    """Turned piece: a profile of (radius, height). `ribs` marks the points of the profile that carry the grip."""
    v, rows = [], []
    for i in range(n):
        for j, (r, h) in enumerate(prof):
            if r < 1e-6: continue
            q = r - (rib if ribs and j in ribs and (i // 1) % 2 else 0); a = tau * i / n; v.append((q * math.cos(a), q * math.sin(a), h))
    k = sum(r >= 1e-6 for r, _ in prof); idx = []; c = 0
    for r, h in prof:
        if r < 1e-6: idx.append(('pole', len(v))); v.append((0, 0, h))
        else: idx.append(('ring', c)); c += 1
    f = []; L = len(prof)
    for j in range(L if closed else L - 1):
        (ka, a), (kb, b) = idx[j], idx[(j + 1) % L]
        if ka == kb == 'pole': continue
        for i in range(n):
            i2 = (i + 1) % n
            if ka == 'ring' and kb == 'ring': f.append((i * k + a, i2 * k + a, i2 * k + b, i * k + b))
            elif ka == 'pole': f.append((a, i2 * k + b, i * k + b))
            else: f.append((i * k + a, i2 * k + a, b))
    me = mesh(v, f, 'lathe')
    if axis == 'y': me.transform(Matrix.Rotation(-pi / 2, 4, 'X'))   # height grows towards +y, the back
    if axis == 'x': me.transform(Matrix.Rotation(pi / 2, 4, 'Y'))
    me.transform(Matrix.Translation(at)); return put(me, m, p, sharp)
def tube(p, m, r0, r1, h0, h1, at=(0, 0, 0), axis='z', n=48, c=.04, **k): return lathe(p, m, [(r0, h0), (r1 - c, h0), (r1, h0 + c), (r1, h1 - c), (r1 - c, h1), (r0, h1)], at, axis, n, **k)
def disc(p, m, r, h0, h1, at=(0, 0, 0), axis='z', n=32, c=.04, **k): return lathe(p, m, [(0, h0), (r - c, h0), (r, h0 + c), (r, h1 - c), (r - c, h1), (0, h1)], at, axis, n, **k)
def cutter(kind, *a):
    o = {'box': lambda: box(0, 'inner', *a), 'cyl': lambda: disc(0, 'inner', a[0], a[1], a[2], a[3], a[4], 40, .0001), 'slab': lambda: slab(0, 'inner', *a)}[kind](); o['tool'] = 1; o.hide_render = True; return o
def carve(o, *tools):
    for t in tools: b = o.modifiers.new('c', 'BOOLEAN'); b.object = t; b.operation = 'DIFFERENCE'; b.solver = 'EXACT'
    # The edges are rounded last, once the holes are there.
    for m in [m.name for m in o.modifiers if m.type == 'BEVEL']: o.modifiers.move(o.modifiers.find(m), len(o.modifiers) - 1)
    return o
def text(p, m, s, size, M, depth=.02):
    c = bpy.data.curves.new('t', 'FONT'); c.body = s; c.size = size; c.extrude = depth if size > .5 else 0; c.align_x = 'CENTER'; c.align_y = 'CENTER'; c.resolution_u = 2; o = bpy.data.objects.new('t', c); S.collection.objects.link(o); bpy.context.view_layer.update()
    me = bpy.data.meshes.new_from_object(o); bpy.data.objects.remove(o); me.transform(M @ Matrix.Translation((0, 0, 0 if size > .5 else depth))); return put(me, m, p)
def ribbon(p, m, path, z0, z1, t=.035):
    a = [Vector(q) for q in path]; L = []; R = []
    for i, q in enumerate(a): d = (a[min(i + 1, len(a) - 1)] - a[max(i - 1, 0)]).normalized(); n = Vector((-d.y, d.x)) * t / 2; L.append(q + n); R.append(q - n)
    n = len(a); v = [(q.x, q.y, z) for z in (z0, z1) for q in L + R]; f = []
    for i in range(n - 1): f += [(i, i + 1, 2 * n + i + 1, 2 * n + i), (n + i + 1, n + i, 3 * n + i, 3 * n + i + 1), (i + 1, i, n + i, n + i + 1), (2 * n + i, 2 * n + i + 1, 3 * n + i + 1, 3 * n + i)]
    f += [(0, 2 * n, 3 * n, n), (n - 1, 2 * n - 1, 4 * n - 1, 3 * n - 1)]; return put(mesh(v, f, 'ribbon'), m, p, 60)
def gear(p, m, r, teeth, at, h=.16, hole=.12):
    pts = []
    for i in range(teeth):
        for q, k in ((0, .86), (.28, 1), (.5, 1), (.78, .86)): a = tau * (i + q) / teeth; pts.append((at[0] + r * k * math.cos(a), at[1] + r * k * math.sin(a)))
    slab(p, m, pts, at[2], at[2] + h); disc(p, 'steel2', hole, at[2] - .1, at[2] + h + .12, (at[0], at[1], 0), 'z', 14, .03)
    for i in range(3): a = i * tau / 3 + .4; disc(p, 'black', r * .2, at[2] + h - .01, at[2] + h + .012, (at[0] + r * .5 * math.cos(a), at[1] + r * .5 * math.sin(a), 0), 'z', 12, .003)

Z = 3.75  # height of the optical axis
AX = (0, 0, Z)
# ------------------------------------------------------------- what it stands on
base = part('Desk mat'); slab(base, 'mat', rounded(-10.4, 10.4, -9.0, 5.0, 1.6), -.62, 0, .12); slab(base, 'mat2', rounded(-9.9, 9.9, -8.5, 4.5, 1.25), -.01, .035, .015)
def canister(name, x, y, col, off, lying=None):
    p = part(name, *off); at = (0, 0, 0); first = len(S.objects)
    tube(p, col, 1.02, 1.2, .35, 4.15, at, n=36); [tube(p, 'steel2', .28, 1.27, h, h + .2, at, n=36) for h in (.2, 4.1)]; disc(p, 'black', .3, 0, 4.9, at, n=20); tube(p, 'white', 1.19, 1.215, 1.1, 1.9, at, n=36, c=.004)
    sp = [((.42 + .5 * t) * math.cos(t * tau * 3), (.42 + .5 * t) * math.sin(t * tau * 3)) for t in [i / 60 for i in range(61)]]; ribbon(p, 'film', sp, .5, 4.0, .03)
    new = list(S.objects)[first:]
    M = Matrix.Translation((x, y, .035)) @ (Matrix.Translation((0, 0, 1.27)) @ Matrix.Rotation(lying, 4, 'Z') @ Matrix.Rotation(pi / 2, 4, 'Y') @ Matrix.Translation((0, 0, -2.4)) if lying is not None else Matrix.Identity(4))
    for o in new: o.data.transform(M)
    return p
canister('Film roll', -7.6, -4.6, 'teal', (-1.4, -1.2, .6), .42); canister('Spare film', 8.2, -2.0, 'amber', (1.6, -.6, .6))
p = part('Loose film', -1.2, -1.8, .4)  # a strip with its perforations, curling up from the mat
def strip(t): x = -6.4 + t * 5.4; return x, .05 + .9 * max(0, t - .55) ** 2 * 3.2 + .12 * math.sin(t * 9) ** 2 * (1 - t)
N = 44; w = 1.75; v = []; f = []; rows = [-w, -w + .16, -w + .42, w - .42, w - .16, w]
for i in range(N + 1):
    x, z = strip(i / N); v += [(x, y, z) for y in rows]
for i in range(N):
    for j in range(5):
        if j in (1, 3) and i % 2: continue
        a = i * 6 + j; f.append((a, a + 1, a + 7, a + 6))
me = mesh(v, f, 'strip'); me.transform(Matrix.Translation((-1.1, -6.0, 0)) @ Matrix.Rotation(-.16, 4, 'Z') @ Matrix.Translation((.9, 0, 0))); o = put(me, 'film', p, 60); s = o.modifiers.new('s', 'SOLIDIFY'); s.thickness = .035; s.offset = 1
p = part('Lens cap', 1.4, -1.6, .5); at = (6.0, -6.1, .035); lathe(p, 'black', [(0, 0), (2.35, 0), (2.5, .12), (2.5, .5), (2.38, .62), (1.9, .62), (1.8, .54), (0, .54)], at, n=48); text(p, 'white', 'MAXLENS', .62, Matrix.Translation((6.0, -6.1, .035 + .55)), .012)
for s in (-1, 1): box(p, 'rubber', at[0] + s * 2.08 - .2, at[0] + s * 2.08 + .2, at[1] - .7, at[1] + .7, .6, .72, .05)

spare_end = len(PARTS) - 1  # so far, what lies on the mat
# ------------------------------------------------------------- body
UP = 2.6
p = part('Bottom plate', 0, 0, .9); slab(p, 'steel', rounded(-7.05, 7.05, -1.65, 1.65, 1.3), .1, .95, .1); [disc(p, 'black', .3, .04, .12, (x, 0, 0), n=20) for x in (-5.2, 5.2)]; disc(p, 'steel2', .55, .05, .13, (0, 0, 0), n=28)
shell = rounded(-7, 7, -1.6, 1.6, 1.28); hole = lambda r=2.3: cutter('cyl', r, -6, 3, AX, 'y')
p = part('Front shell', 0, -2.4, UP); o = slab(p, 'leather', shell, .95, 6.2, .03); carve(o, cutter('slab', rounded(-6.78, 6.78, -1.38, 1.38, 1.08), 0, 7), cutter('box', -8, 8, 1.2, 3, 0, 7), cutter('box', -2.05, 2.05, -3, 0, 1.6, 5.9))
for s in (-1, 1): tube(p, 'steel', .16, .3, 0, .12, (s * 7.0, 0, 5.4), 'x', 18, .03) if s > 0 else tube(p, 'steel', .16, .3, -.12, 0, (s * 7.0, 0, 5.4), 'x', 18, .03); lathe(p, 'steel2', [(.42 + .07 * math.cos(a), .07 * math.sin(a)) for a in [i * tau / 8 for i in range(8)]], (s * 7.35, 0, 5.05), 'y', 22, sharp=80)
p = part('Mount block', 0, -3.6, UP); o = slab(p, 'steel', [(-3.05, -1.55), (-2.75, -2.5), (2.75, -2.5), (3.05, -1.55)], .98, 6.18, .12); carve(o, hole(2.25)); disc(p, 'black', .3, -2.72, -2.4, (-2.45, 0, 1.75), 'y', 20); disc(p, 'steel2', .34, -.14, .1, (3.9, -1.6, 4.4), 'y', 22); box(p, 'steel', 3.75, 4.05, -1.86, -1.72, 2.7, 4.5, .06); disc(p, 'amber', .09, -.03, .03, (3.9, -1.87, 3.0), 'y', 12, .01)
p = part('Chassis', 0, 0, UP); o = slab(p, 'cast', rounded(-6.72, 6.72, -1.32, 1.1, 1.0), 1.0, 6.15, .03); carve(o, cutter('cyl', 1.4, 1.35, 7, (-5.1, -.02, 0), 'z'), cutter('cyl', 1.4, 1.35, 7, (5.1, -.02, 0), 'z'), cutter('box', -6.2, -3.72, 0, 3, 1.35, 7), cutter('box', 3.72, 6.2, 0, 3, 1.35, 7), cutter('box', -2.35, 2.35, -3, 3, 1.55, 5.95), cutter('box', -3.35, -2.75, -.9, 3, 1.35, 7), cutter('box', 2.75, 3.35, -.9, 3, 1.35, 7))
for z in (1.75, 5.55): box(p, 'steel2', -3.7, 3.7, 1.08, 1.13, z - .1, z + .1, .01)
p = part('Mirror box', 0, -1.0, UP + 2.9); o = box(p, 'inner', -2.15, 2.15, -2.3, .52, 1.7, 5.8, .02); carve(o, cutter('box', -2.0, 2.0, -4, 2, 1.85, 7))
p = part('Mirror', 0, -1.9, UP + 4.1); o = box(p, 'mirror', -1.85, 1.85, -1.75, 1.75, -.03, .03, .01); o.data.transform(Matrix.Translation((0, -.82, 3.62)) @ Matrix.Rotation(pi / 4, 4, 'X')); box(p, 'cast', -1.7, 1.7, .36, .48, 4.86, 4.98, .02)
p = part('Shutter', 0, 1.5, UP + 1.2); o = box(p, 'cast', -2.3, 2.3, .6, .86, 1.65, 5.85, .03); carve(o, cutter('box', -1.86, 1.86, 0, 2, 2.45, 5.05)); [box(p, 'steel2', -1.9, 1.9, .68 + .02 * (i % 2), .71 + .02 * (i % 2), 2.42 + i * .53, 2.97 + i * .53, .008) for i in range(5)]
p = part('Film cartridge', -2.2, .6, UP + 4.4); at = (-5.1, -.02, 0); tube(p, 'amber', 1.04, 1.2, 1.62, 5.5, at, n=36); [tube(p, 'steel2', .3, 1.27, h, h + .18, at, n=36) for h in (1.5, 5.45)]; disc(p, 'black', .32, 1.4, 6.0, at, n=20); tube(p, 'white', 1.19, 1.215, 2.6, 4.4, at, n=36, c=.004)
sp = lambda x, a0, turns, r0, r1, s=1: [(x + (r0 + (r1 - r0) * t) * math.cos(a0 + s * t * tau * turns), -.02 + (r0 + (r1 - r0) * t) * math.sin(a0 + s * t * tau * turns)) for t in [i / (24 * turns) for i in range(int(24 * turns) + 1)]]
ribbon(p, 'film', sp(-5.1, 0, 3, .4, .98), 1.85, 5.3, .03)
p = part('Film', 0, 2.6, UP); ribbon(p, 'film', [(-4.0, .55), (-3.75, .9), (-3.4, 1.05), (3.4, 1.05), (3.8, 1.0), (4.3, .86)], 1.85, 5.35, .03)
p = part('Take-up spool', 2.2, .6, UP + 4.4); at = (5.1, -.02, 0); lathe(p, 'black', [(0, 1.45), (1.12, 1.45), (1.12, 1.62), (.42, 1.62), (.42, 5.5), (1.12, 5.5), (1.12, 5.67), (0, 5.67)], at, n=36); ribbon(p, 'film', sp(5.1, 1.9, 3, .47, .98, -1), 1.85, 5.35, .03); disc(p, 'steel2', .2, 5.6, 6.0, at, n=16)
p = part('Pressure plate', 0, 3.7, UP); box(p, 'black', -2.7, 2.7, 1.1, 1.17, 1.95, 5.3, .02); [box(p, 'brass', x - .45, x + .45, 1.17, 1.25, z - .1, z + .1, .02) for x in (-1.4, 1.4) for z in (2.9, 4.4)]
p = part('Back door', 0, 5.2, UP); o = slab(p, 'leather', shell, .97, 6.18, .03); carve(o, cutter('box', -8, 8, -3, 1.24, 0, 7)); box(p, 'steel', -1.5, 1.5, 1.58, 1.68, 1.9, 4.3, .04); box(p, 'white', -1.35, 1.35, 1.66, 1.7, 2.05, 4.15, .01)

# ------------------------------------------------------------- top
TOP = UP + 6.2
p = part('Gear train', .4, -.6, UP + 4.6); gear(p, 'brass', .95, 20, (5.1, 0, 6.3)); gear(p, 'steel2', .62, 14, (3.65, -.35, 6.3)); gear(p, 'brass', .78, 18, (2.3, .1, 6.3)); gear(p, 'brass', .5, 12, (-5.1, 0, 6.3)); box(p, 'cast', 1.5, 6.1, -.95, 1.0, 6.2, 6.26, .02)
p = part('Pentaprism', 0, -.6, UP + 4.7)
y0, y1 = -1.35, .95; pr = [(-1.7, 6.35), (1.7, 6.35), (1.7, 7.3), (.95, 8.55), (-.95, 8.55), (-1.7, 7.3)]; put(mesh([(x, y, z) for y in (y0, y1) for x, z in pr], [(0, 1, 2, 3, 4, 5), (11, 10, 9, 8, 7, 6)] + [(i, (i + 1) % 6, 6 + (i + 1) % 6, 6 + i) for i in range(6)], 'prism'), 'glass', p); box(p, 'white', -1.65, 1.65, -1.3, .9, 6.22, 6.32, .01)
p = part('Top cover', 0, 0, TOP); o = slab(p, 'steel', rounded(-7.05, 7.05, -1.65, 1.65, 1.3), 6.2, 7.35, .16, 3); carve(o, cutter('slab', rounded(-6.8, 6.8, -1.4, 1.4, 1.05), 5, 7.15), cutter('box', -2.2, 2.2, -1.4, 1.1, 7, 8))
def hump(p, m, a, zs, bevel):
    (x0, y0, y1, z0), (x1, y2, y3, z1), (x2, y4, y5, z2) = zs; v = []
    for x, ya, yb, z in zs: v += [(-x, ya, z), (x, ya, z), (x, yb, z), (-x, yb, z)]
    f = [(3, 2, 1, 0), (8, 9, 10, 11)] + [(k + i, k + (i + 1) % 4, k + 4 + (i + 1) % 4, k + 4 + i) for k in (0, 4) for i in range(4)]; return put(mesh(v, f, 'hump'), m, p, bevel=bevel, seg=3)
o = hump(p, 'steel', 0, [(2.85, -2.3, 1.5, 7.1), (2.55, -2.2, 1.45, 8.0), (1.45, -1.55, 1.2, 9.35)], .14); i = hump(0, 'inner', 0, [(2.6, -2.05, 1.25, 6.9), (2.3, -1.95, 1.2, 7.9), (1.25, -1.35, .95, 9.1)], 0); i['tool'] = 1; carve(o, i)
slab(p, 'steel', [(-2.85, -1.5), (-2.72, -2.32), (2.72, -2.32), (2.85, -1.5)], 6.2, 7.25, .1)
text(p, 'black', 'MAXLENS', .78, Matrix.Translation((0, -2.285, 7.62)) @ Matrix.Rotation(pi / 2 - .11, 4, 'X'), .035)
box(p, 'steel2', -.95, .95, -.75, .85, 9.33, 9.42, .02); [box(p, 'steel', s * .95 - .12, s * .95 + .12, -.75, .85, 9.4, 9.62, .03) for s in (-1, 1)]; disc(p, 'black', .16, 9.4, 9.45, (0, 0, 0), n=16)
box(p, 'black', -.95, .95, 1.3, 1.75, 7.75, 8.85, .1); box(p, 'glass', -.65, .65, 1.72, 1.77, 7.95, 8.65)
p = part('Rewind crank', -.8, 0, TOP + 1.6); at = (-5.15, 0, 0); lathe(p, 'steel', [(0, 7.35), (.95, 7.35), (.95, 7.5), (.82, 7.58), (.82, 8.0), (.74, 8.08), (0, 8.08)], at, n=56, ribs={3, 4}, rib=.05); box(p, 'steel2', -5.75, -4.4, -.16, .16, 8.08, 8.18, .04, (.5, 'Z')); disc(p, 'black', .17, 8.16, 8.5, (-4.62, .29, 0), n=16)
p = part('Speed dial', .3, 0, TOP + 1.7); at = (3.3, .1, 0); lathe(p, 'steel', [(0, 7.35), (.82, 7.35), (.86, 7.42), (.86, 7.85), (.78, 7.95), (0, 7.95)], at, n=64, ribs={2, 3}, rib=.05)
for i in range(11): a = tau * i / 11; text(p, 'red' if i == 3 else 'black', ['B', '1', '2', '4', '8', '15', '30', '60', '125', '250', '500'][i], .2, Matrix.Translation((3.3 + .58 * math.cos(a), .1 + .58 * math.sin(a), 7.955)) @ Matrix.Rotation(a - pi / 2, 4, 'Z'), .006)
p = part('Wind lever', .9, 0, TOP + 1.6); at = (5.35, .15, 0); disc(p, 'steel', .78, 7.35, 7.62, at, n=40); disc(p, 'black', .5, 7.6, 7.78, at, n=32); disc(p, 'steel2', .16, 7.77, 7.82, at, n=14)
lv = [(5.35 + 1.0 * math.cos(a) * k, .15 + 1.0 * math.sin(a) * k) for a, k in [(-1.9, .72), (-1.2, .76), (-.6, .8), (-.1, .95), (.25, 1.45), (.42, 1.85), (.62, 1.86), (.72, 1.5), (.9, 1.02), (1.5, .78)]]; slab(p, 'steel', lv, 7.62, 7.74, .035); disc(p, 'black', .24, 7.6, 7.86, (6.86, .98, 0), n=18)
p = part('Shutter button', .5, -.5, TOP + 1.3); at = (4.45, -.95, 0); tube(p, 'steel2', .24, .42, 7.35, 7.5, at, n=28); disc(p, 'red', .25, 7.4, 7.72, at, n=24, c=.05)

# ------------------------------------------------------------- lens, from the mount to the front (y goes negative)
p = part('Lens mount', 0, -5.2, UP); tube(p, 'steel', 2.1, 2.72, -2.86, -2.5, AX, 'y', 64)
for i in range(3): a = i * tau / 3 + .5; box(p, 'steel2', 2.1 * math.cos(a) - .32, 2.1 * math.cos(a) + .32, -2.5, -2.28, Z + 2.1 * math.sin(a) - .32, Z + 2.1 * math.sin(a) + .32, .04, (-a, 'Y'))
disc(p, 'red', .12, -2.9, -2.8, (0, 0, Z + 2.5), 'y', 14, .02)
def glass(p, r, y, front, back, t, n=40):
    """An element: how much each face bulges and the thickness in the middle."""
    k = 7; q = [(r * i / k, y - t / 2 + front * (i / k) ** 2) for i in range(k + 1)] + [(r * i / k, y + t / 2 - back * (i / k) ** 2) for i in range(k, -1, -1)]; lathe(p, 'glass', q, AX, 'y', n, sharp=25)
def cell(p, r, y0, y1, m='black', R=None): tube(p, m, r, R or r + .2, y0, y1, AX, 'y', 48, .03)
p = part('Rear element', 0, -6.7, UP); glass(p, 1.35, -3.0, .2, .28, .62); cell(p, 1.35, -3.3, -2.72, 'brass', 1.6)
p = part('Aperture ring', 0, -8.4, UP); lathe(p, 'black', [(2.15, -3.72), (2.62, -3.72), (2.68, -3.66), (2.68, -3.36), (2.8, -3.3), (2.8, -2.94), (2.74, -2.88), (2.15, -2.88)], AX, 'y', 96, ribs={4, 5}, rib=.08)
for i, s in enumerate(['1.8', '2.8', '4', '5.6', '8', '11', '16']): a = pi / 2 + (3 - i) * .3; text(p, 'amber' if s == '5.6' else 'white', s, .27, Matrix.Translation((2.685 * math.cos(a), -3.51, Z + 2.685 * math.sin(a))) @ Matrix.Rotation(pi / 2 - a, 4, 'Y'), .008)
p = part('Third element', 0, -8.9, UP); glass(p, 1.3, -3.95, -.16, -.2, .24); cell(p, 1.3, -4.2, -3.66, 'black', 1.62)
p = part('Iris', 0, -10.3, UP); tube(p, 'steel2', 1.42, 1.72, -4.62, -4.42, AX, 'y', 48, .03)
for i in range(8):
    a = tau * i / 8; q = [(.52, 0), (1.46, -.42), (1.5, .55), (.82, .62)]; v = [(r * math.cos(a) - s * math.sin(a), y, Z + r * math.sin(a) + s * math.cos(a)) for y in (-4.55 + .012 * i, -4.535 + .012 * i) for r, s in q]; put(mesh(v, [(0, 1, 2, 3), (7, 6, 5, 4)] + [(j, (j + 1) % 4, 4 + (j + 1) % 4, 4 + j) for j in range(4)], 'blade'), 'cast', p)
p = part('Barrel', 0, -11.4, UP); lathe(p, 'black', [(1.86, -6.2), (2.4, -6.2), (2.4, -4.3), (2.62, -4.25), (2.62, -3.74), (1.86, -3.74)], AX, 'y', 64); text(p, 'amber', '|', .4, Matrix.Translation((0, -3.98, Z + 2.625)), .008)
for i, s in ((-3, '16'), (-2, '11'), (-1, '8'), (1, '8'), (2, '11'), (3, '16')): a = pi / 2 - i * .19; text(p, 'white', s, .2, Matrix.Translation((2.627 * math.cos(a), -3.98, Z + 2.627 * math.sin(a))) @ Matrix.Rotation(pi / 2 - a, 4, 'Y'), .006)
p = part('Second element', 0, -12.6, UP); glass(p, 1.5, -5.2, .3, -.12, .5); cell(p, 1.5, -5.42, -4.86, 'brass', 1.84)
p = part('Focus ring', 0, -14.2, UP); lathe(p, 'rubber', [(2.44, -5.95), (2.86, -5.95), (2.95, -5.85), (2.95, -4.95), (2.86, -4.85), (2.44, -4.85)], AX, 'y', 88, ribs={2, 3}, rib=.13); lathe(p, 'black', [(2.44, -4.86), (2.78, -4.86), (2.78, -4.3), (2.44, -4.3)], AX, 'y', 64)
for i, s in enumerate(['0.5', '0.7', '1', '1.5', '3', '8']): a = pi / 2 + (2.5 - i) * .36; text(p, 'white', s if s != '8' else '∞', .27, Matrix.Translation((2.785 * math.cos(a), -4.58, Z + 2.785 * math.sin(a))) @ Matrix.Rotation(pi / 2 - a, 4, 'Y'), .008)
p = part('Front element', 0, -15.6, UP); glass(p, 1.92, -6.0, .55, .1, .85, 48); cell(p, 1.92, -6.1, -5.5, 'black', 2.2)
p = part('Front ring', 0, -17.4, UP); lathe(p, 'black', [(2.0, -6.1), (2.14, -6.32), (2.62, -6.62), (2.62, -6.98), (2.72, -7.05), (2.86, -7.05), (2.92, -6.98), (2.92, -6.05), (2.86, -5.98), (2.0, -5.98)], AX, 'y', 72); tube(p, 'steel', 2.9, 2.96, -6.42, -6.28, AX, 'y', 72, .01)
s = 'MAXLENS  50mm  1:1.8  ·  MAXLENS  50mm  1:1.8  ·  '
for i, ch in enumerate(s):
    if ch == ' ': continue
    a = pi / 2 - tau * i / len(s); r = 2.38; n = Vector((-.53 * math.cos(a), -.848, -.53 * math.sin(a))); up = Vector((.848 * math.cos(a), -.53, .848 * math.sin(a))); x = up.cross(n); M = Matrix((x, up, n)).transposed().to_4x4(); text(p, 'white', ch, .24, Matrix.Translation((r * math.cos(a), -6.47 - .012, Z + r * math.sin(a))) @ M, .004)

PARTS = [(n, (x, y if y > -5 else -5.2 + (y + 5.2) * .68, z)) for n, (x, y, z) in PARTS]  # the row of lenses, a little closer together

# ------------------------------------------------------------- one mesh with everything
bpy.context.view_layer.update(); dg = bpy.context.evaluated_depsgraph_get()
def join(objs, name):
    for o in S.objects: o.select_set(False)
    out = []
    for o in objs:
        me = bpy.data.meshes.new_from_object(o.evaluated_get(dg)); me.materials.clear(); me.materials.append(o.data.materials[0]); me.polygons.foreach_set('material_index', [0] * len(me.polygons)); me.polygons.foreach_set('use_smooth', [True] * len(me.polygons)); me.set_sharp_from_angle(angle=math.radians(o['sharp']))
        n = bpy.data.objects.new(o.name, me); S.collection.objects.link(n); me.attributes.new('part', 'INT', 'FACE').data.foreach_set('value', [o['part']] * len(me.polygons)); n.select_set(True); out.append(n)
    bpy.context.view_layer.objects.active = out[0]
    if len(out) > 1: bpy.ops.object.join()
    r = bpy.context.view_layer.objects.active; r.name = name; return r
src = [o for o in S.objects if o.type == 'MESH' and 'tool' not in o]; tools = [o for o in S.objects if 'tool' in o]; is_glass = lambda o: o.data.materials[0].name == 'glass'
if GLB:
    b = next(n for n in MAT['glass'].node_tree.nodes if n.type == 'BSDF_PRINCIPLED'); b.inputs['Alpha'].default_value = .3
    keep = [join([o for o in src if o['part'] == i], n) for i, (n, _) in enumerate(PARTS)]
    for o in src + tools: bpy.data.objects.remove(o)
    for o in keep: o.data.attributes.remove(o.data.attributes['part']); o.data.transform(Matrix.Scale(.01, 4))
    bpy.ops.export_scene.gltf(filepath=OUT + '/camera.glb', export_format='GLB', export_yup=True, export_texcoords=False); print('GLB'); sys.exit()
solid = join([o for o in src if not is_glass(o)], 'Camera'); glass = join([o for o in src if is_glass(o)], 'Glass')
for o in src + tools: bpy.data.objects.remove(o)
print('PIEZAS', len(PARTS), 'caras', len(solid.data.polygons), 'tri', sum(len(f.vertices) - 2 for f in solid.data.polygons))

# ------------------------------------------------------------- light: blue evening outside, a warm glow inside
w = bpy.data.worlds.new('w'); S.world = w; w.use_nodes = True; bg = next(n for n in w.node_tree.nodes if n.type == 'BACKGROUND'); bg.inputs[0].default_value = (.24, .42, .6, 1); bg.inputs[1].default_value = .62
def lamp(kind, loc, power, color, size=.3, rot=None):
    l = bpy.data.lights.new('l', kind); l.energy = power; l.color = color
    if kind == 'SUN': l.angle = .12
    else: l.shadow_soft_size = size
    o = bpy.data.objects.new('l', l); o.location = loc; S.collection.objects.link(o)
    if rot: o.rotation_euler = rot
lamp('SUN', (0, 0, 20), 1.9, (1, .82, .66), rot=(math.radians(52), 0, math.radians(-38)))
WARM = (1, .66, .36)
for l in [((0, -1.7, 5.2), 20), ((0, -4.9, Z), 34), ((0, -3.5, Z), 26), ((-5.1, .9, 5.9), 40), ((5.1, .9, 5.9), 40), ((-3.0, .3, 5.9), 16), ((3.0, .3, 5.9), 16), ((0, .95, 5.9), 16), ((4, 0, 6.9), 40), ((-4, 0, 6.9), 40), ((0, 0, 8.8), 30)]: lamp('POINT', l[0], l[1], WARM, .12)
S.render.engine = 'CYCLES'; S.cycles.samples = SAMPLES; S.cycles.max_bounces = 6; S.cycles.sample_clamp_indirect = 6; S.cycles.caustics_reflective = S.cycles.caustics_refractive = False
try:
    pr = bpy.context.preferences.addons['cycles'].preferences; pr.compute_device_type = 'METAL'; pr.get_devices(); [setattr(d, 'use', True) for d in pr.devices]; S.cycles.device = 'GPU'
except Exception as x: print('sin GPU', x)
if len(A) > 2 and A[2] != '-':
    ex, cut = (float(A[3]) if len(A) > 3 else 0), (float(A[4]) if len(A) > 4 else 99)
    for o in (solid, glass):
        me = o.data; vp = np.zeros(len(me.vertices), np.int32); pa = me.attributes['part'].data
        for q in me.polygons:
            for i in q.vertices: vp[i] = pa[q.index].value
        co = np.empty(len(me.vertices) * 3); me.vertices.foreach_get('co', co); co = co.reshape(-1, 3) + np.array([p[1] for p in PARTS])[vp] * ex; me.vertices.foreach_set('co', co.ravel()); me.update()
        if cut < 90: bpy.context.view_layer.objects.active = o; [q.select_set(q is o) for q in S.objects]; bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.mesh.bisect(plane_co=(0, 0, cut), plane_no=(0, 0, 1), clear_outer=True); bpy.ops.object.mode_set(mode='OBJECT')
    for m in MAT.values(): next(n for n in m.node_tree.nodes if n.type == 'BSDF_PRINCIPLED').inputs['Metallic'].default_value = m['metal']
    gb = next(n for n in MAT['glass'].node_tree.nodes if n.type == 'BSDF_PRINCIPLED'); gb.inputs['Transmission Weight'].default_value = 1; gb.inputs['IOR'].default_value = 1.15
    cam = bpy.data.cameras.new('c'); co = bpy.data.objects.new('c', cam); S.collection.objects.link(co); co.location = (22, -30, 17) if not ex and cut > 90 else (-27, -34, 16) if ex else (6, -24, 32); co.rotation_euler = (Vector((0, -2 - 4 * ex, 3.4 + 3 * ex)) - co.location).to_track_quat('-Z', 'Y').to_euler(); cam.lens = 58 if not ex else 42; S.camera = co; S.render.resolution_x, S.render.resolution_y = 1000, 760; S.render.filepath = A[2]; S.cycles.use_denoising = True; S.view_settings.view_transform = 'AgX'; bpy.ops.render.render(write_still=True); sys.exit()
# What is never seen needs no light: the underside of the mat.
b = bmesh.new(); b.from_mesh(solid.data); k = b.faces.layers.int['part']; bmesh.ops.delete(b, geom=[f for f in b.faces if f[k] == base and f.normal.z < -.99], context='FACES'); b.to_mesh(solid.data); b.free()
glass.select_set(False); solid.select_set(True); bpy.context.view_layer.objects.active = solid
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.mesh.quads_convert_to_tris(); bpy.ops.uv.smart_project(angle_limit=math.radians(58), island_margin=.0012, area_weight=0.0); bpy.ops.object.mode_set(mode='OBJECT')
glass.hide_render = True
RES = 2048; S.render.bake.margin = 6; S.render.bake.use_pass_glossy = S.render.bake.use_pass_transmission = False
def bake(name, samples, **kw):
    img = bpy.data.images.new(name, RES, RES, float_buffer=True); S.cycles.samples = samples
    for m in solid.data.materials:
        t = m.node_tree.nodes; n = t.get('bake') or t.new('ShaderNodeTexImage'); n.name = 'bake'; n.image = img; t.active = n
    bpy.ops.object.bake(**kw); return np.array(img.pixels[:], dtype=np.float32).reshape(RES, RES, 4)[::-1, :, :3]
ALL = dict(type='COMBINED', pass_filter={'DIFFUSE', 'EMIT', 'DIRECT', 'INDIRECT', 'COLOR'})
together = bake('together', SAMPLES, **ALL); color = bake('color', 1, type='DIFFUSE', pass_filter={'COLOR'})
# The pieces that hide each other when the camera is closed take their light from the camera in pieces.
me = solid.data; pv = np.zeros(len(me.vertices), np.int32); lv, lp = np.empty(len(me.loops), np.int32), np.empty(len(me.loops), np.int32); me.loops.foreach_get('vertex_index', lv); pf = np.empty(len(me.polygons), np.int32); me.attributes['part'].data.foreach_get('value', pf); ls = np.empty(len(me.polygons), np.int32); me.polygons.foreach_get('loop_total', ls); pv[lv] = np.repeat(pf, ls)
rest = np.empty(len(me.vertices) * 3, np.float32); me.vertices.foreach_get('co', rest); me.vertices.foreach_set('co', (rest.reshape(-1, 3) + np.array([p[1] for p in PARTS], np.float32)[pv]).ravel()); me.update()
for l in [o for o in S.objects if o.type == 'LIGHT' and o.data.type == 'POINT']: l.hide_render = True
apart = bake('apart', max(48, SAMPLES * 2 // 3), **ALL); me.vertices.foreach_set('co', rest); me.update()
own = me.color_attributes.new('own', 'FLOAT_COLOR', 'CORNER'); c = np.repeat(pf > spare_end, ls).astype(np.float32); own.data.foreach_set('color', np.stack([c, c, c, np.ones_like(c)], 1).ravel())
for m in me.materials:
    t = m.node_tree; b = next(n for n in t.nodes if n.type == 'BSDF_PRINCIPLED'); q = t.nodes.new('ShaderNodeVertexColor'); q.layer_name = 'own'; t.links.new(q.outputs[0], b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 1
mask = bake('mask', 1, type='EMIT')[..., :1]
Y = np.array([.2126, .7152, .0722], np.float32); got = (together @ Y) / np.maximum(color @ Y, .004); k = np.clip((.3 - got) / .24, 0, 1); k = (k * k * (3 - 2 * k))[..., None] * np.clip(mask, 0, 1)
np.save(OUT + '/light.npy', together * (1 - k) + np.maximum(together, apart * .8) * k)
def dump(o):
    me = o.data; me.calc_loop_triangles(); n = len(me.loops); g = lambda c, k, s, T=np.float32: (lambda a: (c.foreach_get(k, a), a.reshape(-1, s) if s > 1 else a)[1])(np.empty(len(c) * s, T))
    f = np.empty(n, np.int32)
    for q in me.polygons: f[q.loop_start:q.loop_start + q.loop_total] = q.index
    v = g(me.loops, 'vertex_index', 1, np.int32); part = g(me.attributes['part'].data, 'value', 1, np.int32)[f]; mi = g(me.polygons, 'material_index', 1, np.int32)[f]
    # One number says how rough it is, and above one half also that it is metal.
    finish = np.array([m['rough'] * .49 + (.5 if m['metal'] else 0) for m in me.materials])[mi]
    return dict(pos=g(me.vertices, 'co', 3)[v], nrm=g(me.corner_normals, 'vector', 3), uv=g(me.uv_layers[0].data, 'uv', 2) if me.uv_layers else np.zeros((n, 2)), part=part, rough=finish, tri=g(me.loop_triangles, 'loops', 3, np.int32))
a, b = dump(solid), dump(glass); np.savez(OUT + '/model.npz', off=np.array([p[1] for p in PARTS]), names=np.array([p[0] for p in PARTS]), **{'s_' + k: v for k, v in a.items()}, **{'g_' + k: v for k, v in b.items()})
print('LISTO')
