// What the launcher tells the screen, a line of JSON at a time on its standard input, and what the screen
// says back, an action's name at a time on its standard output (launcher/src/app/state.rs, screen.rs).
import AppKit
import SwiftUI

struct Tile: Decodable, Equatable {
    let action: String
    let label: String
}

struct Row: Decodable, Equatable {
    let name: String
    let mark: String
    let says: String
}

/// One sentence, or several.
enum Says: Decodable, Equatable {
    case one(String)
    case many([String])

    init(from decoder: Decoder) throws {
        let value = try decoder.singleValueContainer()
        if let one = try? value.decode(String.self) {
            self = .one(one)
        } else {
            self = .many(try value.decode([String].self))
        }
    }

    var lines: [String] {
        switch self {
        case .one(let one): [one]
        case .many(let many): many
        }
    }
}

struct ScreenState: Decodable, Equatable {
    var screen: String
    var name: String?
    var version: String?
    var rows: [Row]?
    var install: String?
    var folder: String?
    var found: Row?
    var all_gb: Int?
    var used_gb: Int?
    var takes_gb: Int?
    var kept_free_gb: Int?
    var free_gb: Int?
    var missing_gb: Int?
    var says: Says?
    var question: String?
    var step: Int?
    var of: Int?
    var title: String?
    var note: String?
    var tiles: [Tile]?
}

struct Progress: Decodable, Equatable {
    var done: Double
    var all: Double
    var words: String
}

struct Told: Decodable {
    var show: ScreenState?
    var progress: Progress?
    var choose_folder: String?
    var leave: Bool?
}

/// In the game's folder: the picture the game shows while it loads. The user's own file, read where it lies.
let splashName = "xbs_splash.png"

final class Console: ObservableObject {
    @Published var state = ScreenState(screen: "dark")
    @Published var focus = 0
    @Published var progress: Progress?
    @Published var leaving = false
    @Published var byPad = false
    @Published var splash: NSImage?
    var preview: Preview?
    let sound = Sound()
    /// For a test without hands (`--choose-after`, `--folder`): the button in front is chosen by itself after so
    /// many seconds, and this folder is the one chosen.
    var choosesAfter: Double?
    var folderChosen: String?
    private var shown = 0

    var tiles: [Tile] { state.tiles ?? [] }

    func say(_ action: String) {
        if let preview {
            preview.answer(action)
        } else {
            print(action)
            fflush(stdout)
        }
    }

    func show(_ next: ScreenState) {
        if splash == nil, next.screen == "game", let folder = next.folder, let picture = NSImage(contentsOfFile: folder + "/" + splashName) {
            withAnimation(.easeInOut(duration: 1.6)) { splash = picture }
        }
        let same = next.screen == state.screen && next.step == state.step
        let asksAnew = next != state
        if next.screen == "boot" { sound.play(.boot) }
        if next.screen == "ready" { sound.play(.done) }
        withAnimation(.spring(duration: 0.75, bounce: 0.1)) {
            if !same { progress = nil }
            state = next
            // A tile that stops the work is not the one a careless press should take.
            focus = next.tiles?.first?.action == "stop" ? -1 : 0
        }
        shown += 1
        if let choosesAfter, asksAnew {
            let this = shown
            DispatchQueue.main.asyncAfter(deadline: .now() + choosesAfter) { [weak self] in
                guard let self, self.shown == this, self.focus >= 0 else { return }
                self.choose()
            }
        }
    }

    func told(_ line: String) {
        guard let told = try? JSONDecoder().decode(Told.self, from: Data(line.utf8)) else { return }
        if let state = told.show { show(state) }
        if let progress = told.progress {
            withAnimation(.linear(duration: 0.35)) { self.progress = progress }
        }
        if let says = told.choose_folder { chooseFolder(says) }
        if told.leave == true { leave() }
    }

    func move(_ by: Int) {
        guard !tiles.isEmpty else { return }
        let next = focus < 0 ? 0 : max(0, min(tiles.count - 1, focus + by))
        guard next != focus else { return }
        withAnimation(.spring(duration: 0.32, bounce: 0.3)) { focus = next }
        sound.play(.move)
    }

    func hover(_ tile: Int) {
        guard tile != focus else { return }
        withAnimation(.spring(duration: 0.32, bounce: 0.3)) { focus = tile }
    }

    func choose() {
        if state.screen == "boot" {
            sound.play(.choose)
            say("begin")
        } else if tiles.indices.contains(focus) {
            sound.play(.choose)
            say(tiles[focus].action)
        } else {
            move(0)
        }
    }

    /// The way out is looked at first and taken at the second press.
    func back() {
        if state.screen == "boot" { return say("quit") }
        guard let out = tiles.firstIndex(where: { $0.action == "quit" || $0.action == "stop" }) else { return }
        if focus == out {
            say(tiles[out].action)
        } else {
            withAnimation(.spring(duration: 0.32, bounce: 0.3)) { focus = out }
            sound.play(.back)
        }
    }

    /// The system's own window for a folder: the one thing that is not drawn here.
    func chooseFolder(_ says: String) {
        if let folderChosen {
            print("folder\t" + folderChosen)
            fflush(stdout)
            return
        }
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.canCreateDirectories = true
        panel.message = says
        panel.prompt = "Choose"
        let chosen = panel.runModal() == .OK ? panel.url?.path ?? "" : ""
        print("folder\t" + chosen)
        fflush(stdout)
    }

    func leave() {
        leaving = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.0) { exit(0) }
    }
}
