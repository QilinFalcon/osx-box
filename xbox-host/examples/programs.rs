//! programs <file>...: every program of the console that stands in the files, translated and
//! converted as the host does it, with the time it took and a hash over all that came out.
//! Nothing is written and no GPU is used. `WINMAC_MSC_LIB` names Apple's converter,
//! `HOST_CONVERTER_PROGRAM` the program `host-converter`, `HOST_CONVERTERS` how many run.
use host::shader_conversion::converter::Target;
use host::shader_conversion::part::{ConvertedProgram, NotConverted, Part};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::time::Instant;

fn containers(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    const HEADER_BYTE_COUNT: usize = 32;
    let starts = (0..bytes.len().saturating_sub(HEADER_BYTE_COUNT)).filter(|at| bytes[*at..].starts_with(b"DXBC"));
    starts.filter_map(|at| {
        let byte_count = u32::from_le_bytes(bytes[at + 24..at + 28].try_into().unwrap()) as usize;
        bytes.get(at..at + byte_count).filter(|container| container.len() > HEADER_BYTE_COUNT)
    })
}

fn main() {
    const APPLE_9: Target = Target { converter: 0, gpu_family: 1009 };
    let converters = rayon::ThreadPoolBuilder::new().num_threads(host::settings::converters().get()).stack_size(16 << 20);
    let converters = converters.build().expect("threads");
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("the file can be read");
        let parts: Vec<_> = containers(&bytes).map(|container| Part::Alone(container.into())).collect();
        let begun = Instant::now();
        let stages: Vec<_> = parts.iter().map(Part::translated).collect();
        let translated = begun.elapsed();
        let begun = Instant::now();
        let programs: Vec<Result<Vec<ConvertedProgram>, NotConverted>> =
            converters.install(|| parts.par_iter().zip(stages).map(|(part, stages)| part.converted(stages?, APPLE_9)).collect());
        println!("{path}: translated in {translated:.1?}, converted in {:.1?}", begun.elapsed());
        let mut hash = blake3::Hasher::new();
        let mut ends = BTreeMap::<String, usize>::new();
        for programs in programs {
            let end = match programs {
                Ok(programs) => {
                    hash.update(&postcard::to_stdvec(&programs).expect("the form the host keeps them in"));
                    "converted".to_string()
                }
                Err(why) => why.to_string(),
            };
            *ends.entry(end).or_default() += 1;
        }
        ends.iter().for_each(|(end, count)| println!("{count:>5}  {end}"));
        println!("       {}", hash.finalize().to_hex());
    }
}
