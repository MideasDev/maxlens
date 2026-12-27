// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import AppKit
// Draws the app icon: a faceted teapot-era cube seen in isometric view, on a dark tile.
let out = CommandLine.arguments[1]
// --square fills the whole canvas, for systems that cut the icon to their own shape.
let square = CommandLine.arguments.contains("--square")
func draw(_ px: Int) -> Data {
    let r = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState(); NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: r)
    let c = NSGraphicsContext.current!.cgContext, s = CGFloat(px) / 1024
    c.scaleBy(x: s, y: s)
    let tile = square ? CGPath(rect: CGRect(x: 0, y: 0, width: 1024, height: 1024), transform: nil) : CGPath(roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824), cornerWidth: 185, cornerHeight: 185, transform: nil)
    c.saveGState(); c.setShadow(offset: CGSize(width: 0, height: -10 * s), blur: 24 * s, color: CGColor(gray: 0, alpha: 0.35)); c.addPath(tile); c.setFillColor(CGColor(gray: 0.1, alpha: 1)); c.fillPath(); c.restoreGState()
    c.addPath(tile); c.clip()
    let sp = CGColorSpaceCreateDeviceRGB()
    c.drawLinearGradient(CGGradient(colorsSpace: sp, colors: [CGColor(red: 0.05, green: 0.10, blue: 0.13, alpha: 1), CGColor(red: 0.12, green: 0.24, blue: 0.29, alpha: 1)] as CFArray, locations: [0, 1])!, start: CGPoint(x: 512, y: 100), end: CGPoint(x: 512, y: 924), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
    let m = CGPoint(x: 512, y: 520), R: CGFloat = 292
    func p(_ d: CGFloat, _ k: CGFloat = 1) -> CGPoint { CGPoint(x: m.x + cos(d * .pi / 180) * R * k, y: m.y + sin(d * .pi / 180) * R * k) }
    func poly(_ v: [CGPoint], _ g: (CGFloat, CGFloat, CGFloat)) { c.beginPath(); c.addLines(between: v); c.closePath(); c.setFillColor(CGColor(red: g.0, green: g.1, blue: g.2, alpha: 1)); c.fillPath() }
    // top, left and right faces, each split along one diagonal
    poly([p(90), p(30), m], (0.63, 0.93, 0.88)); poly([p(90), m, p(150)], (0.50, 0.86, 0.82))
    poly([p(150), m, p(210)], (0.18, 0.62, 0.64)); poly([m, p(270), p(210)], (0.13, 0.52, 0.56))
    poly([m, p(30), p(330)], (0.97, 0.66, 0.30)); poly([m, p(330), p(270)], (0.90, 0.53, 0.20))
    c.setStrokeColor(CGColor(gray: 1, alpha: 0.85)); c.setLineWidth(10); c.setLineJoin(.round)
    for v in [[p(90), p(30), p(330), p(270), p(210), p(150), p(90)], [p(30), m, p(150)], [m, p(270)]] { c.beginPath(); c.addLines(between: v); c.strokePath() }
    c.setFillColor(CGColor(gray: 1, alpha: 1))
    for q in [p(90), p(30), p(330), p(270), p(210), p(150), m] { c.fillEllipse(in: CGRect(x: q.x - 19, y: q.y - 19, width: 38, height: 38)) }
    NSGraphicsContext.restoreGraphicsState()
    return r.representation(using: .png, properties: [:])!
}
try FileManager.default.createDirectory(atPath: out, withIntermediateDirectories: true)
for b in [16, 32, 128, 256, 512] { for k in [1, 2] { try draw(b * k).write(to: URL(fileURLWithPath: "\(out)/icon_\(b)x\(b)\(k == 2 ? "@2x" : "").png")) } }
