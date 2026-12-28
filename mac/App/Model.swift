// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import AppKit
import SceneKit
import SwiftUI

struct Format: Identifiable, Hashable {
    let id, use: String
    var label: String { id.uppercased() }
    static let all = [
        Format(id: "glb", use: L("Web, Blender, Unity, realidad aumentada", "Web, Blender, Unity, AR")),
        Format(id: "fbx", use: L("Maya, Cinema 4D, Unreal, Unity", "Maya, Cinema 4D, Unreal, Unity")),
        Format(id: "obj", use: L("Compatible con casi todo", "Works almost everywhere")),
        Format(id: "usdz", use: L("iPhone, iPad y Vista Rápida", "iPhone, iPad and Quick Look")),
        Format(id: "stl", use: L("Impresión 3D (en milímetros)", "3D printing (millimetres)")),
        Format(id: "3mf", use: L("Impresión 3D con piezas y colores", "3D printing, with parts and colours")),
        Format(id: "ply", use: L("Mallas con color, escaneos", "Coloured meshes, scans")),
    ]
}

struct SceneUnit: Identifiable, Hashable {
    let id: String; let metres: Double; let name: String
    static let all = [
        SceneUnit(id: "in", metres: 0.0254, name: L("Pulgadas", "Inches")),
        SceneUnit(id: "mm", metres: 0.001, name: L("Milímetros", "Millimetres")),
        SceneUnit(id: "cm", metres: 0.01, name: L("Centímetros", "Centimetres")),
        SceneUnit(id: "m", metres: 1, name: L("Metros", "Metres")),
        SceneUnit(id: "ft", metres: 0.3048, name: L("Pies", "Feet")),
    ]
}

@MainActor
final class Item: ObservableObject, Identifiable {
    enum State: Equatable { case waiting, ready, failed(String) }
    enum Job: Equatable { case none, queued, working, done([URL]), failed(String) }
    let id = UUID()
    let url: URL
    @Published var state = State.waiting
    @Published var job = Job.none
    @Published var thumbnail: NSImage?
    @Published var triangles = 0
    @Published var objects = 0
    @Published var format = ""
    /// Unit of the scene, as a `SceneUnit` id.
    @Published var unit = "in"
    /// Objects the user showed or hid by hand.
    @Published var visibility: [Int: Bool] = [:]
    init(_ url: URL) { self.url = url }
    var name: String { url.deletingPathExtension().lastPathComponent }
}

@MainActor
final class Opened: ObservableObject {
    let item: Item
    let document: MaxDocument
    let builder: SceneBuilder
    @Published var selected: Int? { didSet { highlight() } }
    @Published var missing: [String]
    init(_ item: Item, _ d: MaxDocument) {
        self.item = item; document = d; builder = SceneBuilder(d); missing = d.missingTextures
        for (i, v) in item.visibility { builder.setVisible(i, v) }
    }
    func visible(_ i: Int) -> Bool { item.visibility[i] ?? !document.info.nodes[i].hidden }
    func set(_ list: [Int], _ on: Bool) {
        for i in list { item.visibility[i] = on == !document.info.nodes[i].hidden ? nil : on; builder.setVisible(i, on) }
        objectWillChange.send()
    }
    func family(_ i: Int) -> [Int] {
        var out = [i], k = 0
        let n = document.info.nodes
        while k < out.count { let p = out[k]; out += n.indices.filter { n[$0].parent == p && !out.contains($0) }; k += 1 }
        return out
    }
    func isolate(_ i: Int) { let f = Set(family(i)); let all = Array(document.info.nodes.indices); set(all.filter { !f.contains($0) }, false); set(Array(f), true); builder.frame(nil) }
    func showAll() { set(Array(document.info.nodes.indices), true) }
    private var glow: SCNNode?
    private func highlight() {
        glow?.removeFromParentNode(); glow = nil
        guard let s = selected, let n = builder.nodes[s], let g = n.geometry, !n.isHidden else { return }
        let (a, b) = g.boundingBox
        let e: [UInt32] = [0, 1, 1, 3, 3, 2, 2, 0, 4, 5, 5, 7, 7, 6, 6, 4, 0, 4, 1, 5, 2, 6, 3, 7]
        let p = (0..<8).map { SCNVector3($0 & 1 == 0 ? a.x : b.x, $0 & 2 == 0 ? a.y : b.y, $0 & 4 == 0 ? a.z : b.z) }
        let box = SCNGeometry(sources: [SCNGeometrySource(vertices: p)], elements: [SCNGeometryElement(indices: e, primitiveType: .line)])
        let m = SCNMaterial(); m.lightingModel = .constant; m.diffuse.contents = NSColor.controlAccentColor; m.readsFromDepthBuffer = false
        box.materials = [m]
        let h = SCNNode(geometry: box); h.simdTransform = n.simdTransform; h.renderingOrder = 100
        n.parent?.addChildNode(h); glow = h
    }
}

