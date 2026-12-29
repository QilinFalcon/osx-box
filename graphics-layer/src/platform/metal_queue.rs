//! The one Metal queue as the submission and the texture loader see it, over the layer's
//! native library.
use super::commits_kept::CommitsKept;
use super::list_of_its_own::ListOfItsOwn;
use super::system;
use crate::submission::owed::CommitNumber;
use crate::submission::submitter::{MetalQueue, Stopped};
use graphics_layer_metal::list::RecordedList;
use graphics_layer_metal::native_library::{NativeLibrary, PieceOfACommit, Refused, Work};
use graphics_layer_metal::present::{PresentResultWords, SaidOfAFrame};
use graphics_layer_metal::render_pass::TextureHandle;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// A frame to show: the picture and the list that draws it into the window.
#[derive(Clone, Debug)]
pub struct Frame {
    pub picture: TextureHandle,
    /// The game's own picture of its interface, laid over the picture.
    pub interface: Option<TextureHandle>,
    /// It is encoded for BT.2100 PQ, not for sRGB.
    pub picture_is_pq: bool,
    pub list: Arc<RecordedList>,
    pub results: &'static PresentResultWords,
    pub said: SaidOfAFrame,
}

#[derive(Debug)]
pub enum WorkOfTheLayer {
    Recorded(Work),
    Frame(Frame),
}

/// A choice: a frame as slow as this is seen as a stop.
const A_SLOW_COMMIT: Duration = Duration::from_millis(100);

/// What the lists handed to this name, their makers hold until it has run: that is the promise
/// `NativeLibrary::commit` asks for, and it is asked of whoever records into the game's lists.
#[derive(Debug)]
pub struct OneQueue {
    library: NativeLibrary,
    last_commit: AtomicU64,
    /// The commit of the frame shown last; 0 before the first.
    frame_shown_last: AtomicU64,
    skipped_commands: AtomicU64,
    refused: OnceLock<Refused>,
    commits: CommitsKept,
    before_a_commit: OnceLock<fn()>,
}

impl OneQueue {
    pub fn new(library: NativeLibrary) -> Self {
        Self {
            library,
            last_commit: AtomicU64::new(0),
            frame_shown_last: AtomicU64::new(0),
            skipped_commands: AtomicU64::new(0),
            refused: OnceLock::new(),
            commits: CommitsKept::default(),
            before_a_commit: OnceLock::new(),
        }
    }

    /// `told` is called from now on before everything that is committed.
    pub fn before_every_commit(&self, told: fn()) {
        let _ = self.before_a_commit.set(told);
    }

    /// The library behind the queue: it also makes what the texture loader asks for
    /// (`StreamedTextureMaker`).
    pub fn library(&self) -> &NativeLibrary {
        &self.library
    }

    /// The number of the last commit made, by the game's queues or by a list of the layer's own.
    pub fn last_commit(&self) -> u64 {
        self.last_commit.load(Ordering::Acquire)
    }

    pub fn frame_shown_last(&self) -> CommitNumber {
        CommitNumber(self.frame_shown_last.load(Ordering::Acquire))
    }

    /// Commands left out because their memory had no address for the GPU.
    pub fn skipped_commands(&self) -> u64 {
        self.skipped_commands.load(Ordering::Relaxed)
    }

    pub fn has_run(&self, commit: CommitNumber, at_most: Duration) -> bool {
        self.library.wait(commit.0, at_most)
    }

    /// What the GPU or the encoder said last of why, if anything.
    pub fn why_it_stopped(&self) -> String {
        let refused = self.refused.get().map(|refused| format!("{refused:?}"));
        self.error_of_a_commit().or(refused).unwrap_or_default()
    }

    /// The first commit the GPU reported an error for: its number, its pieces with kind and
    /// place, and Metal's words. Which of its pieces did not finish Metal 4 does not say
    /// (`MTL4CommitFeedback` has the error and two times, nothing by encoder).
    pub fn error_of_a_commit(&self) -> Option<String> {
        let progress = self.library.progress();
        let error = progress.error?;
        Some(format!(
            "{}; in Metal's words: {}",
            self.commits.said_of(progress.failed_commit),
            error.replace('\n', " ")
        ))
    }

    pub(super) fn note(&self, commit: u64) -> CommitNumber {
        // Two threads commit; the later number stays.
        self.last_commit.fetch_max(commit, Ordering::AcqRel);
        CommitNumber(commit)
    }

