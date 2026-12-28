// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import AppKit
import QuickLookThumbnailing

/// Finder icons that show the scene.
final class ThumbnailProvider: QLThumbnailProvider {
    override func provideThumbnail(for request: QLFileThumbnailRequest, _ handler: @escaping (QLThumbnailReply?, Error?) -> Void) {
        let url = request.fileURL, size = request.maximumSize, scale = request.scale
        nonisolated(unsafe) let done = handler
        DispatchQueue.global(qos: .utility).async {
            do {
                let d = try MaxDocument(url: url)
                DispatchQueue.main.async {
                    let s = min(size.width, size.height)
                    // 3MF packages carry their pictures; those of other scenes are usually out of reach here.
                    let b = SceneBuilder(d, textures: d.info.format == "3mf")
                    b.frame(nil, aspect: 1)
                    guard let i = b.render(size: CGSize(width: s * scale, height: s * scale)) else { done(nil, nil); return }
                    done(QLThumbnailReply(contextSize: CGSize(width: s, height: s)) { () -> Bool in i.draw(in: CGRect(x: 0, y: 0, width: s, height: s)); return true }, nil)
                }
            } catch { done(nil, error) }
        }
    }
}
