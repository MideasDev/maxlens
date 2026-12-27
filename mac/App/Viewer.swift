// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import SceneKit
import SwiftUI

final class PickView: SCNView {
    var onPick: ((Int?) -> Void)?
    var ceiling = Float.infinity
    var onDouble: ((Int?) -> Void)?
    private var down = NSPoint.zero
    override func mouseDown(with e: NSEvent) { down = e.locationInWindow; super.mouseDown(with: e) }
    override func mouseUp(with e: NSEvent) {
        super.mouseUp(with: e)
        guard hypot(e.locationInWindow.x - down.x, e.locationInWindow.y - down.y) < 3 else { return }
        let hit = hitTest(convert(e.locationInWindow, from: nil), options: [.searchMode: SCNHitTestSearchMode.all.rawValue, .backFaceCulling: false]).first { $0.node.name != nil && $0.simdWorldCoordinates.y <= ceiling }
        let i = hit?.node.name.flatMap(Int.init)
        e.clickCount > 1 ? onDouble?(i) : onPick?(i)
    }
}

struct Viewer: NSViewRepresentable {
    @ObservedObject var opened: Opened
    var style: SceneBuilder.Style
    var cull: Bool
    var wire: Bool
    var cut: Double
    @Environment(\.colorScheme) private var scheme

    final class Holder { weak var view: PickView?; weak var shown: Opened? }
    func makeCoordinator() -> Holder { Holder() }

    func makeNSView(context: Context) -> PickView {
        let v = PickView(frame: .zero)
        v.antialiasingMode = .multisampling4X
        v.allowsCameraControl = true
        v.defaultCameraController.interactionMode = .orbitTurntable
        v.defaultCameraController.inertiaEnabled = true
        v.rendersContinuously = false
        v.preferredFramesPerSecond = 120
        context.coordinator.view = v
        return v
    }
    func updateNSView(_ v: PickView, context: Context) {
        let b = opened.builder
        if context.coordinator.shown !== opened {
            context.coordinator.shown = opened
            v.scene = b.scene
            b.frame(nil, aspect: v.bounds.height > 10 ? v.bounds.width / v.bounds.height : 1.4)
            v.pointOfView = b.camera
            v.defaultCameraController.target = b.center
            NotificationCenter.default.post(name: .viewerReady, object: v)
        }
        v.onPick = { opened.selected = $0 }
        v.onDouble = { i in Self.move(v, opened) { $0.frame(i, direction: b.camera.simdWorldFront * -1, aspect: v.bounds.width / max(v.bounds.height, 1)) } }
        b.apply(style, cull: cull, wire: wire, cut: cut)
        v.ceiling = b.ceiling
        v.debugOptions = wire ? [.showWireframe] : []
        v.backgroundColor = scheme == .dark ? NSColor(white: 0.115, alpha: 1) : NSColor(white: 0.86, alpha: 1)
    }
    @MainActor static func move(_ v: SCNView, _ o: Opened, _ f: (SceneBuilder) -> Void) {
        v.defaultCameraController.stopInertia()
        v.pointOfView = o.builder.camera
        SCNTransaction.begin(); SCNTransaction.animationDuration = 0.35
        f(o.builder)
        SCNTransaction.commit()
        v.defaultCameraController.target = o.builder.center
    }
}
extension Notification.Name { static let viewerReady = Notification.Name("viewerReady") }

struct ViewerPane: View {
    @ObservedObject var opened: Opened
    @AppStorage("cull") private var cull = false
    @AppStorage("wire") private var wire = false
    @State private var style = SceneBuilder.Style.materials
    @State private var view: SCNView?
    @State private var cutting = false
    @State private var cut = 0.6

    private func go(_ f: (SceneBuilder) -> Void) { if let view { Viewer.move(view, opened, f) } }
    private var aspect: CGFloat { view.map { $0.bounds.width / max($0.bounds.height, 1) } ?? 1.4 }

    var body: some View {
        Viewer(opened: opened, style: style, cull: cull, wire: wire, cut: cutting ? cut : 1)
            .onReceive(NotificationCenter.default.publisher(for: .viewerReady)) { view = $0.object as? SCNView }
            .overlay(alignment: .bottom) { bar.padding(.bottom, 14) }
            .overlay(alignment: .topLeading) { if let s = opened.selected { SelectionCard(opened: opened, index: s, frame: { go { $0.frame(s, aspect: aspect) } }).padding(14) } }
    }

