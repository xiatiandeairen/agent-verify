import SwiftUI

@main
struct OrderDemoApp: App {
    @StateObject private var service = OrderService()
    var body: some Scene {
        WindowGroup { ContentView(service: service) }
    }
}

struct ContentView: View {
    @ObservedObject var service: OrderService
    var body: some View {
        VStack(spacing: 24) {
            Button("Place order") { service.submit(cartID: "cart-1") }
                .buttonStyle(.borderedProminent)
            Text("Orders: \(service.orders.count)")
                .accessibilityIdentifier("orderCount")
        }
        .padding()
    }
}
