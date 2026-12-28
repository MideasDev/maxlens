// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import SwiftUI
import UniformTypeIdentifiers

@main
enum Entry {
    static func main() {
        let a = CommandLine.arguments
        if a.count >= 4, a[1] == "--render" { MainActor.assumeIsolated { Entry.render(a) }; return }
        MaxLensApp.main()
    }
    /// MaxLens --render in.max out.png [direction] [style]: offscreen picture, used for checks.
    @MainActor static func render(_ a: [String]) {
        do {
            let u = URL(fileURLWithPath: a[2]), d = try MaxDocument(url: u)
            d.findTextures(near: u)
            let b = SceneBuilder(d)
            b.apply(a.count > 5 ? SceneBuilder.Style(rawValue: a[5]) ?? .materials : .materials, cull: a.contains("cull"), wire: false, cut: a.contains("cut") ? 0.62 : 1)
            b.frame(nil, direction: a.count > 4 ? SceneBuilder.presets[a[4]] : nil, aspect: 1.5)
            let i = b.render(size: CGSize(width: 1200, height: 800), background: NSColor(white: 0.93, alpha: 1))
            try NSBitmapImageRep(data: i!.tiffRepresentation!)!.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: a[3]))
            print("ok \(d.objects) objects \(d.triangles) triangles")
        } catch { print("error \(error)"); exit(1) }
    }
}

final class Delegate: NSObject, NSApplicationDelegate {
    @MainActor static var open: (([URL]) -> Void)?
    @MainActor static var pending: [URL] = []
    func application(_ app: NSApplication, open urls: [URL]) { if let o = Self.open { o(urls) } else { Self.pending += urls } }
    func applicationShouldTerminateAfterLastWindowClosed(_ s: NSApplication) -> Bool { true }
}

struct MaxLensApp: App {
    @NSApplicationDelegateAdaptor(Delegate.self) var delegate
    @StateObject private var model = Model()
    var body: some Scene {
        Window("MaxLens", id: "main") {
            Root().environmentObject(model).frame(minWidth: 1120, minHeight: 620)
                .onAppear { Delegate.open = { model.add($0) }; if !Delegate.pending.isEmpty { model.add(Delegate.pending); Delegate.pending = [] } }
        }
        .defaultSize(width: 1320, height: 820)
        .commands {
            CommandGroup(replacing: .newItem) { Button(L("Abrir…", "Open…")) { model.choose() }.keyboardShortcut("o") }
            CommandGroup(after: .saveItem) {
                Button(L("Convertir", "Convert")) { model.convert(model.targets) }.keyboardShortcut("e").disabled(model.targets.isEmpty || model.converting)
                Button(L("Buscar texturas…", "Locate Textures…")) { model.locateTextures() }.disabled(model.opened == nil)
            }
        }
    }
}

struct Root: View {
    @EnvironmentObject var model: Model
    @State private var inspector = true
    @State private var over = false
    var body: some View {
        Group { if model.items.isEmpty { welcome } else { main } }
            .onDrop(of: [.fileURL], isTargeted: $over) { p in
                Task { @MainActor in
                    var u: [URL] = []
                    for x in p { if let v = try? await x.loadItem(forTypeIdentifier: UTType.fileURL.identifier) as? Data, let r = URL(dataRepresentation: v, relativeTo: nil) { u.append(r) } }
                    model.add(u)
                }
                return true
            }
            .overlay { if over { RoundedRectangle(cornerRadius: 12).strokeBorder(Color.accentColor, lineWidth: 3).padding(6).allowsHitTesting(false) } }
    }

    private var welcome: some View {
        VStack(spacing: 14) {
            Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 112, height: 112)
            Text(L("Suelta aquí tus archivos 3D", "Drop your 3D files here")).font(.title2.weight(.semibold))
            Text(L("Escenas .max de 3ds Max, archivos 3DS, FBX, OBJ, STL, PLY, GLB y 3MF, o carpetas enteras. Se abren y convierten en este Mac, sin subir nada.", "3ds Max .max scenes, 3DS, FBX, OBJ, STL, PLY, GLB and 3MF files, or whole folders. They open and convert on this Mac, without uploading anything.")).foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 440)
            Button(L("Abrir archivos…", "Open files…")) { model.choose() }.controlSize(.large).buttonStyle(.borderedProminent).padding(.top, 6)
        }.frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private var main: some View {
        NavigationSplitView {
            List(selection: $model.selection) { ForEach(model.items) { FileRow(item: $0).tag($0.id) } }
                .contextMenu(forSelectionType: UUID.self) { ids in
                    Button(L("Convertir", "Convert")) { model.convert(model.items.filter { ids.contains($0.id) }) }
                    Button(L("Mostrar en el Finder", "Show in Finder")) { NSWorkspace.shared.activateFileViewerSelecting(model.items.filter { ids.contains($0.id) }.map(\.url)) }
                    Divider()
                    Button(L("Quitar de la lista", "Remove from list")) { model.remove(ids) }
                }
                .onDeleteCommand { model.remove(model.selection) }
                .navigationSplitViewColumnWidth(min: 210, ideal: 240, max: 340)
        } detail: {
            VStack(spacing: 0) {
                ZStack {
                    Color.clear
                    if let o = model.opened { ViewerPane(opened: o).id(ObjectIdentifier(o)) }
                    else if let e = model.openError { ContentUnavailableView(L("No se puede abrir", "Cannot open"), systemImage: "exclamationmark.triangle", description: Text(e)) }
                    else if model.selection.count > 1 { ContentUnavailableView(L("\(model.selection.count) archivos seleccionados", "\(model.selection.count) files selected"), systemImage: "square.stack.3d.up", description: Text(L("Pulsa Convertir para procesarlos juntos.", "Press Convert to process them together."))) }
                    else { ProgressView() }
                }.frame(maxWidth: .infinity, maxHeight: .infinity)
                .overlay(alignment: .top) { ResultPill() }
                Divider()
                ConvertBar()
            }
            .inspector(isPresented: $inspector) { Group { if let o = model.opened { Inspector(opened: o).id(ObjectIdentifier(o)) } else { Color.clear } }.inspectorColumnWidth(min: 260, ideal: 300, max: 400) }
            .navigationTitle(model.opened?.item.name ?? "MaxLens")
            .toolbar {
                ToolbarItem(placement: .navigation) { Button { model.choose() } label: { Label(L("Añadir", "Add"), systemImage: "plus") }.help(L("Añadir archivos o carpetas", "Add files or folders")) }
                ToolbarItem(placement: .primaryAction) { Button { inspector.toggle() } label: { Label(L("Inspector", "Inspector"), systemImage: "sidebar.right") } }
            }
        }
    }
}
