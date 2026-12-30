//! Compiles every `programs/<16 digits>.<stage>.metal` with Apple's compiler and lists the libraries.
use std::fmt::Write;
use std::path::Path;
use std::process::Command;

fn run(tool: &str, arguments: &[&std::ffi::OsStr]) {
    let done = Command::new("xcrun").arg(tool).args(arguments).status().unwrap_or_else(|why| panic!("xcrun {tool}: {why}"));
    assert!(done.success(), "xcrun {tool} failed on {arguments:?}");
}

fn main() {
    let out = std::env::var_os("OUT_DIR").expect("cargo names the folder");
    let (out, programs) = (Path::new(&out), Path::new("programs"));
    println!("cargo::rerun-if-changed=programs");
    let mut sources: Vec<_> = std::fs::read_dir(programs).expect("the folder of the programs").flatten().map(|file| file.path()).collect();
    sources.retain(|path| path.extension().is_some_and(|extension| extension == "metal"));
    sources.sort();
    let mut list = String::from("&[\n");
    for source in sources {
        let name = source.file_stem().and_then(|name| name.to_str()).expect("a name in plain letters");
        let (container, stage) = name.split_once('.').expect("<16 digits>.<stage>.metal");
        let (air, library) = (out.join(name).with_extension("air"), out.join(name).with_extension("metallib"));
        run("metal", &["-std=metal4.0".as_ref(), "-O2".as_ref(), "-c".as_ref(), source.as_os_str(), "-o".as_ref(), air.as_os_str()]);
        run("metallib", &[air.as_os_str(), "-o".as_ref(), library.as_os_str()]);
        let stage = match stage {
            "compute" => "Compute",
            other => panic!("{name}: no stage `{other}`"),
        };
        writeln!(list, "    OwnProgram {{ container: {container:?}, stage: Stage::{stage}, library: include_bytes!({library:?}) }},").expect("a string takes it");
    }
    list.push(']');
    std::fs::write(out.join("programs.rs"), list).expect("the list is written");
}