@MainActor
final class Model: ObservableObject {
    @Published var items: [Item] = []
    @Published var selection: Set<UUID> = [] { didSet { if oldValue != selection { open() } } }
    @Published var opened: Opened?
    @Published var openError: String?
    @Published var converting = false
    @Published var progress = 0.0
    @Published var summary: String?
    @AppStorage("formats") private var formatList = "glb"
    @AppStorage("up") var up = 0
    /// Metres per unit in OBJ and PLY; 0 automatic.
    @AppStorage("flat") var flat = 0.0
    @AppStorage("hidden") var includeHidden = false
    @AppStorage("textures") var textures = true
    @AppStorage("destination") var destination = ""
    @Published var textureFolders: [URL] = []

    var formats: Set<String> {
        get { Set(formatList.split(separator: ",").map(String.init)) }
        set { formatList = Format.all.map(\.id).filter(newValue.contains).joined(separator: ","); objectWillChange.send() }
    }
    /// Up axis chosen by hand, by format, for those that do not declare it: 1 Y, 2 Z.
    @Published private(set) var ups: [String: Int32] = [:]

    // MARK: Units

    /// These say which unit they use. For the rest, the last choice for that format is remembered.
    nonisolated static let exact: Set<String> = ["fbx", "glb", "gltf", "3mf"]
    nonisolated static func unit(for i: MaxDocument.Info) -> String {
        let d = UserDefaults.standard
        if !exact.contains(i.format), let u = d.string(forKey: "unit.\(i.format)") ?? (i.format == "max" ? d.string(forKey: "unit") : nil) { return u }
        if let u = i.unit { return SceneUnit.all.first { abs($0.metres / u - 1) < 1e-4 }?.id ?? "m" }
        return ["max", "3ds"].contains(i.format) ? "in" : "m"
    }
    func setUnit(_ u: String, _ i: Item) {
        i.unit = u
        guard !Self.exact.contains(i.format) else { objectWillChange.send(); return }
        UserDefaults.standard.set(u, forKey: "unit.\(i.format)")
        for x in items where x.format == i.format { x.unit = u }
        objectWillChange.send()
    }
    func setUp(_ y: Bool, _ i: Item) {
        ups[i.format] = y ? 1 : 2
        reopen()
        let same = items.filter { $0.format == i.format }
        Task { for x in same { await summarise(x) } }
    }

    func add(_ urls: [URL]) {
        var found: [URL] = []
        for u in urls {
            if (try? u.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true {
                let e = FileManager.default.enumerator(at: u, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles, .skipsPackageDescendants])
                while let f = e?.nextObject() as? URL { if MaxDocument.extensions.contains(f.pathExtension.lowercased()) { found.append(f) } }
            } else if MaxDocument.extensions.contains(u.pathExtension.lowercased()) { found.append(u) }
        }
        let known = Set(items.map { $0.url.standardizedFileURL })
        let new = found.filter { !known.contains($0.standardizedFileURL) }.sorted { $0.path.localizedStandardCompare($1.path) == .orderedAscending }.map(Item.init)
        items += new
        if let f = new.first ?? items.first(where: { i in found.contains { $0.standardizedFileURL == i.url.standardizedFileURL } }) { selection = [f.id] }
        Task { for i in new { await summarise(i) } }
        for u in found { NSDocumentController.shared.noteNewRecentDocumentURL(u) }
    }

    func choose() {
        let p = NSOpenPanel()
        p.allowsMultipleSelection = true; p.canChooseDirectories = true
        p.message = L("Elige archivos .max, .3ds, .fbx, .obj, .stl, .ply, .glb o .3mf, o carpetas enteras", "Choose .max, .3ds, .fbx, .obj, .stl, .ply, .glb or .3mf files, or whole folders")
        if p.runModal() == .OK { add(p.urls) }
    }

    /// Statistics and thumbnail; the scene itself is released afterwards.
    private func summarise(_ i: Item) async {
        guard items.contains(where: { $0 === i }) else { return }
        let url = i.url, folders = textureFolders, up = ups[url.pathExtension.lowercased()] ?? 0
        let r = await Task.detached(priority: .utility) { () -> Result<MaxDocument, Error> in
            Result { let d = try MaxDocument(url: url, up: up); d.findTextures(near: url, folders: folders); return d }
        }.value
        switch r {
        case .success(let d):
            i.triangles = d.triangles; i.objects = d.objects; i.format = d.info.format; i.unit = Self.unit(for: d.info)
            i.state = .ready
            let b = SceneBuilder(d, textures: d.info.textures.count < 60)
            b.frame(nil, aspect: 1)
            i.thumbnail = b.render(size: CGSize(width: 112, height: 112))
        case .failure(let e): i.state = .failed((e as? MaxDocument.Failure)?.text ?? e.localizedDescription)
        }
        objectWillChange.send() // the number of convertible files may have changed
    }

