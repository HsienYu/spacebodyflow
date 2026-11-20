import AVFoundation
import CoreMedia
import CoreVideo
import Foundation

let devices = AVCaptureDevice.devices(for: .video)
if CommandLine.arguments.contains("--list") {
    let rows = devices.map { ["name": $0.localizedName, "id": $0.uniqueID] }
    let data = try! JSONSerialization.data(withJSONObject: rows)
    FileHandle.standardOutput.write(data)
    exit(0)
}
guard CommandLine.arguments.count == 3 && CommandLine.arguments[1] == "--id" else {
    fputs("Usage: camera-capture --list | --id UNIQUE_ID\n", stderr); exit(2)
}
guard let device = devices.first(where: { $0.uniqueID == CommandLine.arguments[2] }) else {
    fputs("Camera uniqueID not found. Run --list-cameras.\n", stderr); exit(2)
}
final class FrameSink: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    func captureOutput(_ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        guard let pixel = CMSampleBufferGetImageBuffer(sampleBuffer) else { return }
        CVPixelBufferLockBaseAddress(pixel, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(pixel, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(pixel) else { return }
        let width = UInt32(CVPixelBufferGetWidth(pixel)), height = UInt32(CVPixelBufferGetHeight(pixel))
        let stride = UInt32(CVPixelBufferGetBytesPerRow(pixel))
        var header = Data()
        for value in [width, height, stride] {
            var little = value.littleEndian
            withUnsafeBytes(of: &little) { header.append(contentsOf: $0) }
        }
        FileHandle.standardOutput.write(header)
        FileHandle.standardOutput.write(Data(bytes: base, count: Int(stride * height)))
    }
}
let session = AVCaptureSession()
session.beginConfiguration()
session.sessionPreset = .hd1280x720
do {
    let input = try AVCaptureDeviceInput(device: device)
    guard session.canAddInput(input) else { fputs("Cannot add camera input.\n", stderr); exit(3) }
    session.addInput(input)
} catch { fputs("Cannot open camera: \(error). Run --list-cameras.\n", stderr); exit(3) }
let output = AVCaptureVideoDataOutput()
output.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA)]
output.alwaysDiscardsLateVideoFrames = true
guard session.canAddOutput(output) else { fputs("Cannot add camera output.\n", stderr); exit(3) }
session.addOutput(output)
let sink = FrameSink()
output.setSampleBufferDelegate(sink, queue: DispatchQueue(label: "camera.frames"))
session.commitConfiguration()
session.startRunning()
guard session.isRunning else { fputs("Camera failed to start. Run --list-cameras.\n", stderr); exit(3) }
fputs("Opened \(device.localizedName) (\(device.uniqueID))\n", stderr)
RunLoop.current.run()
