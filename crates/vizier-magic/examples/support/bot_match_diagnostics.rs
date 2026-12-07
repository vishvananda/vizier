//! Cold diagnostic output from the bot's permitted input and sampled worlds.
//! This module never receives the authoritative engine or a trusted checkpoint.

use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;

#[path = "bot_match_trace.rs"]
mod trace;
pub(super) use trace::search_with_trace;

use vizier_core::Hash256;
use vizier_magic::bot_search::{
    BeliefSearchReport, PrototypePolicyPosition, SearchLimits, SearchPosition,
};
use vizier_magic::{
    SimulationAction, SimulationDecklist, SimulationHypothesis, SimulationObservation,
};

const MAX_RECORD_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct Capture {
    directory: PathBuf,
}

pub(super) struct AcceptedAction {
    pub decision: u64,
    pub action: SimulationAction,
}

pub(super) struct Decision<'a> {
    pub index: u64,
    pub visits: u8,
    pub observation: &'a SimulationObservation,
    pub decks: &'a [SimulationDecklist],
    pub hypotheses: &'a [SimulationHypothesis],
    pub seed: [u8; 32],
    pub worlds: &'a [PrototypePolicyPosition],
    pub limits: SearchLimits,
    pub report: &'a BeliefSearchReport<SimulationAction>,
    pub traces: &'a [trace::WorldTrace],
    pub previous_accepted: Option<&'a AcceptedAction>,
}

impl Capture {
    pub(super) fn from_env(
        pack: &[u8],
        config: &super::Config,
        pack_hash: Hash256,
    ) -> Result<Option<Self>, Box<dyn Error>> {
        let Some(directory) = std::env::var_os("VIZIER_BOT_CAPTURE_DIR") else {
            return Ok(None);
        };
        let capture = Self::create(PathBuf::from(directory))?;
        let mut artifact = capture.file("cardpack.vzc")?;
        artifact.write_all(pack)?;
        artifact.flush()?;
        let mut manifest = capture.file("manifest.txt")?;
        writeln!(manifest, "format=vizier-bot-match-diagnostic-text-v1")?;
        writeln!(
            manifest,
            "executable={}",
            std::env::current_exe()?.display()
        )?;
        writeln!(manifest, "cardpack_hash={pack_hash:?}")?;
        writeln!(manifest, "schema={}", SimulationObservation::SCHEMA_VERSION)?;
        writeln!(manifest, "profile={:?} policy=prototype-v6", config.profile)?;
        writeln!(
            manifest,
            "setup=production-shuffled setup_seed=[{};32] setup_match_id=[{};16] opening_hand={}",
            super::SETUP_SEED_BYTE,
            super::SETUP_MATCH_BYTE,
            super::OPENING_HAND
        )?;
        writeln!(
            manifest,
            "moves={} depth={} samples={} nodes_per_world={} work_per_world={}",
            config.moves, config.depth, config.samples, config.nodes, config.rules_work
        )?;
        writeln!(manifest, "capture=decision221_unscored_and_second_visits")?;
        writeln!(manifest, "max_record_bytes={MAX_RECORD_BYTES}")?;
        writeln!(
            manifest,
            "Text is diagnostic output, not a checkpoint, wire contract or executable replay.\n\
             Observations contain recipient-permitted facts. Hypotheses contain bot-generated\n\
             assumptions, including assumed hidden cards/order, never the live private order.\n\
             Previous actions use the previous observation's handle namespace.\n\
             Report stats are summed across worlds. Diagnostic timings include trace overhead.\n\
             Per-world counters measure SearchPosition fork calls, including forced work inside\n\
             each returned transition. They do not expose individual forced production steps\n\
             or the generic search runner's node-budget stop reason."
        )?;
        manifest.flush()?;
        Ok(Some(capture))
    }

    fn create(directory: PathBuf) -> io::Result<Self> {
        // Atomic absence check: never reuse an existing directory or create its
        // parent implicitly. An existing symlink also makes create_dir fail.
        fs::create_dir(&directory)?;
        Ok(Self { directory })
    }

