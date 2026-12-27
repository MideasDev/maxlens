// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

const es = {
  docTitle: 'MaxLens: ver y convertir archivos .max de 3ds Max', files: 'Archivos',
  title: 'Suelta aquí tu archivo .max', lead: 'Mira escenas de 3ds Max y conviértelas a GLB, FBX, OBJ, USDZ, STL o PLY. Sin 3ds Max y sin instalar nada.',
  open: 'Abrir archivos', folder: 'Abrir carpeta con texturas', privacy: 'El archivo se lee en tu navegador. No se sube a ningún servidor.', source: 'Código abierto, licencia GPL-3.0', add: 'Añadir', install: 'Instalar app', newVersion: 'Hay una versión nueva.', reload: 'Actualizar',
  convertTo: 'Convertir a', options: 'Opciones', convert: 'Convertir', onlyThis: 'Solo este', convertAll: n => `Convertir ${n} archivos`, converting: 'Convirtiendo…', reading: 'Leyendo la escena…',
  scene: 'Escena', objects: 'Objetos', materials: 'Materiales', saved: 'Guardado con', before: 'Anterior a 2011', size: 'Medidas', unit: 'Unidad', triangles: 'Triángulos', polygons: 'polígonos', camlights: 'Cámaras y luces',
  textures: 'Texturas', found: 'Encontradas', addTextures: 'Añadir texturas o carpeta', fidelity: 'Fidelidad', perfect: 'Todo reconstruido', search: 'Buscar objeto', showAll: 'Mostrar todo', more: n => `y ${n} más`,
  up: 'Eje vertical', upAuto: 'El habitual de cada formato', withTextures: 'Incluir texturas', withHidden: 'Incluir objetos ocultos', units: { in: 'Pulgadas (3ds Max)', mm: 'Milímetros', cm: 'Centímetros', m: 'Metros', ft: 'Pies' },
  look: 'Materiales y texturas', clay: 'Arcilla', wire: 'Alambre', normals: 'Normales', mesh: 'Ver la malla encima', cut: 'Cortar por altura para ver el interior', frame: 'Encuadrar todo', views: 'Punto de vista', picture: 'Guardar imagen',
  iso: 'Perspectiva', front: 'Frente', back: 'Detrás', left: 'Izquierda', right: 'Derecha', top: 'Arriba', frameOne: 'Encuadrar', isolate: 'Aislar', hide: 'Ocultar', visible: 'Mostrar u ocultar', wireColor: 'Color de objeto', noMaterial: 'Sin material', close: 'Cerrar', opacity: 'opacidad',
  uses: { glb: 'Web, Blender, Unity, realidad aumentada', fbx: 'Maya, Cinema 4D, Unreal, Unity', obj: 'Compatible con casi todo', usdz: 'iPhone, iPad y Vista Rápida', stl: 'Impresión 3D, en milímetros', ply: 'Mallas con color' },
  errors: { notMax: 'No es una escena de 3ds Max. OmniPage y PaperPort también usan la extensión .max.', damaged: 'El archivo está incompleto o dañado.', empty: 'La escena está vacía.', nothing: 'No hay ningún objeto visible que convertir.', export: 'No se ha podido escribir este formato.', none: 'No hay ningún archivo .max en lo que has soltado.' },
  issues: { approx: w => `${w}: reconstruido de forma aproximada`, modifier: w => `Modificador «${w}» no aplicado`, pose: w => `${w}: se muestra la pose original`, compound: w => `${w}: solo se muestra su primera pieza`, object: w => `Tipo de objeto «${w}» no compatible`, proxy: w => `${w}: la geometría está en otro archivo`, xref: () => 'Referencia externa a otro archivo .max', boolean: () => 'Booleana no calculada: se muestra la pieza original', damaged: () => 'Datos dañados' },
}
const en = {
  docTitle: 'MaxLens: view and convert 3ds Max .max files', files: 'Files',
  title: 'Drop your .max file here', lead: 'View 3ds Max scenes and convert them to GLB, FBX, OBJ, USDZ, STL or PLY. No 3ds Max, nothing to install.',
  open: 'Open files', folder: 'Open folder with textures', privacy: 'The file is read inside your browser. It is never uploaded.', source: 'Open source, GPL-3.0 licence', add: 'Add', install: 'Install app', newVersion: 'A new version is ready.', reload: 'Update',
  convertTo: 'Convert to', options: 'Options', convert: 'Convert', onlyThis: 'Only this', convertAll: n => `Convert ${n} files`, converting: 'Converting…', reading: 'Reading the scene…',
  scene: 'Scene', objects: 'Objects', materials: 'Materials', saved: 'Saved with', before: 'Before 2011', size: 'Size', unit: 'Unit', triangles: 'Triangles', polygons: 'polygons', camlights: 'Cameras and lights',
  textures: 'Textures', found: 'Found', addTextures: 'Add textures or folder', fidelity: 'Fidelity', perfect: 'Everything was rebuilt', search: 'Find object', showAll: 'Show everything', more: n => `and ${n} more`,
  up: 'Up axis', upAuto: 'Usual for each format', withTextures: 'Include textures', withHidden: 'Include hidden objects', units: { in: 'Inches (3ds Max)', mm: 'Millimetres', cm: 'Centimetres', m: 'Metres', ft: 'Feet' },
  look: 'Materials and textures', clay: 'Clay', wire: 'Wireframe', normals: 'Normals', mesh: 'Overlay the mesh', cut: 'Cut by height to see inside', frame: 'Frame everything', views: 'Point of view', picture: 'Save picture',
  iso: 'Perspective', front: 'Front', back: 'Back', left: 'Left', right: 'Right', top: 'Top', frameOne: 'Frame', isolate: 'Isolate', hide: 'Hide', visible: 'Show or hide', wireColor: 'Object colour', noMaterial: 'No material', close: 'Close', opacity: 'opacity',
  uses: { glb: 'Web, Blender, Unity, AR', fbx: 'Maya, Cinema 4D, Unreal, Unity', obj: 'Works almost everywhere', usdz: 'iPhone, iPad and Quick Look', stl: '3D printing, in millimetres', ply: 'Coloured meshes' },
  errors: { notMax: 'This is not a 3ds Max scene. OmniPage and PaperPort also use the .max extension.', damaged: 'The file is incomplete or damaged.', empty: 'The scene is empty.', nothing: 'There is no visible object to convert.', export: 'This format could not be written.', none: 'There is no .max file in what you dropped.' },
  issues: { approx: w => `${w}: rebuilt approximately`, modifier: w => `Modifier “${w}” not applied`, pose: w => `${w}: shown in its original pose`, compound: w => `${w}: only its first part is shown`, object: w => `Object type “${w}” not supported`, proxy: w => `${w}: its geometry is in another file`, xref: () => 'External reference to another .max file', boolean: () => 'Boolean not computed: showing the original part', damaged: () => 'Damaged data' },
}
export const lang = (navigator.language || 'en').startsWith('es') ? 'es' : 'en'
export const t = lang === 'es' ? es : en
export const num = (v, o) => new Intl.NumberFormat(lang, o).format(v)
