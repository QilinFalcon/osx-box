//! The tables of views the layer had the game make for one list, found again by what is bound:
//! a draw or a dispatch that has the same records bound takes the same table.
use super::games_context::GamesContext;
use crate::reading::tables::{TablePlaces, mark_of_the_records_bound, table_holds_what_is_bound};
use graphics_layer_metal::fast_hash::{Map as HashMap};

/// Good only while the list the tables were made for stays open.
#[derive(Debug, Default)]
pub(super) struct TablesMade {
    /// By the context, the layout and the mark of the records bound.
    by_what_is_bound: HashMap<(usize, usize, u64), MadeTable>,
}

#[derive(Clone, Copy, Debug)]
struct MadeTable {
    /// Where its records are in memory.
    records: usize,
    /// The word it is named with.
    table: u64,
}

pub(super) enum TableCame {
    UsedAgain(u64),
    Made(u64),
}

impl TablesMade {
    /// The table that holds what `context` has bound for `layout`: one made before, or a new one.
    ///
    /// # Safety
    /// `context` is a live context of the game on the thread that records into it, with a list
    /// open for which every table here was made; `layout` is one of its bound program's.
    pub(super) unsafe fn table_of(&mut self, places: &TablePlaces, games: &GamesContext, context: usize, layout: usize) -> TableCame {
        // SAFETY (all calls): passed on from the caller; a table here was filled for its layout.
        let mark = unsafe { mark_of_the_records_bound(places, context, layout) };
        if let Some(made) = mark.and_then(|mark| self.by_what_is_bound.get(&(context, layout, mark)))
            && unsafe { table_holds_what_is_bound(places, context, layout, made.records) }
        {
            return TableCame::UsedAgain(made.table);
        }
        let (records, table) = unsafe { games.new_filled_table_and_its_records(context, layout) };
        // Read again where raw memory was bound: the fill has made its view.
        if let Some(mark) = mark.or_else(|| unsafe { mark_of_the_records_bound(places, context, layout) }) {
            self.by_what_is_bound.insert((context, layout, mark), MadeTable { records, table });
        }
        TableCame::Made(table)
    }
}
