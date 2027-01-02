// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

// Regenerate from the project root on macOS with swift packaging/icons.swift.
import AppKit
import SwiftUI

let files = FileManager.default
let here = URL(fileURLWithPath: "packaging", isDirectory: true)
let mark = NSImage(contentsOf: here.appendingPathComponent("rsk-emu.svg"))!
let temp = files.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".iconset")
try files.createDirectory(at: temp, withIntermediateDirectories: false)
defer { try? files.removeItem(at: temp) }

func icon(_ pixels: Int) -> NSBitmapImageRep {
    let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels,
                                bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                colorSpaceName: .deviceRGB, bytesPerRow: pixels * 4, bitsPerPixel: 32)!
    NSGraphicsContext.saveGraphicsState()
    defer { NSGraphicsContext.restoreGraphicsState() }
    let ctx = NSGraphicsContext(bitmapImageRep: image)!
    NSGraphicsContext.current = ctx
    ctx.imageInterpolation = NSImageInterpolation.high
    let cg = ctx.cgContext
    cg.scaleBy(x: CGFloat(pixels) / 1024, y: CGFloat(pixels) / 1024)
    cg.clear(CGRect(x: 0, y: 0, width: 1024, height: 1024))
    let tile = CGRect(x: 100, y: 100, width: 824, height: 824)
    cg.addPath(RoundedRectangle(cornerRadius: 185, style: .continuous).path(in: tile).cgPath)
    cg.setFillColor(NSColor.white.cgColor)
    cg.fillPath()
    // Preserve the full square artwork and leave a tenth of its width clear.
    mark.draw(in: tile.insetBy(dx: 70, dy: 70))
    return image
}

func png(_ size: Int) -> Data {
    icon(size).representation(using: .png, properties: [:])!
}

for size in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let name = "icon_\(size)x\(size)" + (scale == 1 ? "" : "@2x") + ".png"
        try png(size * scale).write(to: temp.appendingPathComponent(name))
    }
}
let tool = Process()
tool.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
tool.arguments = ["-c", "icns", "-o", here.appendingPathComponent("rsk-emu.icns").path, temp.path]
try tool.run()
tool.waitUntilExit()
guard tool.terminationStatus == 0 else { throw CocoaError(.fileWriteUnknown) }
try png(256).write(to: URL(fileURLWithPath: "src/app/ui/assets/app.png"))

let sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
var directory = Data([0, 0, 1, 0, UInt8(sizes.count), 0])
var images = Data()
for size in sizes {
    let data = png(size)
    let dimension = UInt8(truncatingIfNeeded: size)
    directory.append(contentsOf: [dimension, dimension, 0, 0, 1, 0, 32, 0])
    for n in [data.count, 6 + 16 * sizes.count + images.count] {
        withUnsafeBytes(of: UInt32(n).littleEndian) { directory.append(contentsOf: $0) }
    }
    images.append(data)
}
try (directory + images).write(to: here.appendingPathComponent("rsk-emu.ico"))
