// 极简 OCR 助手：用 macOS Vision 识别图片文字，输出到 stdout（每行一段）。
// 编译：swiftc -O -o verbocr ocr.swift -framework Vision -framework ImageIO
// 注意：不要 import AppKit —— 裸可执行文件链接 AppKit 会被 macOS 当成 GUI 应用而出现在 Dock。
// 这里改用 ImageIO 读取图片（纯 CLI，不注册 Dock）。
import Foundation
import CoreGraphics
import ImageIO
import Vision

let args = CommandLine.arguments
guard args.count >= 2 else {
    exit(0)
}
let path = args[1]
let url = URL(fileURLWithPath: path) as CFURL
guard let source = CGImageSourceCreateWithURL(url, nil),
      let cg = CGImageSourceCreateImageAtIndex(source, 0, nil) else {
    exit(0)
}

let request = VNRecognizeTextRequest()
request.recognitionLevel = .accurate
request.usesLanguageCorrection = true
request.recognitionLanguages = ["zh-Hans", "en-US"]

let handler = VNImageRequestHandler(cgImage: cg, options: [:])
do {
    try handler.perform([request])
} catch {
    exit(0)
}

var lines: [String] = []
if let observations = request.results {
    for obs in observations {
        if let candidate = obs.topCandidates(1).first {
            lines.append(candidate.string)
        }
    }
}
print(lines.joined(separator: "\n"))
