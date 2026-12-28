# SPDX-FileCopyrightText: 2026 MaxLens contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""The house of the front page, made from scratch.
blender -b --factory-startup -P site/tools/house.py -- <out dir> [samples] [preview.png]
Writes house.npz (geometry) and light.npy (baked light); pack.py turns them into what the page loads.
With `glb` in place of the samples it writes house.glb, the file to try MaxLens with."""
import bpy, math, random, sys
import numpy as np
from mathutils import Vector, Matrix
A = sys.argv[sys.argv.index('--') + 1:]
OUT, SAMPLES = A[0], int(A[1]) if len(A) > 1 and A[1] != 'glb' else 64
bpy.ops.wm.read_factory_settings(use_empty=True); random.seed(11)
S = bpy.context.scene

def lin(h): return tuple(((int(h[i:i + 2], 16) / 255) ** 2.2) for i in (0, 2, 4)) + (1,)
MAT = {}
def mat(name, color, rough=.7, metal=0., emit=0.):
    m = bpy.data.materials.new(name); m.use_nodes = True; b = next(n for n in m.node_tree.nodes if n.type == 'BSDF_PRINCIPLED')
    b.inputs['Base Color'].default_value = lin(color); b.inputs['Roughness'].default_value = rough; b.inputs['Metallic'].default_value = metal
    if emit: b.inputs['Emission Color'].default_value = lin(color); b.inputs['Emission Strength'].default_value = emit
    m['rough'] = rough; MAT[name] = m
for a in [('plaster', 'f1ece2', .85), ('dark', '27343a', .5), ('frame', '1b2529', .35), ('oak', 'b98552', .5), ('deck', '9a6a3f', .6), ('floor', 'c99a66', .42), ('slab', 'cfd4d2', .8), ('roof', '33454d', .45), ('seam', '40565f', .35), ('grass', '5f8f56', .95), ('soil', '4a3a2e', .95), ('stone', 'a9b1ae', .8), ('water', '2fb7b4', .06), ('tile', 'dfe9e8', .3), ('amber', 'eb9a3c', .85), ('teal', '2a9c9c', .85), ('mint', 'a9e2d8', .85), ('white', 'f7f6f2', .55), ('grey', '8d9a9c', .8), ('black', '14191b', .3), ('steel', 'b9c4c6', .25), ('leaf', '4f9a5a', .9), ('leaf2', '78b25a', .9), ('bark', '6b4a33', .9), ('red', 'c9543f', .8), ('panel', '16324f', .12), ('clay', 'c4714a', .8), ('cream', 'efe0c2', .85)]: mat(*a)
mat('lamp', 'ffd49a', .5, 0, 9); mat('screen', '8fe9df', .2, 0, 2.2); mat('glass', '9fd8d6', .03)

PARTS = []  # name, offset
def part(name, off): PARTS.append((name, tuple(off))); return len(PARTS) - 1
def add(me, m, p, smooth=False, bevel=0.):
    o = bpy.data.objects.new(me.name, me); S.collection.objects.link(o); o.data.materials.append(MAT[m]); o['part'] = p
    if smooth: o.data.polygons.foreach_set('use_smooth', [True] * len(o.data.polygons))
    if bevel: b = o.modifiers.new('b', 'BEVEL'); b.width = bevel; b.segments = 2; b.limit_method = 'ANGLE'
    return o
def box(p, m, x, y, z, w, d, h, bevel=0., rot=0.):
    v = [(i * w, j * d, k * h) for k in (0, 1) for j in (0, 1) for i in (0, 1)]; f = [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (1, 3, 7, 5), (3, 2, 6, 7), (2, 0, 4, 6)]
    me = bpy.data.meshes.new('box'); me.from_pydata(v, [], f)
    if rot: me.transform(Matrix.Translation((w / 2, d / 2, 0)) @ Matrix.Rotation(rot, 4, 'Z') @ Matrix.Translation((-w / 2, -d / 2, 0)))
    me.transform(Matrix.Translation((x, y, z))); return add(me, m, p, False, bevel)
def poly(p, m, pts, thick):
    """Flat outline pushed along `thick`."""
    n = len(pts); t = Vector(thick); v = [Vector(q) for q in pts] + [Vector(q) + t for q in pts]
    f = [tuple(range(n))[::-1], tuple(range(n, 2 * n))] + [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)]
    me = bpy.data.meshes.new('poly'); me.from_pydata(v, [], f); me.validate(); o = add(me, m, p)
    import bmesh; b = bmesh.new(); b.from_mesh(me); bmesh.ops.recalc_face_normals(b, faces=b.faces); b.to_mesh(me); b.free(); return o
def cyl(p, m, x, y, z, r, h, n=24, r2=None, bevel=0.):
    import bmesh; b = bmesh.new(); bmesh.ops.create_cone(b, cap_ends=True, segments=n, radius1=r, radius2=r if r2 is None else r2, depth=h); me = bpy.data.meshes.new('cyl'); b.to_mesh(me); b.free(); me.transform(Matrix.Translation((x, y, z + h / 2)))
    o = add(me, m, p, False, bevel)
    for q in me.polygons: q.use_smooth = len(q.vertices) == 4
    return o
def ball(p, m, x, y, z, r, sub=2, squash=1., jitter=0.):
    import bmesh; b = bmesh.new(); bmesh.ops.create_icosphere(b, subdivisions=sub, radius=r); me = bpy.data.meshes.new('ball')
    for v in b.verts: v.co *= 1 + random.uniform(-jitter, jitter); v.co.z *= squash
    b.to_mesh(me); b.free(); me.transform(Matrix.Translation((x, y, z))); return add(me, m, p, jitter == 0)

T = .2; G = .3; H1 = 2.7; F2 = G + H1; SL = .25; Z2 = F2 + SL; H2 = 2.45
def wall(p, m, axis, at, a, b, z, h, holes=(), t=T):
    """Wall along x or y, from a to b, with rectangular openings (from, to, sill, head)."""
    def seg(u0, u1, z0, z1):
        if u1 - u0 > 1e-4 and z1 - z0 > 1e-4: box(p, m, *((u0, at, z + z0, u1 - u0, t, z1 - z0) if axis == 'x' else (at, u0, z + z0, t, u1 - u0, z1 - z0)))
    u = a
    for h0, h1, s, e in sorted(holes): seg(u, h0, 0, h); seg(h0, h1, 0, s); seg(h0, h1, e, h); u = h1
    seg(u, b, 0, h)
def window(p, axis, at, u0, u1, z0, z1, mull=(), t=T, sill=True):
    f, d = .06, .1; c = at + (t - d) / 2
    def b(u, z, w, h, m='frame', dd=d, off=0): box(p, m, *((u, c + off, z, w, dd, h) if axis == 'x' else (c + off, u, z, dd, w, h)))
    b(u0, z0, u1 - u0, f); b(u0, z1 - f, u1 - u0, f); b(u0, z0, f, z1 - z0); b(u1 - f, z0, f, z1 - z0)
    for q in mull: b(u0 + (u1 - u0) * q - f / 2, z0, f, z1 - z0)
    b(u0 + f, z0 + f, u1 - u0 - 2 * f, z1 - z0 - 2 * f, 'glass', .02, d / 2 - .01)

# ---- ground
g = part('Garden', (0, 0, 0))
box(g, 'soil', -3.6, -4.6, -.55, 14.4, 12.6, .42, .12); box(g, 'grass', -3.6, -4.6, -.14, 14.4, 12.6, .14, .06)
pool = part('Pool', (-2.2, -1.6, .3)); 
box(pool, 'tile', -2.7, -3.7, -.04, 4.5, .28, .13); box(pool, 'tile', -2.7, -1.68, -.04, 4.5, .28, .13); box(pool, 'tile', -2.7, -3.42, -.04, .28, 1.74, .13); box(pool, 'tile', 1.52, -3.42, -.04, .28, 1.74, .13); box(pool, 'water', -2.42, -3.42, -.04, 3.94, 1.74, .07)
for i, (x, y) in enumerate([(5.75, -.95), (5.85, -1.75), (5.7, -2.55), (5.85, -3.35), (5.7, -4.1)]): box(g, 'stone', x, y, -.01, .95, .55, .05, .03, .06 * (-1) ** i)
dk = part('Terrace', (0, -1.8, .3)); 
for i in range(10): box(dk, 'deck', .1, -2 + i * .2 + .0, 0, 4.9, .185, .22, .012)
ln = part('Sun lounger', (-.6, -2.6, 1.2)); 
for x in (.5, 1.7): box(ln, 'oak', x, -1.75, .22, .7, 1.5, .16, .03); box(ln, 'mint', x + .04, -1.72, .38, .62, 1.02, .1, .04); o = box(ln, 'mint', 0, 0, 0, .62, .56, .1, .04); o.data.transform(Matrix.Translation((x + .04, -.72, .4)) @ Matrix.Rotation(.7, 4, 'X'))
def tree(name, x, y, h, r, m, off):
    p = part(name, off); cyl(p, 'bark', x, y, 0, .11, h, 8, .07)
    for i in range(6): a = i * 2.4; ball(p, m if i % 2 else 'leaf', x + math.cos(a) * r * .5, y + math.sin(a) * r * .5, h + r * (.1 + .22 * (i % 3)), r * (.62 + .08 * (i % 3)), 2, .9, .05)
tree('Tree', -2.3, 5.6, 2.2, 1.35, 'leaf2', (-2, 1.6, .6)); tree('Small tree', 9.6, -1.9, 1.4, .85, 'leaf2', (1.9, -1.3, .5)); tree('Back tree', 9.6, 6.4, 1.9, 1.15, 'leaf', (1.9, 1.6, .6))
bs = part('Hedge', (1.5, -.6, .3))
for i in range(6): ball(bs, 'leaf' if i % 2 else 'leaf2', 8.95, 1.1 + i * .72, .3, .42 + .05 * (i % 3), 2, .9, .04)
# ---- ground floor
sl = part('Ground slab', (0, 0, .25)); box(sl, 'slab', -.1, -.1, 0, 8.2, 6.2, G - .04); box(sl, 'floor', T, T, G - .04, 8 - 2 * T, 6 - 2 * T, .04); box(sl, 'slab', 5.25, -.75, 0, 1.6, .65, .17, .02)
O1 = {'f': (0, -2.1, .7), 'b': (0, 2.2, .7), 'l': (-2.3, 0, .7), 'r': (2.3, 0, .7)}
p = part('Front wall', O1['f']); wall(p, 'plaster', 'x', 0, 0, 8, G, H1, [(.55, 4.35, .02, 2.35), (5.5, 6.55, 0, 2.15)]); window(p, 'x', 0, .55, 4.35, G + .02, G + 2.35, (1 / 3, 2 / 3)); box(p, 'amber', 5.5, .05, G, 1.05, .09, 2.15, .01); box(p, 'steel', 5.62, .0, G + .8, .05, .05, .55); box(p, 'dark', 5.2, -.75, G + 2.3, 1.65, .8, .1, .02)
p = part('Back wall', O1['b']); wall(p, 'plaster', 'x', 6 - T, 0, 8, G, H1, [(5.6, 7.3, 1.15, 1.95)]); window(p, 'x', 6 - T, 5.6, 7.3, G + 1.15, G + 1.95, (.5,))
p = part('Left wall', O1['l']); wall(p, 'plaster', 'y', 0, T, 6 - T, G, H1, [(1.3, 2.3, .9, 2.3), (2.7, 3.7, .9, 2.3)]); window(p, 'y', 0, 1.3, 2.3, G + .9, G + 2.3); window(p, 'y', 0, 2.7, 3.7, G + .9, G + 2.3)
p = part('Right wall', O1['r']); wall(p, 'plaster', 'y', 8 - T, T, 6 - T, G, H1, [(.9, 2.9, .75, 2.3)]); window(p, 'y', 8 - T, .9, 2.9, G + .75, G + 2.3, (.5,))
# living room
z = G; e = 1.35
p = part('Rug', (-.5, -.4, e * .55)); cyl(p, 'mint', 2.15, 2.0, z, 1.35, .025, 48); cyl(p, 'teal', 2.15, 2.0, z + .005, 1.02, .025, 48)
p = part('Sofa', (-.9, .1, e)); box(p, 'amber', .55, 3.0, z + .1, 2.75, .92, .34, .07); box(p, 'amber', .55, 3.66, z + .38, 2.75, .28, .5, .09); box(p, 'amber', .55, 1.55, z + .1, .9, 1.5, .34, .07); box(p, 'amber', .55, 1.55, z + .38, .26, 2.3, .45, .09); box(p, 'amber', 3.1, 3.0, z + .38, .22, .9, .26, .07)
for x, y, m in ((.95, 3.42, 'cream'), (2.4, 3.42, 'teal'), (1.55, 3.46, 'white')): box(p, m, x, y, z + .46, .5, .2, .4, .08, random.uniform(-.2, .2))
p = part('Coffee table', (-.2, -.6, e * .95)); cyl(p, 'oak', 2.2, 2.0, z + .3, .52, .06, 32, None, .015); cyl(p, 'dark', 2.2, 2.0, z + .02, .07, .29, 12); cyl(p, 'dark', 2.2, 2.0, z + .02, .3, .03, 24); cyl(p, 'clay', 2.05, 2.1, z + .36, .07, .13, 14, .09); box(p, 'red', 2.28, 1.82, z + .36, .24, .17, .04, .008, .3)
p = part('TV unit', (.1, -.9, e * 1.05)); box(p, 'oak', 4.62, 1.15, z + .12, .42, 2.0, .4, .02); box(p, 'black', 4.8, 1.3, z + .62, .06, 1.7, .95, .015); box(p, 'screen', 4.785, 1.36, z + .68, .02, 1.58, .83); box(p, 'dark', 4.95, .95, z, .1, 2.45, 1.75)
p = part('Floor lamp', (-1.1, -.9, e * 1.2)); cyl(p, 'dark', .62, .85, z, .17, .03, 20); cyl(p, 'dark', .62, .85, z, .018, 1.5, 8); cyl(p, 'lamp', .62, .85, z + 1.45, .22, .3, 24, .15)
p = part('Bookcase', (-.7, 1.0, e * 1.3)); box(p, 'oak', .35, 5.45, z, 1.75, .33, .05); 
for k in range(5): box(p, 'oak', .35, 5.45, z + k * .46, 1.75, .33, .04)
for x in (.35, 1.2, 2.06): box(p, 'oak', x, 5.45, z, .04, .33, 1.88)
for k in range(4):
    for s in (.42, 1.27):
        x = s
        while x < s + .55: w = random.uniform(.04, .08); h = random.uniform(.24, .37); box(p, random.choice(['red', 'teal', 'cream', 'amber', 'dark', 'mint', 'white']), x, 5.5, z + k * .46 + .04, w, .2, h); x += w + .006
p = part('Plant', (-1.0, -.2, e * 1.4)); cyl(p, 'clay', 3.95, .85, z, .15, .32, 18, .21); 
for i in range(9): a = i * 2.4; ball(p, 'leaf' if i % 2 else 'leaf2', 3.95 + math.cos(a) * .17, .85 + math.sin(a) * .17, z + .55 + i * .07, .16, 1, 1.35, .06)
# stairs
p = part('Stairs', (.2, .9, e * 1.0)); N = 13; RUN = 3.1; X0 = 2.35
for i in range(N): box(p, 'oak', X0 + i * RUN / N, 4.75, z + (i + 1) * (H1 + SL) / (N + 1) - .05, RUN / N + .05, 1.0, .055, .008)
poly(p, 'white', [(X0, 4.72, z), (X0 + .35, 4.72, z), (X0 + RUN + .2, 4.72, z + H1 - .1), (X0 + RUN - .1, 4.72, z + H1 - .05)], (0, .04, 0))
# kitchen
p = part('Kitchen', (1.0, .9, e * 1.05)); box(p, 'white', 5.75, 5.18, z + .08, 1.25, .6, .82, .012); box(p, 'white', 7.18, 3.1, z + .08, .6, 2.1, .82, .012); box(p, 'white', 7.0, 5.18, z + .08, .78, .6, .82, .012); box(p, 'dark', 5.75, 5.24, z, 2.0, .54, .08); box(p, 'stone', 5.72, 5.14, z + .9, 2.08, .66, .05, .01); box(p, 'stone', 7.14, 3.08, z + .9, .66, 2.08, .05, .01); box(p, 'black', 7.24, 3.6, z + .945, .46, .62, .012); box(p, 'steel', 6.2, 5.25, z + .925, .62, .4, .03, .01); cyl(p, 'steel', 6.5, 5.7, z + .95, .018, .3, 8)
for y in (3.18, 3.9, 4.6): box(p, 'oak', 7.165, y + .02, z + .5, .02, .5, .025)
p = part('Fridge', (1.2, 1.1, e * 1.5)); box(p, 'mint', 5.05, 5.1, z, .66, .68, 1.85, .05); box(p, 'steel', 5.14, 5.07, z + 1.2, .03, .04, .45); box(p, 'steel', 5.14, 5.07, z + .55, .03, .04, .45)
p = part('Island', (.8, -.2, e * .9)); box(p, 'teal', 5.55, 2.55, z + .06, .75, 1.75, .84, .012); box(p, 'oak', 5.4, 2.45, z + .9, 1.0, 1.95, .06, .015); box(p, 'cream', 5.65, 3.3, z + .96, .4, .3, .02, .005); 
for k in range(5): ball(p, 'red' if k % 2 else 'amber', 5.8 + .1 * math.cos(k * 1.3), 2.85 + .1 * math.sin(k * 1.3), z + 1.02, .065, 2)
p = part('Stools', (-.1, -.9, e * .85)); 
for y in (2.8, 3.4, 4.0): cyl(p, 'oak', 5.1, y, z + .62, .17, .05, 20, None, .012); cyl(p, 'dark', 5.1, y, z, .025, .62, 8); cyl(p, 'dark', 5.1, y, z, .15, .02, 16)
p = part('Pendants', (.6, -.5, e * 1.7)); 
for y in (2.9, 3.85): cyl(p, 'dark', 5.92, y, z + 1.95, .008, H1 - 1.96, 6); cyl(p, 'lamp', 5.92, y, z + 1.75, .16, .2, 20, .05)
# ---- first floor
U = 2.0
p = part('Upper floor', (0, 0, 4.1)); hx0, hx1, hy0, hy1 = 2.3, 5.55, 4.7, 5.8
box(p, 'slab', 0, 0, F2, 8, hy0, SL - .04); box(p, 'slab', 0, hy0, F2, hx0, 6 - hy0, SL - .04); box(p, 'slab', hx1, hy0, F2, 8 - hx1, 6 - hy0, SL - .04); box(p, 'slab', hx0, hy1, F2, hx1 - hx0, 6 - hy1, SL - .04)
box(p, 'floor', U + T, T, Z2 - .04, 8 - U - 2 * T, hy0 - T, .04); box(p, 'floor', hx1, hy0, Z2 - .04, 8 - T - hx1, 6 - T - hy0, .04)
for i in range(9): box(p, 'deck', .12 + i * .21, .12, Z2 - .04, .195, 5.76, .04)
p = part('Railing', (-1.6, -.4, 4.5)); 
for a in [('x', .06, .06, 2), ('y', .06, .06, 5.94), ('x', 5.9, .06, 2)]:
    ax, c, u0, u1 = a
    if ax == 'x': box(p, 'frame', u0, c, Z2 + .95, u1 - u0, .04, .05); box(p, 'glass', u0 + .02, c + .01, Z2 + .08, u1 - u0 - .04, .015, .84)
    else: box(p, 'frame', c, u0, Z2 + .95, .04, u1 - u0, .05); box(p, 'glass', c + .01, u0 + .02, Z2 + .08, .015, u1 - u0 - .04, .84)
p = part('Roof garden', (-1.4, -.2, 5.4)); box(p, 'oak', .4, 4.6, Z2, 1.2, .9, .34, .03); 
for i in range(5): ball(p, 'leaf2' if i % 2 else 'leaf', .62 + i * .2, 5.05, Z2 + .46, .24, 2, 1, .06)
box(p, 'oak', .5, 1.0, Z2 + .0, .5, .5, .42, .02); box(p, 'cream', .5, 1.75, Z2 + .14, .85, .8, .22, .06); box(p, 'cream', .42, 1.75, Z2 + .3, .24, .8, .42, .06)
RY = 3.0; PK = 2.05
O2 = {'f': (0, -1.7, 5.0), 'b': (0, 1.7, 5.0), 'l': (-1.7, 0, 5.0), 'r': (1.9, 0, 5.0)}
p = part('Upper front wall', O2['f']); wall(p, 'oak', 'x', 0, U, 8, Z2, H2, [(2.7, 4.1, .55, 2.1), (5.6, 7.0, .55, 2.1)]); window(p, 'x', 0, 2.7, 4.1, Z2 + .55, Z2 + 2.1, (.5,)); window(p, 'x', 0, 5.6, 7.0, Z2 + .55, Z2 + 2.1, (.5,))
for i in range(23):
    x = U + .02 + i * .262
    if not (2.55 < x < 4.12 or 5.45 < x < 7.02): box(p, 'deck', x, -.035, Z2, .05, .04, H2)
p = part('Upper back wall', O2['b']); wall(p, 'oak', 'x', 6 - T, U, 8, Z2, H2)
def gable(p, x, holes, m='plaster'):
    wall(p, m, 'y', x, T, 6 - T, Z2, H2, holes); c = Z2 + H2; k = PK / RY
    poly(p, m, [(x, 0, c), (x, 6, c), (x, RY, c + PK)], (T, 0, 0))
p = part('Terrace gable', O2['l']); gable(p, U, [(1.4, 3.2, .02, 2.1)]); window(p, 'y', U, 1.4, 3.2, Z2 + .02, Z2 + 2.1, (.5,))
p = part('Side gable', O2['r']); gable(p, 8 - T, [(1.9, 4.1, .5, 2.15)]); window(p, 'y', 8 - T, 1.9, 4.1, Z2 + .5, Z2 + 2.15, (1 / 3, 2 / 3))
# bedroom and study
z = Z2; e2 = 4.9
p = part('Partition', (0, .3, 4.75)); wall(p, 'plaster', 'y', 4.72, T, 4.7, Z2, 2.3, [(3.3, 4.2, 0, 2.02)], .12)
p = part('Bed', (.8, -.5, e2 + .1)); box(p, 'oak', 5.35, 1.35, z + .1, 2.3, 1.85, .22, .03); box(p, 'white', 5.4, 1.4, z + .3, 2.2, 1.75, .24, .08); box(p, 'teal', 5.36, 1.36, z + .4, 1.5, 1.83, .2, .08); box(p, 'oak', 7.62, 1.2, z + .1, .1, 2.15, .95, .03)
for y in (1.52, 2.35): box(p, 'white', 7.05, y, z + .52, .45, .66, .16, .07)
box(p, 'amber', 5.5, 1.36, z + .585, .5, 1.83, .035, .012)
p = part('Night tables', (1.3, .1, e2 + .4)); 
for y in (.75, 3.4): box(p, 'oak', 7.3, y, z, .42, .42, .46, .02); cyl(p, 'clay', 7.52, y + .21, z + .46, .06, .15, 12, .04); cyl(p, 'lamp', 7.52, y + .21, z + .6, .13, .18, 18, .09)
p = part('Wardrobe', (.9, 1.3, e2 + .5)); box(p, 'white', 5.75, 5.2, z, 1.95, .58, 2.05, .02); 
for x in (6.4, 7.05): box(p, 'grey', x, 5.185, z + .05, .012, .02, 1.95)
p = part('Bedroom rug', (.6, -.6, e2 - .25)); box(p, 'cream', 5.0, .85, z, 1.3, 2.9, .025, .01)
p = part('Desk', (-.5, -.7, e2 + .15)); box(p, 'oak', 2.5, .45, z + .7, 1.75, .72, .05, .012); 
for x in (2.55, 4.15): box(p, 'dark', x, .5, z, .05, .62, .7)
box(p, 'black', 2.95, .56, z + .92, .9, .04, .5, .012); box(p, 'screen', 2.98, .6, z + .95, .84, .012, .44); box(p, 'dark', 3.33, .55, z + .75, .14, .1, .2); box(p, 'white', 3.1, .88, z + .75, .5, .16, .02, .006); cyl(p, 'red', 4.0, .8, z + .75, .045, .1, 14)
p = part('Chair', (-.5, .1, e2 + .35)); cyl(p, 'dark', 3.35, 1.55, z, .24, .04, 20); cyl(p, 'dark', 3.35, 1.55, z, .03, .42, 8); box(p, 'amber', 3.1, 1.32, z + .42, .5, .48, .1, .04); box(p, 'amber', 3.1, 1.74, z + .5, .5, .09, .5, .04)
p = part('Shelves', (-.9, 1.0, e2 + .5)); 
for k in range(3): box(p, 'oak', 2.24, 3.45, z + .7 + k * .5, .26, 1.1, .035); [box(p, random.choice(['red', 'teal', 'cream', 'dark', 'mint']), 2.26, 3.5 + i * .09, z + .735 + k * .5, .18, .06, random.uniform(.2, .34)) for i in range(5 + k * 2)]
# ---- roof
c = Z2 + H2; ov = .42; k = PK / RY; th = .16
def slope(p, s, x0=U - .3, x1=8.35):
    y0, y1 = (-ov, RY) if s > 0 else (6 + ov, RY); q = lambda y: c + (y if s > 0 else 6 - y) * k + .02
    poly(p, 'roof', [(x0, y0, q(y0)), (x0, y1, q(y1)), (x0, y1, q(y1) + th), (x0, y0, q(y0) + th)], (x1 - x0, 0, 0))
    n = 15
    for i in range(n + 1): x = x0 + (x1 - x0 - .04) * i / n; poly(p, 'seam', [(x, y0, q(y0) + th), (x, y1, q(y1) + th), (x, y1, q(y1) + th + .05), (x, y0, q(y0) + th + .05)], (.04, 0, 0))
    return q
p = part('Front roof', (0, -1.3, 7.2)); q = slope(p, 1)
for i in range(3):
    for j in range(2): x = 4.35 + i * 1.13; y0 = .45 + j * 1.05; y1 = y0 + .97; z0 = th + .07; poly(p, 'panel', [(x, y0, q(y0) + z0), (x, y1, q(y1) + z0), (x, y1, q(y1) + z0 + .035), (x, y0, q(y0) + z0 + .035)], (1.05, 0, 0))
y0, y1 = 1.0, 2.0; poly(p, 'frame', [(2.7, y0, q(y0) + th), (2.7, y1, q(y1) + th), (2.7, y1, q(y1) + th + .09), (2.7, y0, q(y0) + th + .09)], (.95, 0, 0)); poly(p, 'screen', [(2.78, y0 + .08, q(y0 + .08) + th + .06), (2.78, y1 - .08, q(y1 - .08) + th + .06), (2.78, y1 - .08, q(y1 - .08) + th + .095), (2.78, y0 + .08, q(y0 + .08) + th + .095)], (.79, 0, 0))
p = part('Back roof', (0, 1.3, 7.2)); slope(p, -1); 
p = part('Chimney', (0, 1.6, 8.6)); box(p, 'plaster', 6.6, 3.75, c + 1.1, .55, .55, 1.5); box(p, 'dark', 6.53, 3.68, c + 2.6, .69, .69, .1, .02)

# ------------------------------------------------------------- one mesh with everything
bpy.context.view_layer.update(); dg = bpy.context.evaluated_depsgraph_get()
def join(objs, name):
    for o in S.objects: o.select_set(False)
    out = []
    for o in objs:
        me = bpy.data.meshes.new_from_object(o.evaluated_get(dg)); n = bpy.data.objects.new(o.name, me); S.collection.objects.link(n)
        me.attributes.new('part', 'INT', 'FACE').data.foreach_set('value', [o['part']] * len(me.polygons)); n.select_set(True); out.append(n)
    bpy.context.view_layer.objects.active = out[0]
    if len(out) > 1: bpy.ops.object.join()
    r = bpy.context.view_layer.objects.active; r.name = name; return r
src = [o for o in S.objects if o.type == 'MESH']; is_glass = lambda o: o.data.materials[0].name == 'glass'
if A[1:2] == ['glb']:
    b = next(n for n in MAT['glass'].node_tree.nodes if n.type == 'BSDF_PRINCIPLED'); b.inputs['Alpha'].default_value = .3
    keep = [join([o for o in src if o['part'] == i], n) for i, (n, _) in enumerate(PARTS)]
    for o in src: bpy.data.objects.remove(o)
    for o in keep: o.data.attributes.remove(o.data.attributes['part'])
    bpy.ops.export_scene.gltf(filepath=OUT + '/house.glb', export_format='GLB', export_yup=True, export_texcoords=False); print('GLB'); sys.exit()
solid = join([o for o in src if not is_glass(o)], 'House'); glass = join([o for o in src if is_glass(o)], 'Glass')
for o in src: bpy.data.objects.remove(o)
print('PIEZAS', len(PARTS), 'caras', len(solid.data.polygons), 'tri', sum(len(f.vertices) - 2 for f in solid.data.polygons))
bpy.context.view_layer.objects.active = solid; glass.select_set(False); solid.select_set(True)
bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.mesh.quads_convert_to_tris(); bpy.ops.uv.smart_project(angle_limit=math.radians(66), island_margin=.0016, area_weight=0.0); bpy.ops.object.mode_set(mode='OBJECT')

# ------------------------------------------------------------- light: blue evening outside, warm rooms inside
w = bpy.data.worlds.new('w'); S.world = w; w.use_nodes = True; bg = next(n for n in w.node_tree.nodes if n.type == 'BACKGROUND'); bg.inputs[0].default_value = (.24, .42, .6, 1); bg.inputs[1].default_value = .5
def lamp(kind, loc, power, color, size=.3, rot=None):
    l = bpy.data.lights.new('l', kind); l.energy = power; l.color = color
    if kind == 'SUN': l.angle = .12
    elif kind == 'AREA': l.size = size
    else: l.shadow_soft_size = size
    o = bpy.data.objects.new('l', l); o.location = loc; S.collection.objects.link(o)
    if rot: o.rotation_euler = rot
lamp('SUN', (0, 0, 20), 1.55, (1, .8, .62), rot=(math.radians(58), 0, math.radians(-42)))
W = (1, .66, .36)
for l in [((2.2, 2.4, G + 2.3), 130), ((1.0, 4.8, G + 2.2), 70), ((5.95, 3.4, G + 1.6), 100), ((7.0, 1.4, G + 2.2), 75), ((3.3, 2.2, Z2 + 2.1), 105), ((6.4, 2.6, Z2 + 2.1), 105), ((3.4, 5.1, Z2 + 1.8), 60)]: lamp('POINT', l[0], l[1], W, .35)
S.render.engine = 'CYCLES'; S.cycles.samples = SAMPLES; S.cycles.max_bounces = 6; S.cycles.sample_clamp_indirect = 6; S.cycles.caustics_reflective = S.cycles.caustics_refractive = False
try:
    pr = bpy.context.preferences.addons['cycles'].preferences; pr.compute_device_type = 'METAL'; pr.get_devices(); [setattr(d, 'use', True) for d in pr.devices]; S.cycles.device = 'GPU'
except Exception as x: print('sin GPU', x)
if len(A) > 2:
    gm = MAT['glass']; gb = next(n for n in gm.node_tree.nodes if n.type == 'BSDF_PRINCIPLED'); gb.inputs['Transmission Weight'].default_value = 1; gb.inputs['IOR'].default_value = 1.02
    cam = bpy.data.cameras.new('c'); co = bpy.data.objects.new('c', cam); S.collection.objects.link(co); co.location = (21, -19, 13); co.rotation_euler = (Vector((3.6, 1.2, 2.7)) - co.location).to_track_quat('-Z', 'Y').to_euler(); cam.lens = 52; S.camera = co; S.render.resolution_x, S.render.resolution_y = 1100, 820; S.render.filepath = A[2]; S.cycles.use_denoising = True; S.view_settings.view_transform = 'AgX'; bpy.ops.render.render(write_still=True)
    if SAMPLES < 100: sys.exit()
glass.hide_render = True
RES = 2048; img = bpy.data.images.new('bake', RES, RES, float_buffer=True)
for m in solid.data.materials: n = m.node_tree.nodes.new('ShaderNodeTexImage'); n.image = img; m.node_tree.nodes.active = n
S.render.bake.margin = 6; S.render.bake.use_pass_glossy = S.render.bake.use_pass_transmission = False
bpy.ops.object.bake(type='COMBINED', pass_filter={'DIFFUSE', 'EMIT', 'DIRECT', 'INDIRECT', 'COLOR'})
np.save(OUT + '/light.npy', np.array(img.pixels[:], dtype=np.float32).reshape(RES, RES, 4)[::-1, :, :3])
def dump(o):
    me = o.data; me.calc_loop_triangles(); n = len(me.loops); g = lambda c, k, s, T=np.float32: (lambda a: (c.foreach_get(k, a), a.reshape(-1, s) if s > 1 else a)[1])(np.empty(len(c) * s, T))
    f = np.empty(n, np.int32)
    for q in me.polygons: f[q.loop_start:q.loop_start + q.loop_total] = q.index
    v = g(me.loops, 'vertex_index', 1, np.int32); part = g(me.attributes['part'].data, 'value', 1, np.int32)[f]; mi = g(me.polygons, 'material_index', 1, np.int32)[f]; rough = np.array([m['rough'] for m in me.materials])[mi]
    return dict(pos=g(me.vertices, 'co', 3)[v], nrm=g(me.corner_normals, 'vector', 3), uv=g(me.uv_layers[0].data, 'uv', 2) if me.uv_layers else np.zeros((n, 2)), part=part, rough=rough, tri=g(me.loop_triangles, 'loops', 3, np.int32))
a, b = dump(solid), dump(glass); np.savez(OUT + '/house.npz', off=np.array([p[1] for p in PARTS]), names=np.array([p[0] for p in PARTS]), **{'s_' + k: v for k, v in a.items()}, **{'g_' + k: v for k, v in b.items()})
print('LISTO')
