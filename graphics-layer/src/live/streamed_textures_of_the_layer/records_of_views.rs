//! Which streamed texture's view is written into the record at each address, found from both
//! sides: textures are given back by the thousand while tens of thousands stand.
use graphics_layer_metal::fast_hash::{Map as HashMap};

#[derive(Default)]
pub(super) struct RecordsOfViews {
    /// The texture whose view was written there last.
    texture_at: HashMap<u64, usize>,
    /// Every record a view of the texture was written into, mostly one. Another texture's
    /// view may have been written there since.
    written_for: HashMap<usize, Vec<u64>>,
}

impl RecordsOfViews {
    pub(super) fn is_written(&mut self, record: u64, texture: usize) {
        if self.texture_at.insert(record, texture) != Some(texture) {
            let records = self.written_for.entry(texture).or_default();
            if !records.contains(&record) {
                records.push(record);
            }
        }
    }

    pub(super) fn texture_at(&self, record: u64) -> Option<usize> {
        self.texture_at.get(&record).copied()
    }

    /// Forgets `texture`, and nothing of a texture written over it.
    pub(super) fn is_given_back(&mut self, texture: usize) {
        for record in self.written_for.remove(&texture).unwrap_or_default() {
            if self.texture_at(record) == Some(texture) {
                self.texture_at.remove(&record);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_texture_given_back_takes_its_records_and_no_others() {
        let mut records = RecordsOfViews::default();
        records.is_written(0x100, 1);
        records.is_written(0x100, 1);
        records.is_written(0x120, 1);
        records.is_written(0x140, 2);
        records.is_written(0x120, 2);
        records.is_given_back(1);
        assert_eq!([0x100, 0x120, 0x140].map(|record| records.texture_at(record)), [None, Some(2), Some(2)]);
        records.is_written(0x120, 1);
        records.is_given_back(2);
        assert_eq!([0x120, 0x140].map(|record| records.texture_at(record)), [Some(1), None]);
        records.is_given_back(1);
        assert!(records.texture_at.is_empty() && records.written_for.is_empty());
    }
}