    /// The GPU's time for the book's row of the frame, and one line in the log for a commit it
    /// worked on longer than whole frames take.
    fn note_the_time_on_the_gpu(&self) {
        let did = self.library.what_the_gpu_did();
        crate::frame_book::every_frame::a_commit_was_made(&did);
        if let Some((commit, time)) = did.slowest_since_asked.filter(|(_, time)| *time > A_SLOW_COMMIT) {
            system::say(&format!(
                "SLOW ON THE GPU: {} ms, {}",
                time.as_millis(),
                self.commits.said_of(commit)
            ));
        }
    }

    fn commit_recorded(&self, works: &[Work], handed_in_at: Instant) -> Option<CommitNumber> {
        let timed = crate::frame_book::committed(works);
        match crate::frame_book::pictures_of_the_run::around_these(works, timed) {
            None => self.commit_pieces(works, timed, handed_in_at),
            Some(around) => super::pictures_of_the_queue::commit_with_copies(self, works, timed, &around),
        }
    }

    /// Commits `works`, which the frame book has heard of; `timed`: the place of the first
    /// among the pieces of a frame it writes down whole.
    pub(super) fn commit_pieces(&self, works: &[Work], timed: Option<usize>, handed_in_at: Instant) -> Option<CommitNumber> {
        if let Some(told) = self.before_a_commit.get() {
            told();
        }
        let began = Instant::now();
        // SAFETY: the promise of this type.
        let committed = unsafe { self.library.commit_timed_or_not(works, timed.is_some(), handed_in_at.elapsed(), crate::frame_book::trial::way_of_a_commit()) }
            .map_err(|refused| self.refused.set(refused))
            .ok()?;
        if let Some(first_piece) = timed {
            crate::frame_book::was_committed_as(committed.commit, first_piece, works.len());
        }
        {
            static MICROSECONDS: AtomicU64 = AtomicU64::new(0);
            static COMMITS: AtomicU64 = AtomicU64::new(0);
            let all = MICROSECONDS.fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
            let count = COMMITS.fetch_add(1, Ordering::Relaxed) + 1;
            if count.is_multiple_of(4096) {
                system::say(&format!("encoding and committing: {count} commits of the game's work took {} ms in all", all / 1000));
            }
        }
        self.commits.keep(committed.commit, works.iter().map(PieceOfACommit::of).collect());
        self.skipped_commands.fetch_add(committed.skipped_command_count, Ordering::Relaxed);
        self.note_the_time_on_the_gpu();
        Some(self.note(committed.commit))
    }
}

impl MetalQueue for &'static OneQueue {
    type Work = WorkOfTheLayer;

    /// A frame is a commit of its own. One that is not shown is counted in its results and
    /// stops nothing: what is due with it is due with the work before it.
    fn commit(&mut self, works: Vec<WorkOfTheLayer>, handed_in_at: Instant) -> Result<CommitNumber, Stopped> {
        let mut last = CommitNumber(self.last_commit.load(Ordering::Acquire));
        let mut recorded = Vec::with_capacity(works.len());
        for work in works {
            match work {
                WorkOfTheLayer::Recorded(work) => recorded.push(work),
                WorkOfTheLayer::Frame(frame) => {
                    if !recorded.is_empty() {
                        last = self.commit_recorded(&std::mem::take(&mut recorded), handed_in_at).ok_or(Stopped::NotEncoded)?;
                    }
                    // SAFETY: the promise of this type.
                    crate::frame_book::a_frame_was_shown();
                    if let Some(shown) = unsafe {
                        self.library
                            .show(frame.picture, frame.interface, frame.picture_is_pq, &frame.list, frame.results, frame.said)
                    } {
                        let frame_shown = PieceOfACommit {
                            kind: "frame shown",
                            place: 0,
                            word_count: frame.list.words().len(),
                        };
                        self.commits.keep(shown, vec![frame_shown]);
                        self.frame_shown_last.store(shown, Ordering::Release);
                        last = self.note(shown);
                    }
                }
            }
        }
        if !recorded.is_empty() {
            last = self.commit_recorded(&recorded, handed_in_at).ok_or(Stopped::NotEncoded)?;
        }
        Ok(last)
    }

    fn finished(&self) -> CommitNumber {
        CommitNumber(self.library.progress().finished_commit)
    }

    fn gpu_error(&self) -> bool {
        self.library.progress().error.is_some()
    }
}

impl ListOfItsOwn for OneQueue {
    fn commit(&self, finished: &RecordedList) -> Option<CommitNumber> {
        self.commit_recorded(&[Work::Compute(finished.clone())], Instant::now())
    }

    fn finished_up_to(&self) -> CommitNumber {
        CommitNumber(self.library.progress().finished_commit)
    }

    fn handed_in_up_to(&self) -> CommitNumber {
        CommitNumber(self.library.progress().last_commit)
    }
}
