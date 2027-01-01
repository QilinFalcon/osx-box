//! Builds the native encoder and the test host into a static library, for the GPU tests only
//! (feature `gpu-tests`, macOS). Without the feature this does nothing: in the game the native
//! side is compiled into the host's own native library.
use std::path::{Path, PathBuf};
use std::process::Command;

const NATIVE_SOURCES: &[&str] = &[
    "native/library.m",
    "native/library_memory.m",
    "native/library_target_textures.m",
    "native/metal4_memory.m",
    "native/metal4_memory_tally.m",
    "native/library_window.m",
    "native/library_archives.m",
    "native/library_pipelines.m",
    "native/library_streamed_textures.m",
    "native/test_host_library.m",
    "native/metal4_frames_between.m",
    "native/metal4_overlay.m",
    "native/metal4_panel.m",
    "native/metal4_menu.m",
    "native/test_host_atomic.m",
    "native/test_host_shared_exponent.m",
    "native/metal4_picture_program.m",
    "native/metal4_capture.m",
    "native/metal4_work.m",
    "native/test_host_work.m",
    "native/metal4_queue.m",
    "native/metal4_stalls.m",
    "native/test_host_queue.m",
    "native/metal4_depth_stencil.m",
    "native/metal4_heap_textures.m",
    "native/test_host_view_heap.m",
    "native/metal4_samplers.m",
    "native/metal4_sample_counts.m",
    "native/metal4_tile_heaps.m",
    "native/metal4_streamed_textures.m",
    "native/test_host_streamed_textures.m",
    "native/metal4_upscale.m",
    "native/test_host_upscale.m",
    "native/test_host_fgng.m",
    "native/metal4_buffer_copies.m",
    "native/metal4_target_textures.m",
    "native/test_host_target_textures.m",
    "native/metal4_present.m",
    "native/metal4_screen.m",
    "native/metal4_film.m",
    "native/test_host_present.m",
    "native/metal4_encoder.m",
    "native/metal4_ray_structures.m",
    "native/test_host_rays.m",
    "native/metal4_texture_copies.m",
    "native/metal4_pass_encoder.m",
    "native/metal4_pass_steps.m",
    "native/metal4_pass_targets.m",
    "native/test_host.m",
    "native/test_host_pass.m",
];
const NATIVE_HEADERS: &[&str] = &[
    "native/library.h",
    "native/metal4_where_a_commit_is.h",
    "native/library_window.h",
    "native/library_archives.h",
    "native/library_pipelines.h",
    "native/library_streamed_textures.h",
    "native/metal4_ray_structures.h",
    "native/test_host_rays.h",
    "native/metal4_frames_between.h",
    "native/metal4_overlay.h",
    "native/metal4_panel.h",
    "native/metal4_menu.h",
    "native/test_host_atomic.h",
    "native/test_host_shared_exponent.h",
    "native/metal4_picture_program.h",
    "native/metal4_queue_barrier.h",
    "native/metal4_capture.h",
    "native/metal4_work.h",
    "native/test_host_work.h",
    "native/metal4_queue.h",
    "native/metal4_screen.h",
    "native/metal4_film.h",
    "native/metal4_stalls.h",
    "native/test_host_queue.h",
    "native/metal4_depth_stencil.h",
    "native/metal4_heap_textures.h",
    "native/test_host_view_heap.h",
    "native/metal4_samplers.h",
    "native/metal4_sample_counts.h",
    "native/library_memory.h",
    "native/library_target_textures.h",
    "native/library_objects.h",
    "native/metal4_memory.h",
    "native/metal4_memory_tally.h",
    "native/metal4_tile_heaps.h",
    "native/metal4_streamed_textures.h",
    "native/test_host_streamed_textures.h",
    "native/metal4_upscale.h",
    "native/test_host_upscale.h",
    "native/test_host_fgng.h",
    "native/metal4_buffer_copies.h",
    "native/metal4_target_textures.h",
    "native/test_host_target_textures.h",
    "native/metal4_present.h",
    "native/metal4_format_bytes.h",
    "native/test_host_present.h",
    "native/metal4_encoder.h",
    "native/metal4_texture_copies.h",
    "native/metal4_pass_steps.h",
    "native/metal4_list_words.h",
    "native/metal4_pass_encoder.h",
    "native/metal4_pass_targets.h",
    "native/metal4_render_commands.h",
    "native/test_host.h",
    "native/test_host_pass.h",
    "native/test_host_state.h",
];
/// The first version's argument layout, which a test compares ours with. It stays where it is.
const FIRST_VERSION_SOURCES: [&str; 2] = ["../../prototypes/first-layer/mtl4_compute.m", "../../prototypes/first-layer/mtl4_lists.m"];
const LIBRARY_NAME: &str = "graphics_layer_metal_native";
/// The layer is for this Mac's macOS only; nothing in it allows for an older system.
const MACOS_DEPLOYMENT_TARGET_FLAG: &str = "-mmacosx-version-min=27.0";

fn run(command: &mut Command) {
    let status = command
        .status()
        .unwrap_or_else(|error| panic!("{command:?} did not start: {error}"));
    assert!(status.success(), "{command:?} failed");
}

fn compile(source: &str, output_folder: &Path, warnings_are_errors: bool) -> PathBuf {
    let object = output_folder.join(Path::new(source).with_extension("o").file_name().expect("a file name"));
    let mut clang = Command::new("xcrun");
    clang.args(["clang", "-c", "-O2", "-fobjc-arc", "-Wall", MACOS_DEPLOYMENT_TARGET_FLAG]);
    if warnings_are_errors {
        clang.args(["-Wextra", "-Werror"]);
    } else {
        clang.arg("-w");
    }
    run(clang.arg(source).arg("-o").arg(&object));
    object
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let wanted = std::env::var_os("CARGO_FEATURE_GPU_TESTS").is_some();
    let for_macos = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos");
    if !(wanted && for_macos) {
        return;
    }
    let output_folder = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let own_objects = NATIVE_SOURCES.iter().map(|source| compile(source, &output_folder, true));
    let first_version_objects = FIRST_VERSION_SOURCES.map(|source| compile(source, &output_folder, false));
    let library = output_folder.join(format!("lib{LIBRARY_NAME}.a"));
    let _ = std::fs::remove_file(&library);
    run(Command::new("xcrun")
        .args(["ar", "rcs"])
        .arg(&library)
        .args(own_objects)
        .args(first_version_objects));

    for path in NATIVE_SOURCES.iter().chain(NATIVE_HEADERS).chain(&FIRST_VERSION_SOURCES) {
        println!("cargo:rerun-if-changed={path}");
    }
    println!("cargo:rustc-link-search=native={}", output_folder.display());
    println!("cargo:rustc-link-lib=static={LIBRARY_NAME}");
    println!("cargo:rustc-link-lib=framework=Metal");
    println!("cargo:rustc-link-lib=framework=Foundation");
    // The test host's layer for a whole frame.
    println!("cargo:rustc-link-lib=framework=QuartzCore");
    // The game's window.
    println!("cargo:rustc-link-lib=framework=AppKit");
    // The trial of Metal's temporal scaler.
    println!("cargo:rustc-link-lib=framework=MetalFX");
    // The film of what the layer shows.
    for framework in ["AVFoundation", "CoreMedia", "CoreVideo", "IOSurface"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
