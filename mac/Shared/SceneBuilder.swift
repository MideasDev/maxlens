// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import AppKit
import SceneKit

/// Builds a SceneKit scene from a document: geometry, materials, studio light and camera.
@MainActor
final class SceneBuilder {
    enum Style: String, CaseIterable, Identifiable { case materials, clay, wire, normals; var id: String { rawValue } }

    let document: MaxDocument
    let scene = SCNScene()
    let content = SCNNode()
    let camera = SCNNode()
    private(set) var nodes: [SCNNode?] = []
    private var materials: [SCNMaterial] = []
    private(set) var center = SCNVector3Zero
    private(set) var radius: CGFloat = 1
    private var fullHeight: (Float, Float)?
    /// World height above which nothing is drawn.
    private(set) var ceiling = Float.infinity

    init(_ document: MaxDocument, textures: Bool = true) {
        self.document = document
        scene.rootNode.addChildNode(content)
        // 3ds Max is Z up, SceneKit is Y up.
        content.eulerAngles.x = -.pi / 2
        materials = document.info.materials.indices.map { material($0, textures: textures) }
        build()
        light()
        frame(nil)
    }

    private func color(_ c: [Double]) -> NSColor { color(c.map(Float.init)) }
    private func color(_ c: [Float]) -> NSColor {
        NSColor(cgColor: CGColor(colorSpace: CGColorSpace(name: CGColorSpace.linearSRGB)!, components: [CGFloat(c[0]), CGFloat(c[1]), CGFloat(c[2]), 1])!) ?? .gray
    }