    private func open() {
        guard selection.count == 1, let i = items.first(where: { $0.id == selection.first }) else { if selection.isEmpty { opened = nil }; return }
        if opened?.item === i { return }
        openError = nil
        let url = i.url, folders = textureFolders, up = ups[url.pathExtension.lowercased()] ?? 0
        Task {
            let r = await Task.detached(priority: .userInitiated) { () -> Result<MaxDocument, Error> in
                Result { let d = try MaxDocument(url: url, up: up); d.findTextures(near: url, folders: folders); return d }
            }.value
            guard selection == [i.id] else { return }
            switch r {
            case .success(let d): i.format = d.info.format; i.unit = i.state == .ready ? i.unit : Self.unit(for: d.info); opened = Opened(i, d)
            case .failure(let e): opened = nil; openError = (e as? MaxDocument.Failure)?.text ?? e.localizedDescription
            }
        }
    }
    func reopen() { let s = selection; opened = nil; selection = []; selection = s }

    func locateTextures() {
        let p = NSOpenPanel()
        p.canChooseDirectories = true; p.canChooseFiles = false; p.allowsMultipleSelection = true
        p.message = L("Elige la carpeta donde están las texturas", "Choose the folder that contains the textures")
        if p.runModal() == .OK { textureFolders += p.urls; reopen() }
    }

    func remove(_ ids: Set<UUID>) { items.removeAll { ids.contains($0.id) }; selection.subtract(ids); if selection.isEmpty, let f = items.first { selection = [f.id] } }

    // MARK: Conversion

    var targets: [Item] { (selection.count > 1 ? items.filter { selection.contains($0.id) } : items).filter { if case .failed = $0.state { false } else { true } } }

    func convert(_ list: [Item]) {
        let fmts = Format.all.map(\.id).filter(formats.contains)
        guard !converting, !list.isEmpty, !fmts.isEmpty else { return }
        converting = true; progress = 0; summary = nil
        for i in list { i.job = .queued }
        var o = MaxDocument.Options()
        o.up = Int32(up); o.flat = flat; o.hidden = includeHidden; o.textures = textures
        let folders = textureFolders, dest = destination, axes = ups
        Task {
            var good = 0
            for (k, i) in list.enumerated() {
                i.job = .working
                let url = i.url, vis = i.visibility, opt = o, unit = i.state == .ready ? i.unit : nil
                let r = await Task.detached(priority: .userInitiated) { Result { try Self.convert(url, fmts, opt, unit, axes, vis, folders, dest) } }.value
                switch r {
                case .success(let u): i.job = .done(u); good += 1
                case .failure(let e): i.job = .failed((e as? MaxDocument.Failure)?.text ?? e.localizedDescription)
                }
                progress = Double(k + 1) / Double(list.count)
            }
            converting = false
            let bad = list.count - good
            summary = bad == 0 ? L(good == 1 ? "1 escena convertida" : "\(good) escenas convertidas", good == 1 ? "1 scene converted" : "\(good) scenes converted")
                : L("\(good) convertidas, \(bad) con error", "\(good) converted, \(bad) failed")
        }
    }

    nonisolated static func convert(_ url: URL, _ formats: [String], _ opt: MaxDocument.Options, _ unit: String?, _ ups: [String: Int32], _ vis: [Int: Bool], _ folders: [URL], _ dest: String) throws -> [URL] {
        let d = try MaxDocument(url: url, up: ups[url.pathExtension.lowercased()] ?? 0)
        var o = opt
        let id = unit ?? Self.unit(for: d.info)
        o.unit = SceneUnit.all.first { $0.id == id }?.metres ?? 1
        if o.textures { d.findTextures(near: url, folders: folders) }
        if !vis.isEmpty { o.only = d.info.nodes.indices.filter { vis[$0] ?? (o.hidden || !d.info.nodes[$0].hidden) }.map(UInt32.init) }
        let fm = FileManager.default, name = url.deletingPathExtension().lastPathComponent
        let dir = dest.isEmpty ? url.deletingLastPathComponent() : URL(fileURLWithPath: dest, isDirectory: true)
        // Existing files are never replaced: a number is added instead.
        func free(_ base: String, _ ext: String) -> URL {
            var k = 1
            while true {
                let u = dir.appendingPathComponent((k == 1 ? base : "\(base) \(k)") + (ext.isEmpty ? "" : ".\(ext)"))
                if !fm.fileExists(atPath: u.path) { return u }
                k += 1
            }
        }
        var out: [URL] = []
        for f in formats {
            let files = try d.export(f, name: name, options: o)
            if files.count == 1 {
                let u = free(name, f)
                try files[0].data.write(to: u, options: .atomic); out.append(u)
            } else {
                let folder = free("\(name) \(f.uppercased())", "")
                for x in files {
                    let u = folder.appendingPathComponent(x.name)
                    try fm.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true)
                    try x.data.write(to: u, options: .atomic)
                }
                out.append(folder)
            }
        }
        return out
    }
}
