// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import SwiftUI

// MARK: Files

struct FileRow: View {
    @ObservedObject var item: Item
    var body: some View {
        HStack(spacing: 10) {
            ZStack {
                RoundedRectangle(cornerRadius: 7, style: .continuous).fill(.quaternary.opacity(0.6))
                if let t = item.thumbnail { Image(nsImage: t).resizable().scaledToFit().padding(2) }
                else if case .failed = item.state { Image(systemName: "exclamationmark.triangle").foregroundStyle(.orange) }
                else { ProgressView().controlSize(.small) }
            }.frame(width: 44, height: 44)
            VStack(alignment: .leading, spacing: 2) {
                Text(item.name).lineLimit(1).truncationMode(.middle)
                detail.font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer(minLength: 0)
            switch item.job {
            case .none: EmptyView()
            case .queued: Image(systemName: "clock").foregroundStyle(.tertiary)
            case .working: ProgressView().controlSize(.small)
            case .done(let u): Button { NSWorkspace.shared.activateFileViewerSelecting(u) } label: { Image(systemName: "checkmark.circle.fill").foregroundStyle(.green) }.buttonStyle(.plain).help(L("Mostrar en el Finder", "Show in Finder"))
            case .failed(let e): Image(systemName: "xmark.octagon.fill").foregroundStyle(.red).help(e)
            }
        }.padding(.vertical, 3)
    }
    @ViewBuilder private var detail: some View {
        switch item.state {
        case .waiting: Text(L("Leyendo…", "Reading…"))
        case .ready: Text((item.format == "max" ? "" : item.format.uppercased() + " · ") + L("\(item.objects.formatted()) objetos · \(item.triangles.formatted(.number.notation(.compactName))) triángulos", "\(item.objects.formatted()) objects · \(item.triangles.formatted(.number.notation(.compactName))) triangles"))
        case .failed(let e): Text(e).help(e)
        }
    }
}

// MARK: Inspector

struct Inspector: View {
    @EnvironmentObject var model: Model
    @ObservedObject var opened: Opened
    @State private var tab = 0
    var body: some View {
        VStack(spacing: 0) {
            Picker("", selection: $tab) {
                Text(L("Escena", "Scene")).tag(0); Text(L("Objetos", "Objects")).tag(1); Text(L("Materiales", "Materials")).tag(2)
            }.pickerStyle(.segmented).labelsHidden().padding(10)
            Divider()
            switch tab { case 1: ObjectTree(opened: opened); case 2: MaterialList(opened: opened); default: SceneInfo(opened: opened) }
        }
    }
}

struct SceneInfo: View {
    @EnvironmentObject var model: Model
    @ObservedObject var opened: Opened
    @ObservedObject var item: Item
    init(opened: Opened) { self.opened = opened; item = opened.item }
    private var size: String {
        guard let b = opened.builder.bounds(nil) else { return "—" }
        let s = (b.max - b.min) * Float(SceneUnit.all.first { $0.id == item.unit }?.metres ?? 1), k: (Float, String) = s.max() < 0.02 ? (1000, "mm") : s.max() < 1 ? (100, "cm") : (1, "m")
        // SceneKit is Y up: width × depth × height
        return [s.x, s.z, s.y].map { Double($0 * k.0).formatted(.number.precision(.significantDigits(1...4))) }.joined(separator: " × ") + " \(k.1)"
    }
    private var release: String {
        guard let v = Double(opened.document.info.version) else { return L("Anterior a 2011", "Before 2011") }
        // Internal version 9 onwards maps to the product year.
        return v >= 9 ? "3ds Max \(Int(v) + 1998)" : "3ds Max \(Int(v))"
    }
    var body: some View {
        let d = opened.document, i = d.info
        let missing = i.lacks + opened.missing, total = i.needs.count + i.textures.count
        let issues = Dictionary(grouping: i.issues.map { ($0, "") } + i.nodes.flatMap { n in n.issues.map { ($0, n.name) } }, by: { $0.0 }).sorted { ($0.key.serious ? 0 : 1, $0.key.text) < ($1.key.serious ? 0 : 1, $1.key.text) }
        Form {
            Section(L("Archivo", "File")) {
                if i.format == "max" { LabeledContent(L("Guardado con", "Saved with"), value: release) } else {
                    LabeledContent(L("Formato", "Format"), value: i.format == "fbx" ? "FBX \(i.version)" : i.format == "gltf" ? "glTF" : i.format.uppercased())
                    if !i.by.isEmpty { LabeledContent(L("Guardado con", "Saved with")) { Text(i.by).lineLimit(1).truncationMode(.tail).help(i.by) } }
                }
                LabeledContent(L("Medidas", "Size"), value: size)
                Picker(L("Unidad", "Unit"), selection: Binding { item.unit } set: { model.setUnit($0, item) }) { ForEach(SceneUnit.all) { Text($0.name).tag($0.id) } }
                if i.guessUp { Picker(L("Eje vertical del archivo", "Up axis of the file"), selection: Binding { i.yUp } set: { model.setUp($0, item) }) { Text("Y").tag(true); Text("Z").tag(false) } }
            }
            Section(L("Contenido", "Contents")) {
                LabeledContent(L("Objetos", "Objects"), value: d.objects.formatted())
                LabeledContent(L("Triángulos", "Triangles"), value: d.triangles.formatted())
                LabeledContent(L("Materiales", "Materials"), value: i.materials.count.formatted())
                let c = i.nodes.filter { $0.camera != nil }.count, l = i.nodes.filter { $0.light != nil }.count
                if c + l > 0 { LabeledContent(L("Cámaras y luces", "Cameras and lights"), value: "\(c) · \(l)") }
            }
            if total > 0 {
                Section(L("Texturas", "Textures")) {
                    LabeledContent(L("Encontradas", "Found"), value: "\(total - missing.count) / \(total)")
                    ForEach(missing.prefix(12), id: \.self) { t in Label(t.split(whereSeparator: { "\\/".contains($0) }).last.map(String.init) ?? t, systemImage: "photo.badge.exclamationmark").font(.caption).foregroundStyle(.secondary).help(t).lineLimit(1).truncationMode(.middle) }
                    if missing.count > 12 { Text(L("y \(missing.count - 12) más", "and \(missing.count - 12) more")).font(.caption).foregroundStyle(.secondary) }
                    if !opened.missing.isEmpty { Button(L("Buscar en una carpeta…", "Look in a folder…")) { model.locateTextures() } }
                }
            }
            Section(L("Fidelidad", "Fidelity")) {
                if issues.isEmpty { Label(L("Todo reconstruido", "Everything was rebuilt"), systemImage: "checkmark.seal").foregroundStyle(.green) }
                ForEach(issues, id: \.key) { k, v in
                    VStack(alignment: .leading, spacing: 2) {
                        Label(k.text, systemImage: k.serious ? "exclamationmark.triangle" : "info.circle").foregroundStyle(k.serious ? .orange : .secondary)
                        if !v[0].1.isEmpty { Text(v.prefix(4).map(\.1).joined(separator: ", ") + (v.count > 4 ? "… (\(v.count))" : "")).font(.caption).foregroundStyle(.secondary).lineLimit(2) }
                    }
                }
            }
        }.formStyle(.grouped)
    }
}

struct ObjectTree: View {
    @ObservedObject var opened: Opened
    @State private var query = ""
    struct Row: Identifiable { let id: Int; var kids: [Row]? }
    private var tree: [Row] {
        let n = opened.document.info.nodes
        var kids: [Int: [Int]] = [:]
        for i in n.indices { kids[n[i].parent, default: []].append(i) }
        if !query.isEmpty { return n.indices.filter { n[$0].name.localizedCaseInsensitiveContains(query) || n[$0].class.localizedCaseInsensitiveContains(query) }.map { Row(id: $0, kids: nil) } }
        func row(_ i: Int, _ d: Int) -> Row { Row(id: i, kids: d < 200 ? kids[i].map { $0.map { row($0, d + 1) } } : nil) }
        return (kids[-1] ?? []).map { row($0, 0) }
    }
    private func icon(_ k: String) -> String { ["group": "folder", "mesh": "cube", "shape": "scribble", "camera": "video", "light": "lightbulb"][k] ?? "scope" }
    var body: some View {
        VStack(spacing: 0) {
            HStack {
                TextField(L("Buscar objeto", "Find object"), text: $query).textFieldStyle(.roundedBorder)
                Button { opened.showAll() } label: { Image(systemName: "eye") }.help(L("Mostrar todo", "Show everything"))
            }.padding(10)
            List(tree, children: \.kids, selection: $opened.selected) { r in
                let n = opened.document.info.nodes[r.id], on = opened.visible(r.id)
                HStack(spacing: 6) {
                    Image(systemName: icon(n.kind)).foregroundStyle(.secondary).frame(width: 16)
                    Text(n.name).lineLimit(1).opacity(on ? 1 : 0.45)
                    if n.issues.contains(where: \.serious) { Image(systemName: "exclamationmark.triangle").font(.caption).foregroundStyle(.orange) }
                    Spacer(minLength: 0)
                    Button { opened.set(opened.family(r.id), !on) } label: { Image(systemName: on ? "eye" : "eye.slash").foregroundStyle(on ? .tertiary : .secondary) }.buttonStyle(.plain)
                }
                .contextMenu { Button(L("Aislar", "Isolate")) { opened.isolate(r.id) }; Button(L("Mostrar todo", "Show everything")) { opened.showAll() } }
            }.listStyle(.sidebar).scrollContentBackground(.hidden)
        }
    }
}

struct MaterialList: View {
    @ObservedObject var opened: Opened
    var body: some View {
        let m = opened.document.info.materials
        List(m.indices, id: \.self) { i in
            HStack(spacing: 10) {
                swatch(i).frame(width: 34, height: 34).clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous)).overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(.separator))
                VStack(alignment: .leading, spacing: 2) {
                    Text(m[i].class == "Wire" ? L("Color de objeto", "Object colour") : m[i].name).lineLimit(1)
                    Text(detail(m[i])).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
            }.padding(.vertical, 2)
        }.listStyle(.sidebar).scrollContentBackground(.hidden)
    }
    private func detail(_ m: MaxDocument.Info.Material) -> String {
        var p = [m.class == "Wire" ? L("Sin material", "No material") : m.class]
        if m.opacity < 0.99 { p.append(L("opacidad", "opacity") + " \(Int(m.opacity * 100)) %") }
        if m.metallic > 0.3 { p.append(L("metal", "metal")) }
        if !m.known { p.append(L("aproximado", "approximate")) }
        return p.joined(separator: " · ")
    }
    @ViewBuilder private func swatch(_ i: Int) -> some View {
        if let d = opened.document.image(i, .base), let img = NSImage(data: d) { Image(nsImage: img).resizable().scaledToFill() } else {
            let c = opened.document.factor(i).color
            Color(.sRGBLinear, red: Double(c[0]), green: Double(c[1]), blue: Double(c[2]))
        }
    }
}

