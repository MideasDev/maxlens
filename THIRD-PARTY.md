# Credits and licences

MaxLens is free software under the GNU General Public License, version 3 or later (see `LICENSE`).

The `.max` format is not documented by Autodesk. The reader in `core/` was written in Rust from the research and
Python code of these projects, and it is distributed under the same licence for that reason:

- **BlenderMax** (© 2026 BlenderMax contributors: eboye, Tzeentchnet and others), GPL-3.0-or-later. <https://github.com/eboye/BlenderMax>
- **io_scene_max** (© 2023-2026 Sebastian Schrand, © 2017-2022 Jens M. Plonka, © 2005-2018 Philippe Lagadec), GPL-2.0-or-later. <https://github.com/nrgsille76/io_scene_max>
- **FengLvv/io_scene_max**, GPL-2.0-or-later, by way of BlenderMax.

The readers for the other formats were written for MaxLens from public descriptions of each one, and from the
specifications of Khronos for glTF 2.0 and `EXT_meshopt_compression`, of the Draco bitstream, and of the 3MF Consortium for 3MF and its extensions.

Libraries: `flate2`, `image` and their dependencies (MIT or Apache-2.0), `earcutr` (ISC), three.js (MIT, web only). The website uses the Archivo typeface (SIL Open Font License 1.1).

3ds Max is a trademark of Autodesk, Inc. MaxLens is not affiliated with or endorsed by Autodesk.

The house of the website is our own: `site/tools/house.py` builds it in Blender. The car in the README picture is [ToyCar](https://github.com/KhronosGroup/glTF-Sample-Models/tree/main/2.0/ToyCar) by Guido Odendahl, public domain (CC0).
