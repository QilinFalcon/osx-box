// A game controller moves between the tiles, chooses with A and goes back with B.
import GameController

final class Pad {
    private let console: Console
    private var leaning = 0

    init(console: Console) {
        self.console = console
        NotificationCenter.default.addObserver(forName: .GCControllerDidConnect, object: nil, queue: .main) { [weak self] note in
            if let controller = note.object as? GCController { self?.listen(to: controller) }
        }
        GCController.controllers().forEach(listen)
    }

    private func with(_ what: @escaping (Console) -> Void) {
        DispatchQueue.main.async { [console] in
            console.byPad = true
            what(console)
        }
    }

    private func listen(to controller: GCController) {
        guard let pad = controller.extendedGamepad else { return }
        let step: (Int) -> GCControllerButtonValueChangedHandler = { by in { [weak self] _, _, pressed in if pressed { self?.with { $0.move(by) } } } }
        pad.dpad.left.pressedChangedHandler = step(-1)
        pad.dpad.up.pressedChangedHandler = step(-1)
        pad.dpad.right.pressedChangedHandler = step(1)
        pad.dpad.down.pressedChangedHandler = step(1)
        pad.buttonA.pressedChangedHandler = { [weak self] _, _, pressed in if pressed { self?.with { $0.choose() } } }
        pad.buttonB.pressedChangedHandler = { [weak self] _, _, pressed in if pressed { self?.with { $0.back() } } }
        pad.buttonMenu.pressedChangedHandler = { [weak self] _, _, pressed in if pressed { self?.with { $0.choose() } } }
        pad.leftThumbstick.valueChangedHandler = { [weak self] _, across, _ in
            guard let self else { return }
            let now = across > 0.6 ? 1 : across < -0.6 ? -1 : 0
            if now != 0 && now != self.leaning { self.with { $0.move(now) } }
            self.leaning = now
        }
    }
}
