// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import Foundation

/// Swift face of the Rust core: one opened scene, `.max` or any other supported format.
final class MaxDocument: @unchecked Sendable {
    enum Failure: Error { case notMax, unknown, sides, points, old, compressed, damaged, empty, unreadable, nothingToExport, exportFailed }

    struct Info: Decodable {
        struct Mesh: Decodable { let name: String; let tris, polys, verts: Int; let min, max: [Float]; let mats: [Int] }
        struct Tex: Decodable { let tex: Int; let mirror, wrap: [Bool]; let amount: Double }
        struct Material: Decodable, Identifiable {
            let name, `class`: String
            let color: [Double]; let opacity, metallic, roughness: Double; let emissive: [Double]
            let twoSided, known: Bool
            let base, normal, bump, alpha, rough, metal, glow: Tex?
            var id: String { name + `class` }
        }
        struct Issue: Decodable, Hashable { let code, what: String }
        struct Camera: Decodable { let hfov, distance: Double }
        struct Light: Decodable { let kind: String; let color: [Double]; let power: Double; let on: Bool }
        struct Line: Decodable { let closed: Bool; let p: [Float] }
        struct Node: Decodable {
            let name: String; let parent: Int; let kind, `class`, layer: String; let hidden: Bool; let mesh: Int
            let world: [Float]; let modifiers: [String]; let issues: [Issue]
            let camera: Camera?; let light: Light?; let lines: [Line]?
            /// Limits in the scene: minimum x y z, maximum x y z.
            let box: [Float]?
        }
        let version, format, by: String
        /// Metres per unit, when the file or its format says so.
        let unit: Double?
        let guessUp, yUp, colors: Bool
        /// Other files it refers to, and those that were not next to it.
        let needs, lacks: [String]; let issues: [Issue]
        let textures: [String]; let meshes: [Mesh]; let materials: [Material]; let nodes: [Node]
    }

    let info: Info
    private let doc: OpaquePointer
    private let lock = NSLock()

    static let extensions: Set<String> = ["max", "3ds", "fbx", "obj", "stl", "ply", "glb", "gltf", "3mf"]

    /// `up`: axis for formats that do not declare it (0 usual, 1 Y, 2 Z).
    init(url: URL, up: Int32 = 0) throws {
        guard let data = try? Data(contentsOf: url, options: .mappedIfSafe) else { throw Failure.unreadable }
        let failure = { (e: Int32) -> Failure in [1: url.pathExtension.lowercased() == "max" ? .notMax : .unknown, 3: .empty, 4: .sides, 5: .points, 6: .old, 7: .compressed][e] ?? .damaged }
        var err: Int32 = 0
        let p = data.withUnsafeBytes { ml_open($0.bindMemory(to: UInt8.self).baseAddress, data.count, &err) }
        guard let p else { throw failure(err) }
        doc = p
        let path = Array(url.path.utf8)
        ml_find_sides(p, path, path.count)
        let e = ml_reload(p, up)
        guard e == 0 else { ml_close(p); throw failure(e) }
        var n = 0
        let j = ml_json(p, &n)
        do { info = try JSONDecoder().decode(Info.self, from: Data(bytes: j!, count: n)) } catch { ml_close(p); throw Failure.damaged }
    }
    deinit { ml_close(doc) }

    private func withLock<T>(_ f: () throws -> T) rethrows -> T { lock.lock(); defer { lock.unlock() }; return try f() }

    @discardableResult
    func findTextures(near url: URL, folders: [URL] = []) -> Int {
        let p = Array(url.path.utf8), e = Array(folders.map(\.path).joined(separator: "\n").utf8)
        return withLock { Int(ml_find_textures(doc, p, p.count, e, e.count)) }
    }
    func hasTexture(_ i: Int) -> Bool { ml_has_texture(doc, i) }

    func attribute(_ mesh: Int, _ a: Int32) -> Data {
        var n = 0
        guard let p = ml_attr(doc, mesh, a, &n) else { return Data() }
        return Data(bytes: p, count: n * 4)
    }
    func indices(_ mesh: Int, _ group: Int) -> Data {
        var n = 0
        guard let p = ml_index(doc, mesh, group, &n) else { return Data() }
        return Data(bytes: p, count: n * 4)
    }
    enum Slot: Int32 { case base, normal, orm, glow }
    func image(_ material: Int, _ slot: Slot) -> Data? {
        withLock { var n = 0; guard let p = ml_image(doc, material, slot.rawValue, &n) else { return nil }; return Data(bytes: p, count: n) }
    }
    /// Linear colour multiplier, and whether the base image carries transparency.
    func factor(_ material: Int) -> (color: [Float], alpha: Bool) {
        withLock { var v = [Float](repeating: 1, count: 4); ml_factor(doc, material, &v); return (Array(v[0..<3]), v[3] > 0) }
    }

    struct Options { var unit = 0.0254; var flat = 0.0; var up: Int32 = 0; var hidden = false; var textures = true; var only: [UInt32] = [] }

    func export(_ format: String, name: String, options o: Options) throws -> [(name: String, data: Data)] {
        try withLock {
            let f = Array(format.utf8), s = Array(name.utf8)
            let n = ml_export(doc, f, f.count, s, s.count, o.unit, o.flat, o.up, (o.hidden ? 1 : 0) | (o.textures ? 0 : 2), o.only, o.only.count)
            if n == -1 { throw Failure.nothingToExport }
            guard n > 0 else { throw Failure.exportFailed }
            defer { ml_out_clear(doc) }
            return (0..<Int(n)).map { i in
                var a = 0, b = 0
                let p = ml_out_name(doc, i, &a), d = ml_out_data(doc, i, &b)
                return (String(decoding: UnsafeBufferPointer(start: p, count: a), as: UTF8.self), d.map { Data(bytes: $0, count: b) } ?? Data())
            }
        }
    }

    var triangles: Int { info.nodes.reduce(0) { $0 + ($1.mesh >= 0 ? info.meshes[$1.mesh].tris : 0) } }
    var objects: Int { info.nodes.filter { $0.mesh >= 0 }.count }
    var missingTextures: [String] { info.textures.indices.filter { !hasTexture($0) }.map { info.textures[$0] } }
}
