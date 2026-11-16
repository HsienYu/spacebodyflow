import Foundation
import AVFoundation
import Vision
import Network
import simd
import CoreVideo

struct Joint: Encodable { let name: String; let x, y, z, conf: Double }
struct Packet: Encodable { let v: Int = 0; let source: String = "apple-vision"; let frame: UInt64; let t_capture_ns, t_send_ns: UInt64; let space: String; let joints: [Joint] }
struct Pair { let x, z: Double }
func pixelPoints(_ points: [Pair], width: Double, height: Double, normalized: Bool) throws -> [Pair] {
    guard width > 0, height > 0 else { throw NSError(domain: "PoseSpike", code: 7, userInfo: [NSLocalizedDescriptionKey: "Invalid camera frame size"]) }
    if normalized {
        guard points.allSatisfy({ (0...1).contains($0.x) && (0...1).contains($0.z) }) else { throw NSError(domain: "PoseSpike", code: 8, userInfo: [NSLocalizedDescriptionKey: "Normalized image points must be in 0..1"]) }
        return points.map { Pair(x: $0.x * width, z: $0.z * height) }
    }
    return points
}
func parsePairs(_ s: String) throws -> [Pair] {
    let pairs = try s.split(separator: ";").map { part -> Pair in
        let bits = part.split(separator: ",")
        guard bits.count == 2, let x = Double(bits[0]), let z = Double(bits[1]), x.isFinite, z.isFinite else { throw NSError(domain: "PoseSpike", code: 1, userInfo: [NSLocalizedDescriptionKey: "Expected four finite x,z pairs"]) }
        return Pair(x: x, z: z)
    }
    guard pairs.count == 4 else { throw NSError(domain: "PoseSpike", code: 1, userInfo: [NSLocalizedDescriptionKey: "Expected four points"]) }
    return pairs
}
func solve(_ matrix: [[Double]], _ values: [Double]) throws -> [Double] {
    var a = matrix.indices.map { matrix[$0] + [values[$0]] }; let n = values.count
    for col in 0..<n {
        let pivot = (col..<n).max { abs(a[$0][col]) < abs(a[$1][col]) }!
        guard abs(a[pivot][col]) > 1e-10 else { throw NSError(domain: "PoseSpike", code: 2, userInfo: [NSLocalizedDescriptionKey: "Degenerate floor marks"]) }
        a.swapAt(col, pivot); let factor = a[col][col]
        for k in col...n { a[col][k] /= factor }
        for row in 0..<n where row != col { let f = a[row][col]; for k in col...n { a[row][k] -= f * a[col][k] } }
    }
    return (0..<n).map { a[$0][n] }
}
struct Calibration {
    let imageToRoom: [Double]
    let cameraToRoom: simd_double3x3
    init(image: [Pair], room: [Pair], width: Double, height: Double, fov: Double) throws {
        guard width > 0, height > 0, fov > 1, fov < 179 else { throw NSError(domain: "PoseSpike", code: 3, userInfo: [NSLocalizedDescriptionKey: "Invalid image size or FOV"]) }
        var a: [[Double]] = []; var b: [Double] = []
        for i in 0..<4 { let x = image[i].x, y = image[i].z, X = room[i].x, Z = room[i].z
            a.append([x,y,1,0,0,0,-X*x,-X*y]); b.append(X)
            a.append([0,0,0,x,y,1,-Z*x,-Z*y]); b.append(Z)
        }
        imageToRoom = try solve(a,b) + [1]
        // The inverse maps room-floor x/z to image u/v; columns give planar pose under approximate K.
        var a2: [[Double]] = []; var b2: [Double] = []
        for i in 0..<4 { let x = room[i].x, z = room[i].z, u = image[i].x, v = image[i].z
            a2.append([x,z,1,0,0,0,-u*x,-u*z]); b2.append(u)
            a2.append([0,0,0,x,z,1,-v*x,-v*z]); b2.append(v)
        }
        let h = try solve(a2,b2) + [1]
        let focal = width / (2 * tan(fov * .pi / 360))
        let rx0 = SIMD3<Double>((h[0]-width/2*h[6])/focal, (h[3]-height/2*h[6])/focal, h[6])
        let rz0 = SIMD3<Double>((h[1]-width/2*h[7])/focal, (h[4]-height/2*h[7])/focal, h[7])
        let rx = simd_normalize(rx0)
        let rz = simd_normalize(rz0 - simd_dot(rz0,rx)*rx)
        let ry = simd_cross(rz,rx)
        cameraToRoom = simd_double3x3(columns: (rx,ry,rz)).transpose
    }
    func floor(_ x: Double, _ y: Double) -> SIMD2<Double> {
        let h = imageToRoom; let w = h[6]*x+h[7]*y+1
        return SIMD2((h[0]*x+h[1]*y+h[2])/w,(h[3]*x+h[4]*y+h[5])/w)
    }
}
func option(_ name: String, default fallback: String? = nil) -> String? { let a = CommandLine.arguments; guard let i = a.firstIndex(of: name), i+1 < a.count else { return fallback }; return a[i+1] }
func monotonicNS() -> UInt64 { DispatchTime.now().uptimeNanoseconds }
final class Capture: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    let session = AVCaptureSession(); let queue = DispatchQueue(label: "pose-spike.capture")
    let connection: NWConnection; let encoder = JSONEncoder()
    let room: [Pair]?; let image: [Pair]?; let imageNormalized: Bool; let fov: Double
    var calibration: Calibration?; var frame: UInt64 = 0; var lastReport = monotonicNS(); var recentFrames = 0
    init(host: String, port: UInt16, room: [Pair]?, image: [Pair]?, imageNormalized: Bool, fov: Double) {
        self.connection = NWConnection(host: NWEndpoint.Host(host), port: NWEndpoint.Port(rawValue: port)!, using: .udp)
        self.room = room; self.image = image; self.imageNormalized = imageNormalized; self.fov = fov; super.init(); connection.start(queue: queue)
    }
    func start(deviceName: String?) throws {
        let devices = AVCaptureDevice.DiscoverySession(deviceTypes: [.builtInWideAngleCamera, .external], mediaType: .video, position: .unspecified).devices
        guard let device = deviceName == nil ? AVCaptureDevice.default(for: .video) : devices.first(where: { $0.localizedName == deviceName! }) else { throw NSError(domain: "PoseSpike", code: 4, userInfo: [NSLocalizedDescriptionKey: "Camera unavailable"]) }
        session.beginConfiguration(); session.sessionPreset = .high
        try session.addInput(AVCaptureDeviceInput(device: device))
        let output = AVCaptureVideoDataOutput(); output.alwaysDiscardsLateVideoFrames = true
        output.setSampleBufferDelegate(self, queue: queue); session.addOutput(output)
        session.commitConfiguration(); session.startRunning()
        print("Camera: \(device.localizedName); Ctrl-C to stop", to: &stderr)
    }
    func captureOutput(_ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        // CMSampleBuffer PTS clock may differ from DispatchTime uptime; use callback arrival on the same monotonic clock.
        let captureNS = monotonicNS(); guard let buffer = CMSampleBufferGetImageBuffer(sampleBuffer) else { return }
        let width = Double(CVPixelBufferGetWidth(buffer)), height = Double(CVPixelBufferGetHeight(buffer))
        if calibration == nil, let image, let room {
            do {
                let pixels = try pixelPoints(image, width: width, height: height, normalized: imageNormalized)
                calibration = try Calibration(image: pixels, room: room, width: width, height: height, fov: fov)
            }
            catch { print("Calibration failed: \(error)", to: &stderr); session.stopRunning(); return }
        }
        var joints: [Joint] = []
        do {
            let request = VNDetectHumanBodyPose3DRequest()
            try VNImageRequestHandler(cvPixelBuffer: buffer).perform([request])
            if let pose = request.results?.first {
                let names: [(VNHumanBodyPose3DObservation.JointName, String)] = [(.leftShoulder,"left_shoulder"),(.rightShoulder,"right_shoulder"),(.leftElbow,"left_elbow"),(.rightElbow,"right_elbow"),(.leftWrist,"left_wrist"),(.rightWrist,"right_wrist"),(.leftHip,"left_hip"),(.rightHip,"right_hip"),(.leftKnee,"left_knee"),(.rightKnee,"right_knee"),(.leftAnkle,"left_ankle"),(.rightAnkle,"right_ankle"),(.root,"pelvis")]
                var cameraPoints: [String: SIMD3<Double>] = [:]
                for (key,name) in names {
                    let matrix = try pose.cameraRelativePosition(key)
                    cameraPoints[name] = SIMD3(Double(matrix.columns.3.x),Double(matrix.columns.3.y),Double(matrix.columns.3.z))
                }
                let ankle = (cameraPoints["left_ankle"]! + cameraPoints["right_ankle"]!) / 2
                var anchor = SIMD3<Double>(repeating: 0)
                if let c = calibration {
                    let a = try pose.pointInImage(.leftAnkle), b = try pose.pointInImage(.rightAnkle)
                    // Vision's normalized y is bottom-up; clicked calibration y is top-down.
                    let floor = c.floor((a.x+b.x)*width/2, (1-(a.y+b.y)/2)*height)
                    anchor = SIMD3(floor.x,0,floor.y)
                }
                for (name,p) in cameraPoints {
                    let point: SIMD3<Double>
                    if let c = calibration {
                        let delta = SIMD3(p.x-ankle.x, -(p.y-ankle.y), p.z-ankle.z)
                        point = anchor + c.cameraToRoom * delta
                    } else { point = p }
                    joints.append(Joint(name: name,x: point.x,y: point.y,z: point.z,conf: 1))
                }
            }
        } catch { print("Vision frame \(frame): \(error)", to: &stderr) }
        let packet = Packet(frame: frame,t_capture_ns: captureNS,t_send_ns: monotonicNS(),space: calibration == nil ? "camera" : "room",joints: joints)
        if let data = try? encoder.encode(packet) { self.connection.send(content: data, completion: .contentProcessed { error in if let error { print("UDP: \(error)", to: &stderr) } }) }
        frame += 1; recentFrames += 1
        let now = monotonicNS()
        if now - lastReport >= 1_000_000_000 { let fps = Double(recentFrames)*1e9/Double(now-lastReport); print(String(format:"%.1f fps",fps),to:&stderr); recentFrames=0; lastReport=now }
    }
}
struct Stderr: TextOutputStream { mutating func write(_ string: String) { FileHandle.standardError.write(Data(string.utf8)) } }
var stderr = Stderr()
do {
    let room = try option("--marks").map(parsePairs)
    let imagePixels = try option("--image-points").map(parsePairs)
    let imageNormalized = try option("--image-points-normalized").map(parsePairs)
    guard imagePixels == nil || imageNormalized == nil else { throw NSError(domain:"PoseSpike",code:5,userInfo:[NSLocalizedDescriptionKey:"Choose either --image-points or --image-points-normalized"]) }
    let image = imagePixels ?? imageNormalized
    guard (room == nil) == (image == nil) else { throw NSError(domain:"PoseSpike",code:5,userInfo:[NSLocalizedDescriptionKey:"Provide --marks with one image-point flag, or omit both"])}
    let fov = Double(option("--fov",default:"60")!)!
    let target = option("--target",default:"127.0.0.1:9600")!.split(separator:":")
    guard target.count == 2, let port = UInt16(target[1]) else { throw NSError(domain:"PoseSpike",code:6,userInfo:[NSLocalizedDescriptionKey:"Invalid --target"])}
    let capture = Capture(host:String(target[0]),port:port,room:room,image:image,imageNormalized:imageNormalized != nil,fov:fov)
    try capture.start(deviceName:option("--device"))
    RunLoop.main.run()
} catch { print("Error: \(error)",to:&stderr); exit(1) }
