import UIKit

final class ControlBar: UIView {
    let mute = ControlBar.button("Mute", "mic.fill")
    let camera = ControlBar.button("Camera", "video.fill")
    let hangUp = ControlBar.button("End", "phone.down.fill")

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = Theme.bgRaised
        hangUp.backgroundColor = .systemRed
        let stack = UIStackView(arrangedSubviews: [mute, camera, hangUp])
        stack.spacing = 16
        stack.alignment = .center
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            heightAnchor.constraint(equalToConstant: 80),
            stack.centerXAnchor.constraint(equalTo: centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    required init?(coder: NSCoder) { fatalError() }

    private static func button(_ title: String, _ symbol: String) -> UIButton {
        let b = UIButton(type: .system)
        b.setImage(UIImage(systemName: symbol), for: .normal)
        b.accessibilityLabel = title
        b.tintColor = Theme.textOnDark
        b.backgroundColor = Theme.bgRaised
        b.layer.cornerRadius = 22
        b.widthAnchor.constraint(equalToConstant: 44).isActive = true
        b.heightAnchor.constraint(equalToConstant: 44).isActive = true
        return b
    }
}
