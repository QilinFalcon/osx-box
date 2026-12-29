//! Compiles the entries for Apple's shader converter with the converter that is kept.
const KEPT: &str = "../../shader-translator/tools/metal/bridge";

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let sources = ["src/conversion.m".to_string(), format!("{KEPT}/converter.m")];
    for source in &sources {
        println!("cargo:rerun-if-changed={source}");
    }
    println!("cargo:rerun-if-changed={KEPT}/converter.h");
    cc::Build::new().files(sources).include(KEPT).flag("-fobjc-arc").warnings(false).compile("conversion");
    for framework in ["Foundation", "Metal"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
