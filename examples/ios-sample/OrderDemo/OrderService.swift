import Foundation

final class OrderService: ObservableObject {
    @Published private(set) var orders: [String] = []

    /// Submits the cart as an order.
    func submit(cartID: String) {
        orders.append(cartID)
    }
}
