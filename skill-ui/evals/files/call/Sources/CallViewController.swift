import UIKit

final class CallViewController: UIViewController {
    private let token: String
    private let controls = ControlBar()
    private var muted = false
    private var cameraOn = true

    init(token: String) {
        self.token = token
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        controls.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(controls)
        NSLayoutConstraint.activate([
            controls.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            controls.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            controls.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        controls.mute.addAction(UIAction { [weak self] _ in self?.toggleMute() }, for: .touchUpInside)
        controls.camera.addAction(UIAction { [weak self] _ in self?.toggleCamera() }, for: .touchUpInside)
        controls.hangUp.addAction(UIAction { [weak self] _ in self?.end() }, for: .touchUpInside)
        view.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(toggleControls)))

        CallEngine.shared.onRemoteView = { [weak self] video in
            guard let self else { return }
            video.frame = view.bounds
            view.insertSubview(video, at: 0)
        }
        CallEngine.shared.join(token: token)
    }

    /// A tap anywhere hides the controls, a second one brings them back.
    @objc private func toggleControls() {
        UIView.animate(withDuration: 0.2) { self.controls.alpha = self.controls.alpha > 0 ? 0 : 1 }
    }

    private func toggleMute() { muted.toggle(); CallEngine.shared.setMuted(muted) }
    private func toggleCamera() { cameraOn.toggle(); CallEngine.shared.setCamera(cameraOn) }
    private func end() { CallEngine.shared.leave(); dismiss(animated: true) }
}
