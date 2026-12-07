//! What a faulting game leaves behind, so the fault outlives the run.
//!
//! A capture records the corpus and nothing else, so reproducing a fault
//! meant replaying the deck pair and the seed. That works only while nothing
//! about the evaluator, the schema, the search budget or the engine has
//! changed, and over a run long enough to find rare faults something always
//! has. A state snapshot does not expire.

use std::fmt::Write as _;

/// Writes what a faulting game left behind: the state the faulting command
/// was submitted against, and where the fault was raised.
///
/// The snapshot is the part that does not expire. A deck pair and a seed
/// reproduce a game only while nothing else has changed, and over a run long
/// enough to find rare faults something always has.
pub fn write(
    directory: &str,
    label: &str,
    captured: Option<&vizier_magic::fault_capture::CapturedFault>,
    notes: &vizier_magic::fault_capture::Notes,
) -> String {
    if std::fs::create_dir_all(directory).is_err() {
        return format!("could not create {directory}");
    }
    let mut report = format!("label: {label}\n");
    if let Some(site) = &notes.site {
        let _ = writeln!(report, "site: {site}");
    }
    if let Some(subject) = &notes.subject {
        let _ = writeln!(report, "subject: {subject}");
    }
    let mut written = Vec::new();
    if let Some(capture) = captured {
        let _ = writeln!(report, "fault: {:?}", capture.fault);
        let _ = writeln!(report, "player: {:?}", capture.player);
        let _ = writeln!(report, "command: {}", capture.command);
        let bytes = vizier_magic_wire::encode_snapshot_bytes(&capture.state);
        let path = std::path::Path::new(directory).join(format!("{label}.state.pb"));
        if std::fs::write(&path, &bytes).is_ok() {
            written.push(format!("{} ({} bytes)", path.display(), bytes.len()));
        }
    }
    let path = std::path::Path::new(directory).join(format!("{label}.txt"));
    let _ = std::fs::write(&path, report);
    written.push(path.display().to_string());
    format!("wrote {}", written.join(", "))
}

/// Writes the position a search is about to decide from, when
/// `VIZIER_LEARN_POSITIONS` names a directory, with a line in its index
/// saying what the search then spent on it: how the fixed positions the node
/// profile measures are chosen and kept.
pub fn write_position(
    engine: &vizier_magic::MagicEngine,
    (index, actor): (u64, vizier_core::PlayerId),
    (nodes, depth): (u64, u16),
    took: std::time::Duration,
) {
    let Some(directory) = std::env::var_os("VIZIER_LEARN_POSITIONS") else {
        return;
    };
    let view = engine.project(actor);
    let summary = format!(
        "turn {} {:?}/{:?} actor {} board {} stack {} nodes {nodes} depth {depth} {:.2}s",
        view.turn.ordinal,
        view.turn.phase,
        view.turn.step,
        actor.0,
        view.battlefield.len(),
        view.stack.len(),
        took.as_secs_f64()
    );
    let directory = std::path::Path::new(&directory);
    if std::fs::create_dir_all(directory).is_err() {
        return;
    }
    let bytes = vizier_magic_wire::encode_snapshot_bytes(engine.state());
    let _ = std::fs::write(directory.join(format!("{index}.state.pb")), bytes);
    let mut listing = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join("index.txt"));
    if let Ok(listing) = listing.as_mut() {
        use std::io::Write as _;
        let _ = writeln!(listing, "{index} {summary}");
    }
}

/// What a hard search was asked, for the collection of hard positions
/// `VIZIER_HARD_POSITIONS` keeps.
pub struct HardSearch<'a> {
    /// Names the game among a batch's: its seed and both lists.
    pub game: &'a str,
    pub seed: u64,
    pub decision: (u64, vizier_core::PlayerId),
    pub nodes: u64,
    /// The ply the search completed.
    pub depth: u16,
    pub took: std::time::Duration,
    /// Searched from the actor's view, in the world this game's seed and
    /// decision sample, rather than the live game.
    pub view: bool,
    pub decision_horizon: bool,
}

