// The preview: answers the screen as the launcher would, with made-up numbers, so that the screens can be
// judged without a game and without changing anything. N: not enough space. W: something is missing.
import AppKit
import SwiftUI

final class Preview {
    private unowned let console: Console
    private var at = "welcome"
    private var timer: Timer?
    var short = false
    var warnings = false
    /// A folder with a game, for its picture.
    var game = "/Users/you/Games/The Game"

    init(console: Console) {
        self.console = console
    }

    private func page(_ title: String, _ says: [String], _ tiles: [(String, String)], screen: String = "message") -> ScreenState {
        ScreenState(screen: screen, says: .many(says), title: title, tiles: tiles.map { Tile(action: $0.0, label: $0.1) })
    }

    private func state() -> ScreenState {
        switch at {
        case "game":
            return page("Where is your game?", ["Choose the folder that has your copy of the game. Nothing in it is changed."], [("choose-game", "Choose Folder")])
        case "wrong":
            return page("The game isn\u{2019}t in that folder", ["Choose the folder that contains game_scarlett_master.exe."], [("choose-game", "Choose Again"), ("quit", "Quit")])
        case "storage" where short:
            return page(
                "Not enough space",
                ["Setup needs 299 GB, and this disk has 180 GB free.", "Free up 149 GB, or keep the game\u{2019}s setup files on another disk."],
                [("choose-disk", "Use Another Disk"), ("quit", "Quit")])
        case "storage":
            return page(
                "Ready to set up",
                ["Your Mac prepares the game once, so that it loads fast. This takes about 10 minutes and 299 GB of space. You have 812 GB free."],
                [("convert", "Set Up"), ("choose-disk", "Use Another Disk")])
        case "data", "shaders":
            return page("Setting up", ["You can quit at any time. Setup continues where it stopped."], [("stop", "Pause")], screen: "converting")
        case "missing":
            return page(
                "One thing to install first",
                ["The game needs Apple\u{2019}s free Metal Shader Converter.", "Download it from developer.apple.com/metal/shader-converter, open the installer, then come back here."],
                [("check-again", "Check Again"), ("quit", "Quit")])
        case "play":
            return page("Ready to play", ["Everything is set up."], [("play", "Play")])
        default:
            return page(
                "Play the game\non your Mac",
                ["You need your own copy of the Xbox game. Setup takes a few minutes, once."],
                [("begin", "Get Started")])
        }
    }

    func go(to screen: String, chosen: Bool = false) {
        timer?.invalidate()
        at = screen
        if !["welcome", "game", "wrong", "missing"].contains(screen), console.splash == nil, let picture = NSImage(contentsOfFile: game + "/" + splashName) {
            withAnimation(.easeInOut(duration: 1.4)) { console.splash = picture }
        }
        console.show(state())
        switch screen {
        case "data": count(from: 0.27, by: 0.004, then: "shaders") { part in "\(Int(part * 90))%  \u{00B7}  about \(max(1, Int(58 * (1 - part)))) minutes left" }
        case "shaders": count(from: 0, by: 0.012, then: "play") { part in "\(90 + Int(part * 10))%  \u{00B7}  almost done" }
        default: break
        }
    }

    private func count(from: Double, by: Double, then next: String, words: @escaping (Double) -> String) {
        var part = from
        let whole = at == "data" ? { (part: Double) in part * 0.9 } : { (part: Double) in 0.9 + part * 0.1 }
        timer = .scheduledTimer(withTimeInterval: 0.12, repeats: true) { [weak self] _ in
            part = min(1, part + by)
            self?.console.told("{\"progress\":{\"done\":\(whole(part) * 1000),\"all\":1000,\"words\":\"\(words(part))\"}}")
            if part >= 1 { self?.go(to: next) }
        }
    }

    func again(_ change: (Preview) -> Void) {
        change(self)
        go(to: warnings && at == "welcome" ? "missing" : at)
    }

    func answer(_ action: String) {
        switch (at, action) {
        case (_, "quit"): exit(0)
        case ("welcome", "begin"): go(to: warnings ? "missing" : "game")
        case ("missing", "check-again"): again { $0.warnings = false; $0.at = "game" }
        case ("game", "choose-game"), ("wrong", "choose-game"): go(to: "storage")
        case ("storage", "convert"): go(to: "data")
        case ("storage", "choose-disk"): again { $0.short = false }
        case ("data", "stop"), ("shaders", "stop"): exit(0)
        case ("play", "play"):
            console.sound.play(.done)
            console.leave()
        default: go(to: at)
        }
    }
}
