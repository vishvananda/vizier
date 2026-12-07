//! Captures the exact state a rules fault was raised from.
//!
//! A search reports a fault as [`SimulationError::RulesFault`], which names
//! the fault but not the position. That is enough to classify a failure and
//! not enough to fix one. When this recorder is armed, the hypothetical
//! adapter snapshots the state it is about to submit against, and on a fault
//! keeps that snapshot with the command that raised it. A caller can then
//! serialize the snapshot through the wire crate and replay it.
//!
//! The recorder is thread local and disarmed by default. Arming it makes
//! every hypothetical transition clone the state, which is far too expensive
//! for play; it is for a diagnostic run only.

use std::cell::RefCell;

use vizier_core::PlayerId;

use crate::game::error::EngineFault;
use crate::state::MagicState;

/// One captured fault: what was raised, the state it was raised from, and
/// the command that raised it.
pub struct CapturedFault {
    pub fault: EngineFault,
    /// The state as it stood before the faulting command was submitted.
    pub state: Box<MagicState>,
    /// The command's debug form. Commands have no public codec, and the
    /// state plus this text is enough to reproduce by hand.
    pub command: String,
    pub player: PlayerId,
    /// The stack at the point production turned the fault into an outcome.
    /// A fault returned through `?` has already left its own frame, so this
    /// names the conversion and its callers rather than the exact line that
    /// decided to fault. Requires `RUST_BACKTRACE`.
    pub backtrace: Option<String>,
    /// The source line that converted the fault into an outcome.
    pub site: Option<String>,
    /// What production was doing: the ability and its source card, when the
    /// fault came from resolving one.
    pub subject: Option<String>,
}

thread_local! {
    static RECORDER: RefCell<Recorder> = const { RefCell::new(Recorder {
        armed: false,
        captured: None,
        backtrace: None,
        site: None,
        subject: None,
    }) };
}

struct Recorder {
    armed: bool,
    captured: Option<CapturedFault>,
    backtrace: Option<String>,
    site: Option<String>,
    subject: Option<String>,
}

/// Starts recording on this thread and clears any previous capture.
pub fn arm() {
    RECORDER.with(|recorder| {
        let mut recorder = recorder.borrow_mut();
        recorder.armed = true;
        recorder.captured = None;
        recorder.backtrace = None;
        recorder.site = None;
        recorder.subject = None;
    });
}

/// Stops recording on this thread.
pub fn disarm() {
    RECORDER.with(|recorder| {
        let mut recorder = recorder.borrow_mut();
        recorder.armed = false;
        recorder.captured = None;
        recorder.backtrace = None;
        recorder.site = None;
        recorder.subject = None;
    });
}

/// Whether a transition should pay for a pre-command snapshot.
#[must_use]
pub(crate) fn armed() -> bool {
    RECORDER.with(|recorder| recorder.borrow().armed)
}

/// Takes the first fault captured since [`arm`], leaving the recorder armed.
#[must_use]
pub fn take() -> Option<CapturedFault> {
    RECORDER.with(|recorder| recorder.borrow_mut().captured.take())
}

/// What the recorder noted without a full capture.
///
/// Only the hypothetical adapter snapshots the state it is about to submit
/// against, so a fault raised by a live command has no [`CapturedFault`].
/// These notes are what there is for one, and they are usually enough:
/// the staging error names the event that refused to apply.
#[derive(Debug, Default, Clone)]
pub struct Notes {
    /// What production was doing, such as `stage refused: Precondition`.
    pub subject: Option<String>,
    /// The source line that turned the fault into an outcome.
    pub site: Option<String>,
    /// The stack at that line. Requires `RUST_BACKTRACE`.
    pub backtrace: Option<String>,
}

/// The notes taken since [`arm`], leaving the recorder armed.
#[must_use]
pub fn notes() -> Notes {
    RECORDER.with(|recorder| {
        let mut recorder = recorder.borrow_mut();
        Notes {
            subject: recorder.subject.take(),
            site: recorder.site.take(),
            backtrace: recorder.backtrace.take(),
        }
    })
}

/// Notes what production is resolving, so a fault raised inside it names the
/// ability rather than only the line that reported it. Overwritten freely:
/// the value that matters is the one set when the fault is recorded.
pub(crate) fn note_subject(subject: impl FnOnce() -> String) {
    RECORDER.with(|recorder| {
        let Ok(mut recorder) = recorder.try_borrow_mut() else {
            return;
        };
        if !recorder.armed || recorder.captured.is_some() {
            return;
        }
        recorder.subject = Some(subject());
    });
}

/// Notes the stack where production converted a fault into an outcome. The
/// hypothetical boundary attaches it to the next capture.
pub(crate) fn note_conversion(site: &'static std::panic::Location<'static>) {
    RECORDER.with(|recorder| {
        let Ok(mut recorder) = recorder.try_borrow_mut() else {
            return;
        };
        if !recorder.armed || recorder.captured.is_some() {
            return;
        }
        recorder.site = Some(format!("{}:{}", site.file(), site.line()));
        recorder.backtrace = Some(std::backtrace::Backtrace::capture().to_string());
    });
}

/// Records a fault. The first capture since arming wins, because the first
/// fault on a search path is the one that explains the rest.
pub(crate) fn record(
    fault: EngineFault,
    state: Box<MagicState>,
    command: String,
    player: PlayerId,
) {
    RECORDER.with(|recorder| {
        let mut recorder = recorder.borrow_mut();
        if !recorder.armed || recorder.captured.is_some() {
            return;
        }
        let backtrace = recorder.backtrace.take();
        let site = recorder.site.take();
        let subject = recorder.subject.take();
        recorder.captured = Some(CapturedFault {
            fault,
            state,
            command,
            player,
            backtrace,
            site,
            subject,
        });
    });
}
