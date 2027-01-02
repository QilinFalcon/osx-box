// The screen's few sounds, made here from sine waves: no sound file is shipped.
import AVFoundation

final class Sound {
    enum Kind { case move, choose, back, boot, done }

    private let engine = AVAudioEngine()
    private let short = AVAudioPlayerNode()
    private let long = AVAudioPlayerNode()
    private let format = AVAudioFormat(standardFormatWithSampleRate: 44_100, channels: 2)!
    private var sounds: [Kind: AVAudioPCMBuffer] = [:]
    var silent = false

    init() {
        for player in [short, long] {
            engine.attach(player)
            engine.connect(player, to: engine.mainMixerNode, format: format)
        }
        engine.mainMixerNode.outputVolume = 0.6
        sounds[.move] = made([(1_480, 0, 0.09)], loud: 0.07)
        sounds[.choose] = made([(880, 0, 0.16), (1_320, 0.05, 0.22)], loud: 0.10)
        sounds[.back] = made([(660, 0, 0.14), (440, 0.05, 0.2)], loud: 0.08)
        sounds[.done] = made([(523.25, 0, 0.9), (783.99, 0.12, 0.9), (1_046.5, 0.24, 1.2)], loud: 0.08)
        sounds[.boot] = made([(110, 0, 3.2), (164.81, 0.2, 3.0), (220, 0.5, 2.8), (329.63, 0.9, 2.6), (554.37, 1.3, 2.4)], loud: 0.07, rises: 0.9)
    }

    /// Notes as (hertz, begins at, lasts), each fading out; `rises` is how long a note takes to be there.
    private func made(_ notes: [(Double, Double, Double)], loud: Float, rises: Double = 0.006) -> AVAudioPCMBuffer? {
        let rate = format.sampleRate
        let lasts = notes.map { $0.1 + $0.2 }.max() ?? 0
        let frames = AVAudioFrameCount(lasts * rate)
        guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frames), let channels = buffer.floatChannelData else { return nil }
        buffer.frameLength = frames
        for frame in 0..<Int(frames) {
            let time = Double(frame) / rate
            var sample = 0.0
            for (hertz, begins, length) in notes where time >= begins && time < begins + length {
                let into = time - begins
                let there = min(1, into / rises) * pow(1 - into / length, 2.2)
                sample += there * (sin(2 * .pi * hertz * into) + 0.25 * sin(4 * .pi * hertz * into))
            }
            let value = Float(sample) * loud
            channels[0][frame] = value
            channels[1][frame] = value
        }
        return buffer
    }

    func play(_ kind: Kind) {
        guard !silent, let sound = sounds[kind] else { return }
        if !engine.isRunning {
            guard (try? engine.start()) != nil else { return }
        }
        let player = kind == .boot || kind == .done ? long : short
        player.scheduleBuffer(sound, at: nil, options: .interrupts)
        player.play()
    }
}