    fn file(&self, name: &str) -> io::Result<BoundedWriter<BufWriter<File>>> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.directory.join(name))?;
        Ok(BoundedWriter {
            inner: BufWriter::new(file),
            remaining: MAX_RECORD_BYTES,
        })
    }

    pub(super) fn record(&self, decision: &Decision<'_>) -> Result<(), Box<dyn Error>> {
        if !selected(
            decision.index,
            decision.report.completed_depth,
            decision.visits,
        ) {
            return Ok(());
        }
        if decision.worlds.len() != decision.hypotheses.len()
            || decision.worlds.len() != decision.traces.len()
        {
            return Err(io::Error::other("diagnostic world/hypothesis count mismatch").into());
        }
        let mut output = self.file(&format!("decision-{:06}.txt", decision.index))?;
        writeln!(
            output,
            "decision={} visits={} seed={:?}",
            decision.index, decision.visits, decision.seed
        )?;
        writeln!(output, "limits={:#?}", decision.limits)?;
        if let Some(previous) = decision.previous_accepted {
            writeln!(
                output,
                "previous_accepted_decision={} previous_namespace_action={:#?}",
                previous.decision, previous.action
            )?;
        } else {
            writeln!(output, "previous_accepted=None")?;
        }
        writeln!(output, "declared_inventory={:#?}", decision.decks)?;
        writeln!(output, "permitted_observation={:#?}", decision.observation)?;
        writeln!(
            output,
            "ordered_payment_prefix={:#?}",
            decision
                .observation
                .payment
                .as_ref()
                .map(|payment| &payment.selected)
        )?;
        for player in &decision.observation.players {
            writeln!(
                output,
                "player={:?} recipient_known_mana_order={:?}",
                player.id, player.known_mana_order
            )?;
        }
        write_report(&mut output, decision.report)?;
        for ((world, hypothesis), trace) in decision
            .worlds
            .iter()
            .zip(decision.hypotheses)
            .zip(decision.traces)
        {
            writeln!(output, "assumed_hypothesis={hypothesis:#?}")?;
            write_world(&mut output, world, decision.limits.actions_per_node)?;
            writeln!(output, "world_fork_trace={trace:#?}")?;
        }
        output.flush()?;
        Ok(())
    }
}

const fn selected(index: u64, completed_depth: u16, visits: u8) -> bool {
    index == 221 || completed_depth == 0 || visits == 2
}

fn write_report(
    output: &mut impl Write,
    report: &BeliefSearchReport<SimulationAction>,
) -> io::Result<()> {
    writeln!(
        output,
        "completed_depth={} samples={} interrupted={} truncated_actions={} no_progress={}",
        report.completed_depth,
        report.samples,
        report.interrupted,
        report.truncated_actions,
        report.no_progress
    )?;
    writeln!(output, "reported_action={:#?}", report.action)?;
    writeln!(output, "scored_candidates={:#?}", report.candidates)?;
    writeln!(output, "excluded_actions={:#?}", report.excluded_actions)?;
    writeln!(output, "aggregate_search_stats={:#?}", report.stats)
}

fn write_world(
    output: &mut impl Write,
    world: &PrototypePolicyPosition,
    limit: usize,
) -> Result<(), Box<dyn Error>> {
    let position = world.position();
    let full = position.legal_actions(limit)?;
    let policy = world.legal_actions(limit)?;
    writeln!(output, "action_prefix_limit={limit}")?;
    writeln!(
        output,
        "horizon_completion={:?}",
        position.horizon_completion()
    )?;
    writeln!(
        output,
        "native_complete={} native_enumeration_complete={} native_actions={:#?}",
        full.complete, full.enumeration_complete, full.actions
    )?;
    writeln!(
        output,
        "policy_complete={} policy_enumeration_complete={} policy_actions={:#?}",
        policy.complete, policy.enumeration_complete, policy.actions
    )?;
    if let Some(payment) = position.basic_payment_options(&full.actions)? {
        writeln!(output, "remaining_requirements={:#?}", payment.remaining)?;
        for (index, group) in payment.groups.iter().enumerate() {
            writeln!(
                output,
                "basic_group={index} fixed_output={:?} actions={:#?}",
                group.output, group.actions
            )?;
        }
    } else {
        writeln!(output, "basic_payment_options=None")?;
    }
    Ok(())
}

struct BoundedWriter<W> {
    inner: W,
    remaining: usize,
}

impl<W: Write> Write for BoundedWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.remaining {
            return Err(io::Error::other("diagnostic record byte limit exceeded"));
        }
        let written = self.inner.write(bytes)?;
        self.remaining -= written;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn fresh_path() -> PathBuf {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        std::env::temp_dir().join(format!(
            "vizier-bot-capture-test-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn capture_refuses_existing_directory_and_missing_parent() {
        let path = fresh_path();
        let capture = Capture::create(path.clone()).unwrap();
        let mut file = capture.file("sentinel").unwrap();
        file.write_all(b"preserved").unwrap();
        file.flush().unwrap();
        assert!(Capture::create(path.clone()).is_err());
        assert!(capture.file("sentinel").is_err());
        assert_eq!(fs::read(path.join("sentinel")).unwrap(), b"preserved");
        fs::remove_dir_all(path).unwrap();
        let parent = fresh_path();
        assert!(Capture::create(parent.join("capture")).is_err());
        assert!(!parent.exists());
    }

    #[test]
    fn capture_caps_records_and_selects_only_requested_decisions() {
        let mut writer = BoundedWriter {
            inner: Vec::new(),
            remaining: 3,
        };
        writer.write_all(b"abc").unwrap();
        assert!(writer.write_all(b"d").is_err());
        assert_eq!(writer.inner, b"abc");
        assert!(selected(221, 3, 1));
        assert!(selected(222, 0, 1));
        assert!(selected(108, 3, 2));
        assert!(!selected(220, 3, 1));
        assert!(!selected(222, 1, 1));
        assert!(!selected(111, 3, 3));
    }
}
