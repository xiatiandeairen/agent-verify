import UIKit

/// Colours and fonts of the design system. Use these names, not raw values.
enum Theme {
    static let bgOverlay = UIColor(red: 0.09, green: 0.09, blue: 0.10, alpha: 0.92)   // bg/overlay
    static let bgRaised = UIColor(red: 0.20, green: 0.20, blue: 0.22, alpha: 1)       // bg/raised
    static let textOnDark = UIColor.white                                            // text/on-dark
    static let danger = UIColor(red: 0.90, green: 0.22, blue: 0.21, alpha: 1)         // status/danger
    static let warning = UIColor(red: 0.96, green: 0.65, blue: 0.14, alpha: 1)        // status/warning
    static let caption = UIFont.systemFont(ofSize: 12)
}
