// The screens. All are one page: a title, a sentence or two under it, at most a bar of progress, and the
// buttons, at the lower left of the picture. Nothing else is on the screen.
import SwiftUI

struct Root: View {
    @EnvironmentObject var console: Console
    @State private var lit = false

    private var key: String { console.state.screen + (console.state.title ?? "") }

    var body: some View {
        GeometryReader { room in
            let unit = room.size.height / 1080
            ZStack(alignment: .bottomLeading) {
                Backdrop(splash: console.splash)
                if console.state.screen != "dark" {
                    Page()
                        .id(key)
                        .transition(.asymmetric(insertion: .opacity.animation(.easeOut(duration: 0.45).delay(0.2)), removal: .opacity.animation(.easeIn(duration: 0.2))))
                        .padding(.leading, 110 * unit)
                        .padding(.bottom, 104 * unit)
                }
                Color.black.opacity(lit && !console.leaving ? 0 : 1).allowsHitTesting(false)
            }
            .environment(\.unit, unit)
            .frame(width: room.size.width, height: room.size.height)
        }
        .background(.black)
        .ignoresSafeArea()
        .preferredColorScheme(.dark)
        .animation(.easeInOut(duration: 0.9), value: console.leaving)
        .onAppear { withAnimation(.easeOut(duration: 1.2)) { lit = true } }
    }
}

struct Page: View {
    @EnvironmentObject var console: Console
    @Environment(\.unit) var unit

    var body: some View {
        let state = console.state
        let lines = state.says?.lines ?? []
        VStack(alignment: .leading, spacing: 0) {
            Text(state.title ?? "")
                .font(.system(size: 68 * unit, weight: .bold))
                .tracking(-0.8 * unit)
                .lineSpacing(-4 * unit)
                .fixedSize(horizontal: false, vertical: true)
            VStack(alignment: .leading, spacing: 10 * unit) {
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    Text(line).fixedSize(horizontal: false, vertical: true)
                }
            }
            .font(.system(size: 27 * unit, weight: .regular))
            .lineSpacing(6 * unit)
            .foregroundStyle(.white.opacity(0.72))
            .frame(maxWidth: 760 * unit, alignment: .leading)
            .padding(.top, 22 * unit)
            if state.screen == "converting" {
                Bar().padding(.top, 44 * unit)
            }
            if !console.tiles.isEmpty {
                Buttons().padding(.top, 52 * unit)
            }
        }
        .frame(maxWidth: 980 * unit, alignment: .leading)
    }
}

struct Bar: View {
    @EnvironmentObject var console: Console
    @Environment(\.unit) var unit

    var body: some View {
        let part = console.progress.map { $0.all > 0 ? min(1, $0.done / $0.all) : 0 } ?? 0
        VStack(alignment: .leading, spacing: 18 * unit) {
            ZStack(alignment: .leading) {
                Capsule().fill(.white.opacity(0.22))
                Capsule().fill(.white).frame(width: max(8 * unit, 620 * unit * part))
            }
            .frame(width: 620 * unit, height: 8 * unit)
            Text(console.progress?.words ?? " ")
                .font(.system(size: 23 * unit, weight: .medium))
                .monospacedDigit()
                .foregroundStyle(.white.opacity(0.9))
        }
    }
}

struct Buttons: View {
    @EnvironmentObject var console: Console
    @Environment(\.unit) var unit

    var body: some View {
        HStack(spacing: 18 * unit) {
            ForEach(Array(console.tiles.enumerated()), id: \.offset) { number, tile in
                let on = console.focus == number
                Text(tile.label)
                    .font(.system(size: 25 * unit, weight: .semibold))
                    .lineLimit(1)
                    .fixedSize()
                    .foregroundStyle(on ? Color.black : Color.white)
                    .padding(.horizontal, 38 * unit)
                    .frame(minWidth: 190 * unit, minHeight: 70 * unit)
                    .background(RoundedRectangle(cornerRadius: 16 * unit, style: .continuous).fill(on ? AnyShapeStyle(.white) : AnyShapeStyle(.white.opacity(0.16))))
                    .scaleEffect(on ? 1.05 : 1)
                    .shadow(color: .black.opacity(on ? 0.45 : 0), radius: 18 * unit, y: 10 * unit)
                    .contentShape(Rectangle())
                    .onHover { inside in if inside { console.hover(number) } }
                    .onTapGesture {
                        console.hover(number)
                        console.choose()
                    }
            }
        }
    }
}