    private func material(_ i: Int, textures: Bool) -> SCNMaterial {
        let m = document.info.materials[i], s = SCNMaterial()
        s.name = m.name
        s.lightingModel = .physicallyBased
        func image(_ slot: MaxDocument.Slot) -> CGImage? {
            guard textures, let d = document.image(i, slot), let src = CGImageSourceCreateWithData(d as CFData, nil) else { return nil }
            let o = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceThumbnailMaxPixelSize: 4096, kCGImageSourceCreateThumbnailWithTransform: false] as CFDictionary
            return CGImageSourceCreateThumbnailAtIndex(src, 0, o)
        }
        func set(_ p: SCNMaterialProperty, _ img: CGImage, _ t: MaxDocument.Info.Tex?) {
            p.contents = img
            p.mipFilter = .linear; p.maxAnisotropy = 8
            p.wrapS = t.map { $0.mirror[0] ? .mirror : $0.wrap[0] ? .repeat : .clamp } ?? .repeat
            p.wrapT = t.map { $0.mirror[1] ? .mirror : $0.wrap[1] ? .repeat : .clamp } ?? .repeat
        }
        let base = image(.base)
        let f = document.factor(i)
        if let base { set(s.diffuse, base, m.base ?? m.alpha); s.multiply.contents = color(f.color) } else { s.diffuse.contents = color(f.color) }
        if let n = image(.normal) { set(s.normal, n, m.normal ?? m.bump) }
        if let o = image(.orm) {
            set(s.roughness, o, m.rough ?? m.metal); s.roughness.textureComponents = .green
            set(s.metalness, o, m.metal ?? m.rough); s.metalness.textureComponents = .blue
            if m.rough == nil { s.roughness.contents = m.roughness }
            if m.metal == nil { s.metalness.contents = m.metallic }
        } else { s.roughness.contents = m.roughness; s.metalness.contents = m.metallic }
        if let g = image(.glow) { set(s.emission, g, m.glow) } else if m.glow == nil { s.emission.contents = color(m.emissive) }
        if m.opacity < 0.999 { s.transparency = m.opacity; s.transparencyMode = .dualLayer }
        if f.alpha { s.blendMode = .alpha; s.transparencyMode = .aOne }
        s.isDoubleSided = true
        return s
    }

    private func build() {
        let info = document.info
        let geometries: [SCNGeometry] = info.meshes.indices.map { i in
            let m = info.meshes[i]
            func source(_ a: Int32, _ s: SCNGeometrySource.Semantic, _ c: Int) -> SCNGeometrySource? {
                let d = document.attribute(i, a)
                guard !d.isEmpty else { return nil }
                return SCNGeometrySource(data: d, semantic: s, vectorCount: m.verts, usesFloatComponents: true, componentsPerVector: c, bytesPerComponent: 4, dataOffset: 0, dataStride: c * 4)
            }
            var src = [source(0, .vertex, 3), source(1, .normal, 3)].compactMap { $0 }
            var uv = document.attribute(i, 2)
            if !uv.isEmpty {
                uv.withUnsafeMutableBytes { b in let f = b.bindMemory(to: Float.self); for k in stride(from: 1, to: f.count, by: 2) { f[k] = 1 - f[k] } }
                src.append(SCNGeometrySource(data: uv, semantic: .texcoord, vectorCount: m.verts, usesFloatComponents: true, componentsPerVector: 2, bytesPerComponent: 4, dataOffset: 0, dataStride: 8))
            }
            let el = m.mats.indices.map { g -> SCNGeometryElement in
                let d = document.indices(i, g)
                return SCNGeometryElement(data: d, primitiveType: .triangles, primitiveCount: d.count / 12, bytesPerIndex: 4)
            }
            let g = SCNGeometry(sources: src, elements: el)
            g.name = m.name
            g.materials = m.mats.map { materials[$0] }
            return g
        }
        for (i, n) in info.nodes.enumerated() {
            var node: SCNNode?
            if n.mesh >= 0 { node = SCNNode(geometry: geometries[n.mesh]) }
            else if let l = n.lines, !l.isEmpty { node = SCNNode(geometry: Self.lines(l)); node?.categoryBitMask = 2 }
            if let node {
                node.name = String(i)
                node.simdTransform = Self.matrix(n.world)
                node.isHidden = n.hidden || n.mesh < 0
                content.addChildNode(node)
            }
            nodes.append(node)
        }
    }

    static func matrix(_ w: [Float]) -> simd_float4x4 {
        simd_float4x4(SIMD4(w[0], w[1], w[2], w[3]), SIMD4(w[4], w[5], w[6], w[7]), SIMD4(w[8], w[9], w[10], w[11]), SIMD4(w[12], w[13], w[14], w[15]))
    }
    private static func lines(_ l: [MaxDocument.Info.Line]) -> SCNGeometry {
        var p: [SCNVector3] = [], ix: [UInt32] = []
        for s in l {
            let b = UInt32(p.count), n = UInt32(s.p.count / 3)
            for k in stride(from: 0, to: s.p.count - 2, by: 3) { p.append(SCNVector3(s.p[k], s.p[k + 1], s.p[k + 2])) }
            for k in 0..<(s.closed ? n : n - 1) { ix += [b + k, b + (k + 1) % n] }
        }
        let g = SCNGeometry(sources: [SCNGeometrySource(vertices: p)], elements: [SCNGeometryElement(indices: ix, primitiveType: .line)])
        let m = SCNMaterial(); m.lightingModel = .constant; m.diffuse.contents = NSColor.systemOrange
        g.materials = [m]
        return g
    }

    // MARK: Look

    /// `cut` slices the scene horizontally: 1 shows everything, 0 nothing.
    func apply(_ style: Style, cull: Bool, wire: Bool, cut: Double = 1) {
        if fullHeight == nil { fullHeight = bounds(nil).map { ($0.min.y, $0.max.y) } }
        let h = fullHeight ?? (0, 1), level = h.0 + (h.1 - h.0) * Float(cut)
        ceiling = cut < 0.999 ? level : .infinity
        let slice = """
        #pragma arguments
        float cutLevel;
        #pragma body
        float4 cutPoint = scn_frame.inverseViewTransform * float4(_surface.position, 1.0);
        if (cutPoint.y > cutLevel) { discard_fragment(); }

        """
        for (i, m) in materials.enumerated() {
            m.cullMode = .back
            m.isDoubleSided = !cull
            m.fillMode = style == .wire ? .lines : .fill
            var mods: [SCNShaderModifierEntryPoint: String] = [:]
            if style == .clay { mods[.surface] = "_surface.diffuse = float4(0.72, 0.70, 0.67, 1.0); _surface.metalness = 0.0; _surface.roughness = 0.75; _surface.emission = float4(0.0); _surface.multiply = float4(1.0); _surface.transparent = float4(1.0);" }
            var frag = style == .normals ? "_output.color = float4(normalize(_surface.normal) * 0.5 + 0.5, 1.0);" : ""
            if cut < 0.999 { frag = slice + frag }
            if !frag.isEmpty { mods[.fragment] = frag }
            if (m.shaderModifiers ?? [:]) != mods { m.shaderModifiers = mods }
            if cut < 0.999 { m.setValue(NSNumber(value: level), forKey: "cutLevel") }
            m.transparency = style == .materials ? document.info.materials[i].opacity : 1
        }
    }

    func setVisible(_ i: Int, _ on: Bool) { nodes[i]?.isHidden = !on }

    /// A soft studio: gradient dome with two bright panels, used as image-based light.
    static let studio: CGImage = {
        let w = 512, h = 256
        let c = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
        let g = CGGradient(colorsSpace: c.colorSpace, colors: [CGColor(gray: 0.34, alpha: 1), CGColor(gray: 0.62, alpha: 1), CGColor(gray: 0.93, alpha: 1)] as CFArray, locations: [0, 0.5, 1])!
        c.drawLinearGradient(g, start: .zero, end: CGPoint(x: 0, y: h), options: [])
        c.setShadow(offset: .zero, blur: 26, color: CGColor(gray: 1, alpha: 0.9))
        c.setFillColor(CGColor(gray: 1, alpha: 1))
        c.fill(CGRect(x: 70, y: 150, width: 90, height: 62)); c.fill(CGRect(x: 330, y: 135, width: 54, height: 80))
        return c.makeImage()!
    }()

    private func light() {
        scene.lightingEnvironment.contents = Self.studio
        scene.lightingEnvironment.intensity = 1.05
        let k = SCNNode(); k.light = SCNLight(); k.light!.type = .directional; k.light!.intensity = 420
        k.eulerAngles = SCNVector3(-0.9, 0.7, 0)
        camera.addChildNode(k)
        let c = SCNCamera()
        c.fieldOfView = 38; c.automaticallyAdjustsZRange = true; c.wantsHDR = false
        camera.camera = c
        scene.rootNode.addChildNode(camera)
    }

    // MARK: Camera

    /// World bounds of the visible objects (or of one).
    func bounds(_ only: Int?) -> (min: simd_float3, max: simd_float3)? {
        var lo = simd_float3(repeating: .greatestFiniteMagnitude), hi = -lo
        for (i, n) in nodes.enumerated() {
            guard let n, let g = n.geometry, only.map({ $0 == i }) ?? !n.isHidden else { continue }
            let (a, b) = g.boundingBox, t = n.simdWorldTransform
            for k in 0..<8 {
                let p = simd_float4(Float(k & 1 == 0 ? a.x : b.x), Float(k & 2 == 0 ? a.y : b.y), Float(k & 4 == 0 ? a.z : b.z), 1)
                let q = t * p
                lo = simd_min(lo, simd_float3(q.x, q.y, q.z)); hi = simd_max(hi, simd_float3(q.x, q.y, q.z))
            }
        }
        return lo.x <= hi.x ? (lo, hi) : nil
    }

    static let presets: [String: simd_float3] = ["iso": simd_normalize([0.75, 0.55, 1]), "front": [0, 0, 1], "back": [0, 0, -1], "left": [-1, 0, 0], "right": [1, 0, 0], "top": simd_normalize([0, 1, 0.0001]), "bottom": simd_normalize([0, -1, 0.0001])]

    func frame(_ only: Int?, direction: simd_float3? = nil, aspect: CGFloat = 1.4) {
        guard let b = bounds(only) else { return }
        let c = (b.min + b.max) / 2, half = (b.max - b.min) / 2
        // Flat scenes (logos, signs) are best seen from the side they face.
        let d = direction ?? (half.z < 0.2 * max(half.x, half.y) ? simd_normalize([0.35, 0.22, 1]) : Self.presets["iso"]!)
        let up: simd_float3 = abs(d.y) > 0.99 ? [0, 0, -1] : [0, 1, 0]
        let z = d, x = simd_normalize(simd_cross(up, z)), y = simd_cross(z, x)
        let t = Float(tan(Double(camera.camera!.fieldOfView) * .pi / 360))
        var dist: Float = 0
        for k in 0..<8 {
            let p = simd_float3(k & 1 == 0 ? -half.x : half.x, k & 2 == 0 ? -half.y : half.y, k & 4 == 0 ? -half.z : half.z)
            dist = max(dist, simd_dot(p, z) + abs(simd_dot(p, y)) / t, simd_dot(p, z) + abs(simd_dot(p, x)) / (t * Float(aspect)))
        }
        center = SCNVector3(c); radius = CGFloat(simd_length(half))
        let e = c + z * max(dist * 1.12, 1e-4)
        camera.simdTransform = simd_float4x4(simd_float4(x, 0), simd_float4(y, 0), simd_float4(z, 0), simd_float4(e, 1))
    }

    /// Look through a camera stored in the scene.
    func look(through i: Int) {
        let n = document.info.nodes[i]
        guard let c = n.camera else { return }
        camera.simdTransform = content.simdWorldTransform * Self.matrix(n.world)
        camera.camera!.fieldOfView = 2 * atan(tan(c.hfov / 2) * 0.75) * 180 / .pi
        let f = camera.simdWorldFront * Float(max(c.distance, 1e-3))
        center = SCNVector3(camera.simdWorldPosition + f)
    }

    /// Offscreen picture, used by thumbnails, screenshots and tests.
    func render(size: CGSize, background: NSColor? = nil) -> NSImage? {
        guard let dev = MTLCreateSystemDefaultDevice() else { return nil }
        scene.background.contents = background
        let r = SCNRenderer(device: dev, options: nil)
        r.scene = scene; r.pointOfView = camera
        return r.snapshot(atTime: 0, with: size, antialiasingMode: .multisampling4X)
    }
}
