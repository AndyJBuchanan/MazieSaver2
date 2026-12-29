// Makes the pictures of the saver for System Settings from one of docs/images:
//
// swift hosts/macos/thumbnail.swift docs/images/pipes-followed.png hosts/macos/resources
//
// macOS looks in the saver for an image named "thumbnail". Its own are 107x65 points.

import AppKit

let picture = NSImageRep(contentsOfFile: CommandLine.arguments[1])!
let image = NSImage(size: NSSize(width: picture.pixelsWide, height: picture.pixelsHigh))
image.addRepresentation(picture)
for (name, scale) in [("thumbnail.png", 1), ("thumbnail@2x.png", 2)]
{
    let width = 107 * scale, height = 65 * scale
    let out = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height,
                               bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                               colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: out)
    NSGraphicsContext.current!.imageInterpolation = .high
    // The middle 70% of its height, so that the pipes stay clear when this small.
    let tall = image.size.height * 0.7, wide = tall * 107 / 65
    image.draw(in: NSRect(x: 0, y: 0, width: width, height: height),
               from: NSRect(x: (image.size.width - wide) / 2, y: (image.size.height - tall) / 2, width: wide, height: tall),
               operation: .copy, fraction: 1)
    let file = URL(fileURLWithPath: CommandLine.arguments[2]).appendingPathComponent(name)
    try! out.representation(using: .png, properties: [:])!.write(to: file)
}