/// Keeps a position whose search was hard, when
/// `VIZIER_HARD_POSITIONS` names a directory: its state, and a line in the
/// directory's index with what the search spent and the command that
/// searches it again the same way. These are the positions to debug and
/// optimise the search on; a batch leaves them behind as it plays.
pub fn write_hard_position(engine: &vizier_magic::MagicEngine, search: &HardSearch<'_>) {
    let Some(directory) = std::env::var_os("VIZIER_HARD_POSITIONS") else {
        return;
    };
    let directory = std::path::Path::new(&directory);
    if std::fs::create_dir_all(directory).is_err() {
        return;
    }
    let (index, actor) = search.decision;
    let name = format!("{}-{index}.state.pb", search.game);
    let path = directory.join(&name);
    if std::fs::write(
        &path,
        vizier_magic_wire::encode_snapshot_bytes(engine.state()),
    )
    .is_err()
    {
        return;
    }
    let view = engine.project(actor);
    let horizon = if search.decision_horizon {
        " decisions"
    } else {
        ""
    };
    let replay = if search.view {
        format!(
            "VIZIER_POSITION_VIEW=1 VIZIER_POSITION_SEED={}:{index} bot_learn profile-position {} {} 1{horizon}",
            search.seed,
            path.display(),
            search.nodes
        )
    } else {
        format!(
            "VIZIER_OMNISCIENT=1 bot_learn profile-position {} {} 1{horizon}",
            path.display(),
            search.nodes
        )
    };
    let line = format!(
        "{name} turn {} {:?}/{:?} actor {} board {} stack {} nodes {} depth {} {:.2}s | {replay}",
        view.turn.ordinal,
        view.turn.phase,
        view.turn.step,
        actor.0,
        view.battlefield.len(),
        view.stack.len(),
        search.nodes,
        search.depth,
        search.took.as_secs_f64()
    );
    let mut listing = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join("index.txt"));
    if let Ok(listing) = listing.as_mut() {
        use std::io::Write as _;
        let _ = writeln!(listing, "{line}");
    }
}

/// Writes the position a decision failed at, when `VIZIER_LEARN_FAULTS`
/// names a directory: a view or a search that refuses a position leaves no
/// engine fault behind, and the state before the decision is what
/// reproduces it. The index line carries the error and the command that
/// replays the decision in the game's own sampled world.
pub fn write_failed_decision(
    engine: &vizier_magic::MagicEngine,
    (game, seed, index): (&str, u64, u64),
    error: &str,
) {
    let Some(directory) = std::env::var_os("VIZIER_LEARN_FAULTS") else {
        return;
    };
    let directory = std::path::Path::new(&directory);
    if std::fs::create_dir_all(directory).is_err() {
        return;
    }
    // A checkpoint keeps a suspended decision -- a payment, a choice in an
    // announcement -- which a state snapshot drops.
    let path = directory.join(format!("{game}-{index}.checkpoint.pb"));
    let Ok(bytes) = vizier_magic_wire::encode_compacted_checkpoint_bytes(engine) else {
        return;
    };
    if std::fs::write(&path, bytes).is_err() {
        return;
    }
    let actor = engine.semantic_actor();
    let view = engine.project(actor);
    let line = format!(
        "{game}-{index} turn {} {:?}/{:?} actor {} | {error} | \
         VIZIER_POSITION_VIEW=1 VIZIER_POSITION_SEED={seed}:{index} \
         bot_learn profile-position {} 3000 1 decisions",
        view.turn.ordinal,
        view.turn.phase,
        view.turn.step,
        actor.0,
        path.display()
    );
    if let Ok(mut listing) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join("failed.txt"))
    {
        use std::io::Write as _;
        let _ = writeln!(listing, "{line}");
    }
}