    private var bar: some View {
        HStack(spacing: 4) {
            Picker("", selection: $style) {
                Image(systemName: "photo").help(L("Materiales y texturas", "Materials and textures")).accessibilityLabel(L("Materiales y texturas", "Materials and textures")).tag(SceneBuilder.Style.materials)
                Image(systemName: "circle.lefthalf.filled").help(L("Arcilla", "Clay")).accessibilityLabel(L("Arcilla", "Clay")).tag(SceneBuilder.Style.clay)
                Image(systemName: "point.3.connected.trianglepath.dotted").help(L("Alambre", "Wireframe")).accessibilityLabel(L("Alambre", "Wireframe")).tag(SceneBuilder.Style.wire)
                Image(systemName: "paintpalette").help(L("Normales", "Normals")).accessibilityLabel(L("Normales", "Normals")).tag(SceneBuilder.Style.normals)
            }.pickerStyle(.segmented).labelsHidden().fixedSize()
            Divider().frame(height: 18).padding(.horizontal, 4)
            Toggle(isOn: $wire) { Image(systemName: "grid") }.help(L("Ver la malla encima", "Overlay the mesh")).accessibilityLabel(L("Ver la malla encima", "Overlay the mesh"))
            Toggle(isOn: $cull) { Image(systemName: "square.on.square.dashed") }.help(L("Ocultar las caras traseras", "Hide back faces")).accessibilityLabel(L("Ocultar las caras traseras", "Hide back faces"))
            Toggle(isOn: $cutting) { Image(systemName: "square.split.1x2") }.help(L("Cortar por altura para ver el interior", "Cut by height to see inside")).accessibilityLabel(L("Cortar por altura para ver el interior", "Cut by height to see inside"))
            if cutting { Slider(value: $cut, in: 0.02...1).frame(width: 90).accessibilityLabel(L("Altura del corte", "Cut height")) }
            Divider().frame(height: 18).padding(.horizontal, 4)
            Menu {
                Button(L("Perspectiva", "Perspective")) { go { $0.frame(nil, direction: SceneBuilder.presets["iso"], aspect: aspect) } }.keyboardShortcut("0", modifiers: .command)
                ForEach([("front", L("Frente", "Front")), ("back", L("Detrás", "Back")), ("left", L("Izquierda", "Left")), ("right", L("Derecha", "Right")), ("top", L("Arriba", "Top")), ("bottom", L("Abajo", "Bottom"))], id: \.0) { k, t in Button(t) { go { $0.frame(nil, direction: SceneBuilder.presets[k], aspect: aspect) } } }
                let cams = opened.document.info.nodes.indices.filter { opened.document.info.nodes[$0].camera != nil }
                if !cams.isEmpty { Section(L("Cámaras de la escena", "Scene cameras")) { ForEach(cams, id: \.self) { i in Button(opened.document.info.nodes[i].name) { go { $0.look(through: i) } } } } }
            } label: { Image(systemName: "video") }.menuStyle(.button).fixedSize().help(L("Punto de vista", "Point of view")).accessibilityLabel(L("Punto de vista", "Point of view"))
            Button { go { $0.camera.camera!.fieldOfView = 38; $0.frame(nil, aspect: aspect) } } label: { Image(systemName: "viewfinder") }.help(L("Encuadrar todo (F)", "Frame everything (F)")).accessibilityLabel(L("Encuadrar todo (F)", "Frame everything (F)")).keyboardShortcut("f", modifiers: [])
            Button(action: picture) { Image(systemName: "camera") }.help(L("Guardar imagen PNG", "Save a PNG picture")).accessibilityLabel(L("Guardar imagen PNG", "Save a PNG picture"))
        }
        .toggleStyle(.button).buttonStyle(.bordered).controlSize(.regular)
        .padding(.horizontal, 10).padding(.vertical, 7)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(.separator))
        .shadow(color: .black.opacity(0.16), radius: 10, y: 3)
    }

    private func picture() {
        guard let view else { return }
        let old = opened.selected; opened.selected = nil
        let p = opened.builder.camera; let keep = p.simdTransform
        if let pov = view.pointOfView { p.simdTransform = pov.simdWorldTransform }
        let k = max(1, 2400 / max(view.bounds.width, 1))
        let img = opened.builder.render(size: CGSize(width: view.bounds.width * k, height: view.bounds.height * k))
        p.simdTransform = keep; opened.selected = old
        let s = NSSavePanel(); s.nameFieldStringValue = opened.item.name + ".png"; s.allowedContentTypes = [.png]
        if s.runModal() == .OK, let u = s.url, let t = img?.tiffRepresentation, let d = NSBitmapImageRep(data: t)?.representation(using: .png, properties: [:]) { try? d.write(to: u) }
    }
}

struct SelectionCard: View {
    @ObservedObject var opened: Opened
    let index: Int
    let frame: () -> Void
    var body: some View {
        let n = opened.document.info.nodes[index], m = n.mesh >= 0 ? opened.document.info.meshes[n.mesh] : nil
        VStack(alignment: .leading, spacing: 6) {
            Text(n.name).font(.headline).lineLimit(1)
            Text(([n.class] + n.modifiers.reversed()).joined(separator: " + ")).font(.caption).foregroundStyle(.secondary).lineLimit(2)
            if let m { Text(L("\(m.polys.formatted()) polígonos · \(m.tris.formatted()) triángulos", "\(m.polys.formatted()) polygons · \(m.tris.formatted()) triangles")).font(.caption).monospacedDigit() }
            ForEach(n.issues, id: \.self) { i in Label(i.text, systemImage: "exclamationmark.triangle").font(.caption).foregroundStyle(.orange) }
            HStack(spacing: 6) {
                Button(L("Encuadrar", "Frame"), action: frame)
                Button(L("Aislar", "Isolate")) { opened.isolate(index) }
                Button(L("Ocultar", "Hide")) { opened.set(opened.family(index), false); opened.selected = nil }.keyboardShortcut("h", modifiers: [])
            }.controlSize(.small).padding(.top, 2)
        }
        .padding(12).frame(maxWidth: 270, alignment: .leading)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(.separator))
    }
}
