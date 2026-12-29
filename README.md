# MaxLens

View 3D files, look inside them and convert them, in the browser or on the Mac. It opens `.max` scenes, along with 3DS, FBX, OBJ, GLB, 3MF, STL and PLY. [Español](README.es.md)

### [Open it at maxlens.app](https://maxlens.app)

[![A film camera in 3D with a round lens over it that shows its wireframe](site/assets/share.jpg)](https://maxlens.app)

Nothing to install and no account. If you have no file at hand, [try it with this camera](https://maxlens.app/app/?sample=camera).

- **Convert** to GLB, FBX, OBJ, USDZ, STL, 3MF and PLY, one file or whole folders at a time.
- **Look inside** with materials and textures, wireframe, a height cut for interiors, and an object tree.
- **Private:** files are read on your own device and never uploaded.
- **Honest:** a Fidelity panel lists whatever was approximated or could not be rebuilt in each scene.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/assets/app-en-dark.webp">
  <img src="site/assets/app-en-light.webp" alt="The camera opened in MaxLens, with its list of objects and the export formats">
</picture>

## Where it runs

| System | How |
|---|---|
| Windows, Linux, ChromeOS | In the browser. Chrome and Edge can install it as an app, with its own window |
| macOS | In the browser, as an installed app, or as the native app of this repository, with Finder thumbnails and space bar previews for `.max`, `.3ds` and `.3mf` |
| Android, iPhone, iPad | In the browser, or from the home screen |

After the first visit the web version also works offline. There is no signed download of the Mac app yet: for now you [build it](#build).

## What is in here

One engine written in Rust does the reading and exporting. The Mac app links it natively and the web app runs it as WebAssembly.

| Folder | Contents |
|---|---|
| `core/` | Readers, geometry and material reconstruction, exporters |
| `mac/` | Native app (SwiftUI, SceneKit) and the two Finder extensions |
| `web/` | Browser version, installable and usable offline |
| `site/` | The pages of [maxlens.app](https://maxlens.app), with their live 3D camera |

## Build

You need [Rust](https://rustup.rs), Xcode for the Mac app, and Node 22 for the web app. Before the first build:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin wasm32-unknown-unknown && npm --prefix web ci
```

**Mac app**, universal, in `dist/MaxLens.app` (macOS 14 or later):

```bash
./mac/build.sh
```

It is signed ad hoc. Set `SIGN="Developer ID Application: …"` to use your own certificate.

**Web app**, plain static files in `dist/web`:

```bash
npm --prefix web run wasm && npm --prefix web run build
```

It speaks English, Spanish, Portuguese, French and German. The address can change how it starts:

| Parameter | Effect |
|---|---|
| `lang=es` | Language: `en`, `es`, `pt`, `fr` or `de` |
| `to=stl` | Starts with that output format chosen |
| `embed=1` | For a frame inside another page of the same site. Add `theme=dark` or `theme=light` |
| `view=convert` | With `embed=1`, only the converter: the model, its size and the formats |

Serve it over HTTPS and avoid long caching of `sw.js` and `index.html`.

**Website**, in `dist/site`, with the web app under `/app/`. Build the web app first:

```bash
node site/build.mjs
```

The camera is made and lit by a script, `site/tools/camera.py`, that runs in Blender.

**Command line:**

```bash
cd core && cargo build --release
```

The last argument is metres per scene unit (0.0254 = inches). Without it, the unit of the file is used. One more sets the unit of OBJ and PLY:

```bash
core/target/release/maxlens convert scene.max output/ glb,fbx 0.0254
```

## What it opens

| Format | Notes |
|---|---|
| `.max` | See below |
| `.3ds` | Materials, smoothing groups, hierarchy, instances, cameras and lights |
| `.fbx` | Versions 6 and 7, binary and text. Skins and shape keys in the saved pose, embedded textures |
| `.obj` | With its `.mtl` and textures. Vertex colours |
| `.stl`, `.ply` | Binary and text. PLY vertex colours |
| `.glb`, `.gltf` | glTF 2.0, including Draco and Meshopt compression, skins and morph targets in the saved pose |
| `.3mf` | Components, colours, materials and textures, beam lattices, production files. Filament colours, painted areas and helper volumes from Bambu Studio, OrcaSlicer, PrusaSlicer and Cura |

3MF files are written in millimetres, with a scene as one object made of parts, its colours and its textures.

The contents decide the format, not the extension. OBJ, STL and PLY do not say which axis points up: MaxLens assumes the usual one and lets you change it.

## What it rebuilds from `.max`

- Editable Mesh and Editable Poly with UVs, smoothing groups, explicit normals and vertex colours. FBX and OBJ keep the original polygons.
- Standard primitives and the main extended ones, splines, Booleans, and text drawn from the outlines stored in the file, so the font is not needed.
- Modifiers: Extrude, Lathe, Bevel, Edit Mesh, Edit Poly (partly), Edit Spline, UVW Map, Unwrap UVW, Symmetry, Mirror, Shell, TurboSmooth, MeshSmooth, Bend, Taper, Twist, Smooth, Normal, Material, XForm, Edit Normals.
- Standard, Physical, V-Ray, Corona, Arnold, Architectural, Arch & Design, Raytrace and Multi/Sub-Object materials, converted to PBR.

Compared with 34 public scenes and their official glTF exports, 405 of 440 objects land in the same position. The other 35 belong to skinned characters, to one animated scene, and to two cones.

## Known limits

- Animation and skeletons are not exported. Characters appear in their original pose.
- Particles, V-Ray proxies, XRefs, NURBS and plug-in objects without a stored mesh are not rebuilt.
- Pivot doors and awning windows are approximate. Other doors and windows are missing.
- KTX2 textures in glTF files cannot be read yet. Point clouds have no surfaces to convert.
- 3MF files that are encrypted, or that hold only slices or volumetric functions, have no surfaces to show. Negative volumes are not subtracted.
- USDZ files do not keep vertex colours.
- macOS handles FBX and GLB previews with its own extension, so Finder may not show them.
- OBJ and PLY do not say which unit they use. Coming from STL, 3MF, OBJ or PLY, MaxLens keeps the numbers of the file; from the rest it writes metres. Options has another unit if you need it. STL and 3MF are always written in millimetres.
- `.max` files do not reliably say which unit they use. MaxLens assumes inches, the 3ds Max default, and lets you change it.
- `.max` files do not contain their textures. Keep them next to the scene or point MaxLens to their folder.

## Tests

```bash
cd core && cargo test --profile quick
```

Set `MAXDIR` to a folder of 3D files to also corrupt them at random and check that nothing hangs or crashes.

## Licence

GPL-3.0-or-later. The reader builds on the work of BlenderMax and io_scene_max: see [THIRD-PARTY.md](THIRD-PARTY.md).

3ds Max is a trademark of Autodesk, Inc. MaxLens is not affiliated with or endorsed by Autodesk.
