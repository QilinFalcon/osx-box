# FSR 4 for Metal: the model and the port, as released

`fsr4-mac-v4.7-crossover.zip` is the v4.7 release of the community Metal port of AMD's FSR 4, unchanged:

- from https://github.com/UzenUPoZiTiV4ik/fsr4-native-macos/releases/tag/crossover-v4.7
- SHA-256 `089e0ca4e0d5045406e2b8fe5a0c47d2b0fdce89beb9abbf58168b2d3b904e7c`, as that release's `SHA256SUMS.txt` has it
- 31 MB, 594 files, 88 MB unpacked

It holds the model data (FSR 4.1.2 INT8 Lite and the 4.1.1 models), the port's Metal shaders and its tools. The
network runs on the GPU alone: Metal Performance Primitives on an M5, slower kernels on M1 to M4.

Nothing in this repository uses it yet. It is here for a second upscaler beside Metal's, for Macs where Metal's
scaler fails (docs/explored.md, "The upscaler").

The model comes from AMD's FidelityFX SDK; AMD's licence and notices are inside the archive
(`third_party/fsr411/LICENSE`, `LICENSE.AMD.md`, `NOTICE.upstream.md`). The port itself is the work of its authors
and its repository names no licence.
