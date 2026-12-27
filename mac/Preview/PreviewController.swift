// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import Cocoa
import Quartz
import SceneKit

/// Space bar in Finder: an interactive 3D view.
final class PreviewController: NSViewController, QLPreviewingController {
    private let sceneView = SCNView()
    private let caption = NSTextField(labelWithString: "")
    override func loadView() {
        let v = NSView(frame: NSRect(x: 0, y: 0, width: 900, height: 600))
        for s in [sceneView, caption] { s.translatesAutoresizingMaskIntoConstraints = false; v.addSubview(s) }
        caption.textColor = .secondaryLabelColor
        caption.font = .monospacedDigitSystemFont(ofSize: 11, weight: .regular)
        NSLayoutConstraint.activate([
            sceneView.topAnchor.constraint(equalTo: v.topAnchor), sceneView.bottomAnchor.constraint(equalTo: v.bottomAnchor), sceneView.leadingAnchor.constraint(equalTo: v.leadingAnchor), sceneView.trailingAnchor.constraint(equalTo: v.trailingAnchor),
            caption.centerXAnchor.constraint(equalTo: v.centerXAnchor), caption.bottomAnchor.constraint(equalTo: v.bottomAnchor, constant: -12),
        ])
        preferredContentSize = v.frame.size
        view = v
    }
    func preparePreviewOfFile(at url: URL) async throws {
        do {
            let d = try await Task.detached { try MaxDocument(url: url) }.value
            let b = SceneBuilder(d, textures: false)
            b.frame(nil, aspect: 1.5)
            sceneView.scene = b.scene
            sceneView.pointOfView = b.camera
            sceneView.backgroundColor = .windowBackgroundColor
            sceneView.antialiasingMode = .multisampling4X
            sceneView.allowsCameraControl = true
            sceneView.defaultCameraController.interactionMode = .orbitTurntable
            sceneView.defaultCameraController.target = b.center
            caption.stringValue = L("\(d.objects.formatted()) objetos · \(d.triangles.formatted()) triángulos · arrastra para girar", "\(d.objects.formatted()) objects · \(d.triangles.formatted()) triangles · drag to rotate")
        } catch let e as MaxDocument.Failure {
            throw NSError(domain: "MaxLens", code: 1, userInfo: [NSLocalizedDescriptionKey: e.text])
        }
    }
}
