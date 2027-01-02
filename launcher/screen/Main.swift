// The app's screen as a program of its own: one dark window without a frame, full screen, drawn here and
// told what to show by the launcher (Model.swift). `--preview` walks the screens with made-up numbers.
//   --windowed          not full screen
//   --screen <name>     the preview begins there: welcome, missing, game, wrong, storage, short, data, shaders, play
//   --game <folder>     the preview's game folder, for its picture where the app has none of its own
//   --art <file>        the app's own picture, in place of the bundle's backdrop.jpg
//   --silent            no sounds
//   --choose-after <s>  a test without hands: the button in front is chosen by itself after so many seconds
//   --folder <folder>   with it: the folder that is chosen, without the system's window
import AppKit
import SwiftUI

private let words = CommandLine.arguments

private func word(after flag: String) -> String? {
    guard let at = words.firstIndex(of: flag), at + 1 < words.count else { return nil }
    return words[at + 1]
}

/// A window without a title bar takes no keys unless it says it can.
final class KeyWindow: NSWindow {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }
}

final class Delegate: NSObject, NSApplicationDelegate {
    private var window: NSWindow!
    private let console = Console()
    private var pad: Pad?

    func applicationDidFinishLaunching(_ note: Notification) {
        let bar = NSMenu(), own = NSMenu(), first = NSMenuItem()
        own.addItem(NSMenuItem(title: "Quit", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"))
        first.submenu = own
        bar.addItem(first)
        NSApp.mainMenu = bar

        let size = NSSize(width: 1600, height: 900)
        window = KeyWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        for button in [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton] {
            window.standardWindowButton(button)?.isHidden = true
        }
        window.backgroundColor = .black
        window.contentAspectRatio = size
        window.collectionBehavior = [.fullScreenPrimary]
        window.contentView = NSHostingView(rootView: Root().environmentObject(console))
        window.center()
        window.makeKeyAndOrderFront(nil)
        if !words.contains("--windowed") { window.toggleFullScreen(nil) }
        NSApp.activate(ignoringOtherApps: true)
        FileHandle.standardError.write(Data("window \(window.windowNumber)\n".utf8))

        // The app's own picture, behind every screen: named, or `backdrop.jpg` among the bundle's resources.
        let art = word(after: "--art") ?? Bundle.main.resourceURL?.appendingPathComponent("backdrop.jpg").path
        console.splash = art.flatMap { NSImage(contentsOfFile: $0) }
        console.sound.silent = words.contains("--silent")
        console.choosesAfter = word(after: "--choose-after").flatMap(Double.init)
        console.folderChosen = word(after: "--folder")
        pad = Pad(console: console)
        NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in self?.key(event) == true ? nil : event }

        if words.contains("--preview") {
            let preview = Preview(console: console)
            console.preview = preview
            if let game = word(after: "--game") { preview.game = game }
            switch word(after: "--screen") {
            case "short":
                preview.short = true
                preview.go(to: "storage")
            case let screen?: preview.go(to: screen)
            case nil: preview.go(to: "welcome")
            }
        } else {
            listen()
            print("ready")
            fflush(stdout)
        }
    }

    /// The launcher's lines, and the end of the launcher.
    private func listen() {
        let console = console
        Thread.detachNewThread {
            while let line = readLine() {
                DispatchQueue.main.async { console.told(line) }
            }
            DispatchQueue.main.async { exit(0) }
        }
    }

    private func key(_ event: NSEvent) -> Bool {
        if event.modifierFlags.contains(.command) { return false }
        console.byPad = false
        switch event.keyCode {
        case 123, 126: console.move(-1)
        case 124, 125, 48: console.move(1)
        case 36, 76, 49: console.choose()
        case 53: console.back()
        default:
            switch event.charactersIgnoringModifiers?.lowercased() {
            case "f": window.toggleFullScreen(nil)
            case "n": console.preview?.again { $0.short.toggle() }
            case "w": console.preview?.again { $0.warnings.toggle() }
            default: return false
            }
        }
        return true
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ app: NSApplication) -> Bool { true }

    func applicationWillTerminate(_ note: Notification) {
        if console.preview == nil {
            print("quit")
            fflush(stdout)
        }
    }
}

@main
enum Screen {
    static func main() {
        let app = NSApplication.shared
        let delegate = Delegate()
        app.delegate = delegate
        app.setActivationPolicy(.regular)
        app.run()
    }
}
