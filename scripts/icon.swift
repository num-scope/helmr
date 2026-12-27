import AppKit

let dir = URL(fileURLWithPath: CommandLine.arguments[1])
let mark = try String(contentsOfFile: "assets/mark.txt", encoding: .utf8)
func rgb(_ hex: Int) -> NSColor {
    NSColor(srgbRed: CGFloat(hex >> 16) / 255,
            green: CGFloat((hex >> 8) & 255) / 255,
            blue: CGFloat(hex & 255) / 255, alpha: 1)
}

let tile = NSBezierPath(roundedRect: NSRect(x: 96, y: 96, width: 832, height: 832),
                        xRadius: 192, yRadius: 192)
let inks = [
    NSGradient(starting: rgb(0x454956), ending: rgb(0x191c27))!,
    NSGradient(starting: rgb(0x9588f5), ending: rgb(0x6052ca))!,
]
let halves = mark.split(separator: "\n").map { row in
    let points = row.split(separator: " ").map { CGFloat(Double($0)!) }
    let path = NSBezierPath()
    for j in stride(from: 0, to: points.count, by: 2) {
        let point = CGPoint(x: 512 + (points[j] - 50) * 5.84,
                            y: 512 - (points[j + 1] - 50) * 5.84)
        if j == 0 { path.move(to: point) } else { path.line(to: point) }
    }
    path.close()
    return path
}

for pointSize in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let px = pointSize * scale
        let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        let context = NSGraphicsContext(bitmapImageRep: bitmap)!
        NSGraphicsContext.current = context
        let cg = context.cgContext
        let unit = CGFloat(px) / 1024
        cg.scaleBy(x: unit, y: unit)
        cg.saveGState()
        cg.setShadow(offset: CGSize(width: 0, height: -8 * unit),
                     blur: 16 * unit, color: NSColor.black.withAlphaComponent(0.18).cgColor)
        NSColor.white.setFill()
        tile.fill()
        cg.restoreGState()

        if px >= 64 {
            cg.setShadow(offset: CGSize(width: 0, height: -6 * unit),
                         blur: 10 * unit, color: rgb(0x191c27).withAlphaComponent(0.16).cgColor)
        }
        cg.beginTransparencyLayer(auxiliaryInfo: nil)
        for (half, ink) in zip(halves, inks) {
            ink.draw(in: half, angle: -90)
        }
        cg.endTransparencyLayer()
        NSGraphicsContext.current = nil
        let suffix = scale == 2 ? "@2x" : ""
        let name = "icon_\(pointSize)x\(pointSize)\(suffix).png"
        try bitmap.representation(using: .png, properties: [:])!.write(to: dir.appendingPathComponent(name))
    }
}
