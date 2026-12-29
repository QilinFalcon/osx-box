//! seams: the offline side of the layer.
//!
//!   seams describe <exe> <answer key header>            writes the description to standard output
//!   seams discover <exe> <description>                  shows what discovery finds
//!   seams shape <exe> <answer key header> <name>        lists the operands of one piece of code, to pick witnesses
//!   seams check <exe> <description> <answer key header>  compares discovery with the known addresses

mod report;

use graphics_layer::authoring::answer_key;
use graphics_layer::authoring::structure::SGA;
use graphics_layer::authoring::with_reached_functions;
use graphics_layer::description::{CodeName, Description};
use graphics_layer::discovery::discover;
use graphics_layer::image::{Image, Layout};
use graphics_layer::shape::shape_of_function;
use std::process::ExitCode;

const DESCRIPTION_HEADER: &str = "# The description of sga that discovery looks for. Made by `seams describe`; do not edit.\n# Hashes of instruction streams with addresses and offsets taken out. No game bytes, no addresses.\n";

fn read_text(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
}

fn read_key(paths: &str) -> Result<String, String> {
    answer_key::read(paths).map_err(|error| format!("{paths}: {error}"))
}

fn read_bytes(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
}

fn run(arguments: &[String]) -> Result<bool, String> {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["describe", exe, key] => {
            let bytes = read_bytes(exe)?;
            let image = Image::parse(&bytes, Layout::File, None).map_err(|error| error.to_string())?;
            let known = answer_key::parse(&read_key(key)?)?;
            let description = graphics_layer::authoring::describe(&image, &known, &SGA).map_err(|error| error.to_string())?;
            print!("{DESCRIPTION_HEADER}{}", description.to_text());
            Ok(true)
        }
        ["shape", exe, key, name] => {
            let bytes = read_bytes(exe)?;
            let image = Image::parse(&bytes, Layout::File, None).map_err(|error| error.to_string())?;
            let known = with_reached_functions(&image, &answer_key::parse(&read_key(key)?)?, &SGA).map_err(|error| error.to_string())?;
            let Ok(code_name) = name.parse::<CodeName>();
            let code = known
                .code_of(&code_name)
                .ok_or_else(|| format!("{name} is not in the answer key"))?;
            let shape = shape_of_function(&image, code).ok_or_else(|| format!("no code at {code:#x}"))?;
            print!("{}", report::shape_text(&shape));
            Ok(true)
        }
        ["discover", exe, description] | ["check", exe, description, _] => {
            let bytes = read_bytes(exe)?;
            let image = Image::parse(&bytes, Layout::File, None).map_err(|error| error.to_string())?;
            let description = Description::parse(&read_text(description)?).map_err(|error| error.to_string())?;
            let discovery = discover(&image, &description);
            match words.get(3) {
                None => {
                    print!("{}", report::discovery_text(&discovery));
                    Ok(true)
                }
                Some(key) => {
                    let known =
                        with_reached_functions(&image, &answer_key::parse(&read_key(key)?)?, &SGA).map_err(|error| error.to_string())?;
                    let comparison = report::compare(&discovery, &known);
                    print!("{}", comparison.text);
                    Ok(comparison.wrong_count == 0)
                }
            }
        }
        _ => Err("usage (a key is one file or several with ':' between them): seams describe <exe> <key> | discover <exe> <description> | check <exe> <description> <key>".to_string()),
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
