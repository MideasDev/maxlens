# MaxLens

Mira archivos 3D, míralos por dentro y conviértelos, en el navegador o en el Mac. Abre escenas `.max`, y también 3DS, FBX, OBJ, GLB, 3MF, STL y PLY. [English](README.md)

### [Ábrelo en maxlens.app](https://maxlens.app/es/)

[![Una cámara de fotos en 3D con una lente redonda que deja ver su malla](site/assets/share.jpg)](https://maxlens.app/es/)

No hay que instalar nada ni crear una cuenta. Si no tienes un archivo a mano, [prueba con esta cámara](https://maxlens.app/app/?lang=es&sample=camera).

- **Convierte** a GLB, FBX, OBJ, USDZ, STL, 3MF y PLY, archivo a archivo o carpetas enteras.
- **Mira por dentro** con materiales y texturas, en alambre, con un corte por altura para los interiores y con la lista de objetos.
- **Privado:** los archivos se leen en tu dispositivo y no se suben.
- **Honesto:** el panel «Fidelidad» enumera lo que se ha aproximado o no se ha podido reconstruir en cada escena.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/assets/app-es-dark.webp">
  <img src="site/assets/app-es-light.webp" alt="La cámara abierta en MaxLens, con su lista de objetos y los formatos de salida">
</picture>

## Dónde funciona

| Sistema | Cómo |
|---|---|
| Windows, Linux, ChromeOS | En el navegador. Chrome y Edge pueden instalarlo como app, con su propia ventana |
| macOS | En el navegador, como app instalada o con la app nativa de este repositorio, que añade miniaturas y vista previa en el Finder para `.max`, `.3ds` y `.3mf` |
| Android, iPhone, iPad | En el navegador o desde la pantalla de inicio |

Tras la primera visita, la versión web funciona también sin conexión. Todavía no hay una descarga firmada de la app de Mac: de momento hay que [compilarla](#compilar).

## Qué hay aquí

Un solo motor en Rust lee y escribe los archivos. La app de Mac lo usa directamente, y la web lo ejecuta como WebAssembly.

| Carpeta | Qué es |
|---|---|
| `core/` | Motor: lee todos los formatos, reconstruye geometría y materiales, exporta GLB, FBX, OBJ, USDZ, STL, PLY y 3MF |
| `mac/` | App nativa (SwiftUI y SceneKit), vista previa y miniaturas del Finder |
| `web/` | Versión web: el motor en WebAssembly, dentro del navegador |
| `site/` | Las páginas de [maxlens.app](https://maxlens.app), con su cámara 3D en vivo |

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

Está en inglés, español, portugués, francés y alemán. La dirección puede cambiar cómo empieza:

| Parámetro | Efecto |
|---|---|
| `lang=es` | Idioma: `en`, `es`, `pt`, `fr` o `de` |
| `to=stl` | Empieza con ese formato de salida elegido |
| `embed=1` | Para un marco dentro de otra página de la misma web. Admite `theme=dark` o `theme=light` |
| `view=convert` | Con `embed=1`, solo el conversor: el modelo, sus medidas y los formatos |

Las páginas de maxlens.app, en `dist/site`, con la app en `/app/`. Antes hay que compilar la web:

```bash
node site/build.mjs
```

La cámara la crea e ilumina un programa, `site/tools/camera.py`, que se ejecuta en Blender.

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

El último parámetro son los metros por unidad (0.0254 = pulgadas). Sin él se usa la unidad del archivo. Uno más fija la unidad de OBJ y PLY:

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
- OBJ y PLY no dicen en qué unidad están. Si vienes de STL, 3MF, OBJ o PLY, MaxLens conserva los números del archivo; desde los demás escribe metros. En Opciones puedes elegir otra unidad. STL y 3MF se escriben siempre en milímetros.
- Un `.max` no declara de forma fiable su unidad. Se supone pulgadas, el valor inicial de 3ds Max, y se puede cambiar.
- Los `.max` no llevan las texturas dentro: hay que tenerlas junto a la escena o indicar su carpeta.

## Pruebas

```bash
cd core && cargo test --profile quick
```

Con `MAXDIR=carpeta` delante, además altera al azar los archivos 3D de esa carpeta y comprueba que nada se cuelga ni falla.

Licencia GPL-3.0 o posterior. Créditos en [THIRD-PARTY.md](THIRD-PARTY.md).
