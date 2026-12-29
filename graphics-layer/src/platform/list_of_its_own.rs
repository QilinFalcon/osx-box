//! A list of the layer's that belongs to no list of the game's: work the layer does when the
//! game calls something that is not a list's (the levels of a streamed texture arriving).
//! Such a list is a commit of the layer's own queue, at once, behind everything committed
//! before.
use crate::submission::owed::CommitNumber;
use graphics_layer_metal::list::RecordedList;

pub trait ListOfItsOwn: Sync + std::fmt::Debug {
    /// Commits `finished` by itself, now. Nothing when the queue did not take it (it has
    /// stopped, or the native side refused the list); nothing of the list has run then. What
    /// the list names of the game's memory is the caller's to keep as it is until the list has run.
    fn commit(&self, finished: &RecordedList) -> Option<CommitNumber>;

    /// The last commit the GPU has finished; all before it have finished too.
    fn finished_up_to(&self) -> CommitNumber;

    /// A commit with a greater number is handed to the GPU after this was asked.
    fn handed_in_up_to(&self) -> CommitNumber;
}
