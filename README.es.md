# MaxLens

[English](README.md)

Visor y conversor de escenas `.max` de 3ds Max, sin 3ds Max, y de archivos 3DS, FBX, OBJ, STL, PLY, GLB y 3MF. Un solo motor en Rust, usado por la app de Mac y por la web.

| Carpeta | Qué es |
|---|---|
| `core/` | Motor: lee todos los formatos, reconstruye geometría y materiales, exporta GLB, FBX, OBJ, USDZ, STL, PLY y 3MF |
| `mac/` | App nativa (SwiftUI y SceneKit), vista previa y miniaturas del Finder |
| `web/` | Versión web: el motor en WebAssembly, dentro del navegador |
| `site/` | Las páginas de [maxlens.app](https://maxlens.app): `node site/build.mjs` después de compilar la web |
| `dist/` | Resultados listos para usar: `MaxLens.app` y `web/` |

## Compilar

App universal (Apple Silicon e Intel) en `dist/MaxLens.app`:

```bash
./mac/build.sh
```

Requisitos: [Rust](https://rustup.rs), Xcode para la app y Node 22 para la web. Antes de la primera compilación:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin wasm32-unknown-unknown && npm --prefix web ci
```

Web estática en `dist/web` (sirve en cualquier alojamiento, no necesita servidor propio):

```bash
npm --prefix web run wasm && npm --prefix web run build
```

Está en inglés, español, portugués, francés y alemán. Para mostrarla dentro de otra página de la misma web, ponla en un marco con `?embed=1&lang=es&theme=dark`.

### Instalar la web como app

En Chrome y Edge aparece el botón «Instalar app». Una vez instalada:

- Funciona sin conexión: la primera visita guarda una copia completa (unos 3,5 MB).
- En Windows, Linux, ChromeOS y Mac abre los `.max` con doble clic, tras aceptar el permiso que pide el navegador. El archivo llega solo, así que las texturas hay que añadirlas aparte.
- Cuando se publica una versión nueva sale un aviso; nunca se recarga con una escena abierta sin que lo pidas.

En Safari se instala con Archivo › Añadir al Dock, sin doble clic en archivos. Firefox de escritorio puede usar la web sin conexión, pero no siempre instalarla.

Requisitos al publicar: HTTPS, y que `sw.js` e `index.html` no se guarden en caché mucho tiempo. La lista de archivos de la copia la genera `web/vite.config.js` en cada compilación.

### Línea de órdenes

```bash
cd core && cargo build --release
```

El último parámetro son los metros por unidad (0.0254 = pulgadas). Sin él se usa la unidad del archivo:

```bash
core/target/release/maxlens convert escena.max salida/ glb,fbx 0.0254
```

## Qué abre

| Formato | Notas |
|---|---|
| `.max` | Ver más abajo |
| `.3ds` | Materiales, grupos de suavizado, jerarquía, instancias, cámaras y luces |
| `.fbx` | Versiones 6 y 7, binario y texto. Personajes y formas en la pose guardada, texturas incrustadas |
| `.obj` | Con su `.mtl` y sus texturas. Color de vértice |
| `.stl`, `.ply` | Binario y texto. Color de vértice en PLY |
| `.glb`, `.gltf` | glTF 2.0, incluidas las compresiones Draco y Meshopt, con personajes y formas en la pose guardada |
| `.3mf` | Componentes, colores, materiales y texturas, celosías de barras y archivos de producción. Colores de filamento, zonas pintadas y volúmenes auxiliares de Bambu Studio, OrcaSlicer, PrusaSlicer y Cura |

Los 3MF se escriben en milímetros, con la escena como un solo objeto hecho de piezas, sus colores y sus texturas.

Decide el contenido, no la extensión. OBJ, STL y PLY no dicen qué eje es el vertical: se supone el habitual y se puede cambiar.

## Qué reconstruye de `.max`

- Editable Mesh y Editable Poly con UV, grupos de suavizado, normales explícitas y color de vértice. FBX y OBJ conservan los polígonos originales.
- Primitivas estándar y extendidas principales, splines, textos (con el contorno exacto guardado en el archivo, sin necesitar la fuente), booleanas.
- Modificadores: Extrude, Lathe, Bevel, Edit Mesh, Edit Poly (parcial), Edit Spline, UVW Map, Unwrap UVW, Symmetry, Mirror, Shell, TurboSmooth, MeshSmooth, Bend, Taper, Twist, Smooth, Normal, Material, XForm, Edit Normals.
- Materiales Standard, Physical, V-Ray, Corona, Arnold, Architectural, Arch & Design, Raytrace y Multi/Sub-Object, convertidos a PBR.

## Límites conocidos

- No exporta animaciones ni esqueletos: los personajes salen en su pose original.
- No reconstruye partículas, proxies de V-Ray, referencias externas (XRef), superficies NURBS ni objetos de plugins sin malla guardada. La ficha «Fidelidad» indica qué falta en cada escena.
- Puertas pivotantes y ventanas Awning son aproximadas; otros tipos de puertas y ventanas no se reconstruyen.
- No lee todavía las texturas KTX2 de glTF. Las nubes de puntos no tienen superficies que convertir.
- Los 3MF cifrados, o que solo llevan capas o funciones volumétricas, no tienen superficies que mostrar. Los volúmenes negativos no se restan.
- USDZ no conserva el color de vértice.
- macOS enseña FBX y GLB con su propia extensión, así que el Finder puede no mostrarlos.
- Un `.max` no declara de forma fiable su unidad. Se supone pulgadas, el valor inicial de 3ds Max, y se puede cambiar.
- Los `.max` no llevan las texturas dentro: hay que tenerlas junto a la escena o indicar su carpeta.

## Pruebas

```bash
cd core && cargo test --profile quick
```

Con `MAXDIR=carpeta` delante, además altera al azar los archivos 3D de esa carpeta y comprueba que nada se cuelga ni falla.

Licencia GPL-3.0 o posterior. Créditos en [THIRD-PARTY.md](THIRD-PARTY.md).