// MARK: Conversion bar

struct ConvertBar: View {
    @EnvironmentObject var model: Model
    @State private var options = false
    var body: some View {
        // Drops the captions before anything gets clipped in narrow windows.
        ViewThatFits(in: .horizontal) { row(true); row(false) }
            .padding(.horizontal, 16).padding(.vertical, 10).frame(maxWidth: .infinity).background(.bar)
    }
    private func row(_ wide: Bool) -> some View {
        let t = model.targets
        return HStack(spacing: wide ? 12 : 8) {
            if wide { Text(L("Convertir a", "Convert to")).foregroundStyle(.secondary).fixedSize() }
            HStack(spacing: 5) {
                ForEach(Format.all) { f in
                    let on = model.formats.contains(f.id)
                    Button { if on { model.formats.remove(f.id) } else { model.formats.insert(f.id) } } label: {
                        Text(f.label).font(.callout.weight(.medium)).fixedSize().padding(.horizontal, wide ? 11 : 9).padding(.vertical, 5)
                            .foregroundStyle(on ? AnyShapeStyle(.white) : AnyShapeStyle(.primary))
                            .background(on ? AnyShapeStyle(Color.accentColor) : AnyShapeStyle(.quaternary.opacity(0.7)), in: Capsule())
                    }.buttonStyle(.plain).help(f.use).accessibilityAddTraits(on ? .isSelected : [])
                }
            }
            Button { options.toggle() } label: { if wide { Label(L("Opciones", "Options"), systemImage: "slider.horizontal.3") } else { Image(systemName: "slider.horizontal.3") } }.fixedSize().help(L("Opciones", "Options")).accessibilityLabel(L("Opciones", "Options"))
                .popover(isPresented: $options, arrowEdge: .top) { OptionsForm().environmentObject(model) }
            Spacer(minLength: 8)
            if model.converting {
                ProgressView(value: model.progress) { Text(L("Convirtiendo…", "Converting…")).font(.caption) }.frame(width: 120)
            } else {
                if t.count > 1, let o = model.opened?.item { Button(L("Solo este", "Only this")) { model.convert([o]) }.controlSize(.large).fixedSize().disabled(model.formats.isEmpty).help(L("Convertir solo «\(o.name)»", "Convert only “\(o.name)”")) }
                Button { model.convert(t) } label: {
                    Text(t.count > 1 ? L("Convertir \(t.count) archivos", "Convert \(t.count) files") : L("Convertir", "Convert")).fixedSize().frame(minWidth: 90)
                }.buttonStyle(.borderedProminent).controlSize(.large).keyboardShortcut(.return, modifiers: .command)
                    .disabled(t.isEmpty || model.formats.isEmpty)
            }
        }
    }
}

