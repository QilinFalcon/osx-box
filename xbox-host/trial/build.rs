fn main() {
    println!("cargo::rerun-if-changed=src/program.c");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        cc::Build::new().file("src/program.c").flag("-msse4a").flag("-mclwb").compile("program");
    }
}
