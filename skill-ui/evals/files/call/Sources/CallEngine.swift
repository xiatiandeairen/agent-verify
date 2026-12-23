import CallSDK
import UIKit

/// The one live connection. Frames and the network state come back on the main queue.
final class CallEngine {
    static let shared = CallEngine()
    private let room = SDKRoom()
    var onRemoteView: ((UIView) -> Void)?
    var onNetworkPoor: ((Bool) -> Void)?

    func join(token: String) {
        room.delegate = self
        room.enter(token)
    }
    func leave() { room.exit() }
    func setMuted(_ muted: Bool) { room.localAudio.isMuted = muted }
    func setCamera(_ on: Bool) { room.localVideo.isEnabled = on }
}

extension CallEngine: SDKRoomDelegate {
    func room(_: SDKRoom, didReceive view: SDKVideoView) { onRemoteView?(view) }
    func room(_: SDKRoom, networkPoor: Bool) { onNetworkPoor?(networkPoor) }
}
