// What lies behind the words: near black, and, once the game's folder is known, the game's own loading
// picture over the whole screen, darkened only where the words are.
import SwiftUI

private struct UnitKey: EnvironmentKey {
    static let defaultValue: CGFloat = 1
}

extension EnvironmentValues {
    /// One 1080th of the window's height: every size on the screen is so many of these.
    var unit: CGFloat {
        get { self[UnitKey.self] }
        set { self[UnitKey.self] = newValue }
    }
}

struct Backdrop: View {
    var splash: NSImage?

    var body: some View {
        ZStack {
            LinearGradient(colors: [Color(white: 0.11), Color(white: 0.04)], startPoint: .top, endPoint: .bottom)
            if let splash {
                GeometryReader { room in
                    Image(nsImage: splash)
                        .resizable()
                        .aspectRatio(contentMode: .fill)
                        .frame(width: room.size.width, height: room.size.height)
                        .clipped()
                }
                // Dark where the words stand, at the bottom and the left; the picture is itself elsewhere.
                .overlay(LinearGradient(
                    stops: [.init(color: .clear, location: 0.28), .init(color: .black.opacity(0.62), location: 0.58), .init(color: .black.opacity(0.96), location: 1)],
                    startPoint: .top, endPoint: .bottom))
                .overlay(LinearGradient(
                    stops: [.init(color: .black.opacity(0.72), location: 0), .init(color: .black.opacity(0.3), location: 0.42), .init(color: .clear, location: 0.7)],
                    startPoint: .leading, endPoint: .trailing))
                .transition(.opacity)
            }
        }
        .ignoresSafeArea()
    }
}
