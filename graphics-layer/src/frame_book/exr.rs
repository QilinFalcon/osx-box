//! A picture of floats as an OpenEXR file: one part of scanlines, not compressed, every
//! component a float of 32 bits or of 16. The format is the published one (openexr.com,
//! "OpenEXR File Layout"); written here whole since the layer brings no library for it.
//! Preview and every tool for such pictures open it and set an exposure.
//!
//! A picture of one component is "Y" (shown grey); of more, "R", "G", "B", "A".

/// The names of the components of a picture of `component_count`, in the order the texels
/// have them.
fn names(component_count: usize) -> &'static [&'static str] {
    match component_count {
        1 => &["Y"],
        2 => &["R", "G"],
        3 => &["R", "G", "B"],
        _ => &["R", "G", "B", "A"],
    }
}

fn attribute(file: &mut Vec<u8>, name: &str, kind: &str, value: &[u8]) {
    file.extend_from_slice(name.as_bytes());
    file.push(0);
    file.extend_from_slice(kind.as_bytes());
    file.push(0);
    file.extend_from_slice(&(value.len() as i32).to_le_bytes());
    file.extend_from_slice(value);
}

/// A float of 32 bits as the nearest float of 16; too large becomes infinite.
pub fn to_half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    let exponent = (bits >> 23 & 0xff) as i32 - 127;
    let mantissa = bits & 0x7f_ffff;
    if exponent == 128 {
        return sign | 0x7c00 | if mantissa != 0 { 0x200 } else { 0 };
    }
    if exponent > 15 {
        return sign | 0x7c00;
    }
    if exponent >= -14 {
        let rounded = (((exponent + 15) as u32) << 10 | mantissa >> 13) + (mantissa >> 12 & 1);
        return sign | rounded as u16;
    }
    if exponent >= -25 {
        let whole = mantissa | 0x80_0000;
        let shift = (-exponent - 14 + 13) as u32;
        return sign | ((whole >> shift) + (whole >> (shift - 1) & 1)) as u16;
    }
    sign
}

/// The file of a picture `width` by `height` whose texels are `component_count` floats each,
/// row after row in `values`; `as_halves`: stored as floats of 16 bits.
pub fn file_of(width: u32, height: u32, component_count: usize, values: &[f32], as_halves: bool) -> Vec<u8> {
    assert_eq!(values.len(), width as usize * height as usize * component_count);
    let names = names(component_count);
    // The file has the components in the order of their names.
    let mut in_the_file: Vec<usize> = (0..component_count).collect();
    in_the_file.sort_by_key(|index| names[*index]);
    let bytes_a_value = if as_halves { 2 } else { 4 };

    let mut file = Vec::new();
    file.extend_from_slice(&[0x76, 0x2f, 0x31, 0x01, 2, 0, 0, 0]);
    let mut channels = Vec::new();
    for index in &in_the_file {
        channels.extend_from_slice(names[*index].as_bytes());
        channels.push(0);
        channels.extend_from_slice(&(if as_halves { 1i32 } else { 2i32 }).to_le_bytes());
        channels.extend_from_slice(&[0; 4]);
        channels.extend_from_slice(&1i32.to_le_bytes());
        channels.extend_from_slice(&1i32.to_le_bytes());
    }
    channels.push(0);
    attribute(&mut file, "channels", "chlist", &channels);
    attribute(&mut file, "compression", "compression", &[0]);
    let window: Vec<u8> = [0, 0, width as i32 - 1, height as i32 - 1]
        .iter()
        .flat_map(|side| side.to_le_bytes())
        .collect();
    attribute(&mut file, "dataWindow", "box2i", &window);
    attribute(&mut file, "displayWindow", "box2i", &window);
    attribute(&mut file, "lineOrder", "lineOrder", &[0]);
    attribute(&mut file, "pixelAspectRatio", "float", &1f32.to_le_bytes());
    attribute(&mut file, "screenWindowCenter", "v2f", &[0; 8]);
    attribute(&mut file, "screenWindowWidth", "float", &1f32.to_le_bytes());
    file.push(0);

    let row_byte_count = width as usize * component_count * bytes_a_value;
    let first_row = file.len() + height as usize * 8;
    for row in 0..height as usize {
        file.extend_from_slice(&((first_row + row * (8 + row_byte_count)) as u64).to_le_bytes());
    }
    file.reserve(height as usize * (8 + row_byte_count));
    for (row, of_the_row) in values.chunks_exact(width as usize * component_count).enumerate() {
        file.extend_from_slice(&(row as i32).to_le_bytes());
        file.extend_from_slice(&(row_byte_count as i32).to_le_bytes());
        for index in &in_the_file {
            for texel in of_the_row.chunks_exact(component_count) {
                match as_halves {
                    true => file.extend_from_slice(&to_half(texel[*index]).to_le_bytes()),
                    false => file.extend_from_slice(&texel[*index].to_le_bytes()),
                }
            }
        }
    }
    file
}

#[cfg(test)]
mod tests {
    use super::super::texels::half;
    use super::*;

    #[test]
    fn a_float_becomes_the_nearest_of_sixteen_bits_and_comes_back() {
        for value in [0.0, 1.0, -2.0, 0.5, 65504.0, 2f32.powi(-24), 2f32.powi(-14), 0.1] {
            let back = half(to_half(value));
            assert!((back - value).abs() <= value.abs() / 1024.0, "{value} came back as {back}");
        }
        assert_eq!(to_half(1.0), 0x3c00);
        assert_eq!(to_half(1e9), 0x7c00);
        assert_eq!(to_half(f32::NEG_INFINITY), 0xfc00);
        assert!(half(to_half(f32::NAN)).is_nan());
        assert_eq!(to_half(1e-30), 0);
    }

    #[test]
    fn the_file_has_a_place_for_every_row_and_the_components_by_name() {
        // Two by two texels of red, green and blue.
        let values: Vec<f32> = (0..12).map(|number| number as f32).collect();
        let file = file_of(2, 2, 3, &values, false);
        assert_eq!(file[..4], [0x76, 0x2f, 0x31, 0x01]);
        let rows = file.len() - 2 * (8 + 2 * 3 * 4);
        let place_of_the_second = u64::from_le_bytes(file[rows - 8..rows].try_into().unwrap()) as usize;
        assert_eq!(place_of_the_second, rows + 8 + 24);
        assert_eq!(file[place_of_the_second..place_of_the_second + 4], 1i32.to_le_bytes());
        // Blue first in the file: of the second row the blues are 8 and 11.
        let blue = &file[place_of_the_second + 8..place_of_the_second + 16];
        assert_eq!(blue, [8f32.to_le_bytes(), 11f32.to_le_bytes()].concat());
        let halves = file_of(2, 2, 3, &values, true);
        assert_eq!(file.len() - halves.len(), 12 * 2);
    }
}