/// Result of the last conversion, floating over the viewer.
struct ResultPill: View {
    @EnvironmentObject var model: Model
    var body: some View {
        if let s = model.summary {
            HStack(spacing: 10) {
                Image(systemName: "checkmark.circle.fill").foregroundStyle(.green)
                Text(s)
                Button(L("Ver en Finder", "Show in Finder")) { NSWorkspace.shared.activateFileViewerSelecting(model.items.flatMap { if case .done(let u) = $0.job { u } else { [URL]() } }) }
                Button { model.summary = nil } label: { Image(systemName: "xmark") }.buttonStyle(.plain).foregroundStyle(.secondary).accessibilityLabel(L("Cerrar", "Close"))
            }
            .padding(.leading, 14).padding(.trailing, 12).padding(.vertical, 8)
            .background(.regularMaterial, in: Capsule()).overlay(Capsule().strokeBorder(.separator)).padding(.top, 14)
        }
    }
}

struct OptionsForm: View {
    @EnvironmentObject var model: Model
    var body: some View {
        Form {
            Picker(L("Eje vertical", "Up axis"), selection: $model.up) { Text(L("El habitual de cada formato", "Usual for each format")).tag(0); Text("Y").tag(1); Text("Z").tag(2) }
            Picker(L("Unidad de OBJ y PLY", "Unit of OBJ and PLY"), selection: $model.flat) { Text(L("Automática", "Automatic")).tag(0.0); ForEach(SceneUnit.all) { Text($0.name).tag($0.metres) } }
                .help(L("Estos formatos no dicen su unidad. Automática: se conservan los números de STL, 3MF, OBJ y PLY; el resto sale en metros.", "These formats do not say their unit. Automatic: the numbers of STL, 3MF, OBJ and PLY are kept; the rest comes out in metres."))
            Toggle(L("Incluir texturas", "Include textures"), isOn: $model.textures)
            Toggle(L("Incluir objetos ocultos", "Include hidden objects"), isOn: $model.includeHidden)
            LabeledContent(L("Guardar en", "Save in")) {
                HStack {
                    Text(model.destination.isEmpty ? L("Junto al original", "Next to the original") : (model.destination as NSString).lastPathComponent).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                    Button(L("Elegir…", "Choose…")) { let p = NSOpenPanel(); p.canChooseDirectories = true; p.canChooseFiles = false; p.canCreateDirectories = true; if p.runModal() == .OK, let u = p.url { model.destination = u.path } }
                    if !model.destination.isEmpty { Button { model.destination = "" } label: { Image(systemName: "arrow.uturn.backward") }.help(L("Volver a guardar junto al original", "Save next to the original again")) }
                }
            }
            Text(L("Los archivos que ya existen no se sustituyen.", "Existing files are never replaced.")).font(.caption).foregroundStyle(.secondary)
        }.formStyle(.grouped).frame(width: 430).fixedSize(horizontal: false, vertical: true)
    }
}
