use std::hint::black_box;
use std::time::{Duration, Instant};

use serde::Serialize;
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};

use super::stats::{DurationSummary, summarize};
use super::{PerformanceConfig, PerformanceError, sha256_hex};
use crate::state::{CardLikeRepresentation, ObjectRole, PhaseKind, StepKind, ZoneKind};
use crate::{
    CardPack, CommandOrigin, ExecutionMode, MagicCommand, MagicCommandMeta, MagicEngine,
    MagicOutcome, ManaAbilityActivation, ManaPaymentChoice, Target,
};

const CARDPACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/vertical-slice.vzc"
));
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
#[cfg(feature = "allocation-profiling")]
const ALLOCATION_LIFECYCLE_REPETITIONS: usize = 10;

#[derive(Debug, Serialize)]
pub struct OrdinaryTwoPlayerReport {
    cardpack_bytes: usize,
    cardpack_sha256: String,
    deck_cards: usize,
    live_objects: usize,
    live_effects: usize,
    commands: u64,
    submissions: usize,
    events: usize,
    transition: DurationSummary,
    legal_action_query: DurationSummary,
    replay: DurationSummary,
    replay_events_per_second_at_p50: f64,
    long_replay_events: usize,
    long_replay: DurationSummary,
    long_replay_events_per_second_at_p50: f64,
    incremental_hash_replay: DurationSummary,
    incremental_hash_events_per_second_at_p50: f64,
    reducer_only_replay: DurationSummary,
    reducer_only_events_per_second_at_p50: f64,
    slowest_transitions: Vec<TransitionTiming>,
    counters: crate::state::profile::TransitionCounts,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
pub struct OrdinaryTwoPlayerAllocationReport {
    lifecycle_repetitions: usize,
    live_objects: usize,
    live_effects: usize,
    commands: u64,
    allocation: super::allocation::AllocationReport,
}

impl OrdinaryTwoPlayerReport {
    pub(super) fn validate_budgets(&self) -> Result<(), PerformanceError> {
        const MILLISECOND_NS: u128 = 1_000_000;
        if self.transition.p95_ns > 5 * MILLISECOND_NS {
            return Err(workload_error(format!(
                "O2 reducer p95 {} ns exceeds 5 ms",
                self.transition.p95_ns
            )));
        }
        if self.transition.p99_ns > 20 * MILLISECOND_NS {
            return Err(workload_error(format!(
                "O2 reducer p99 {} ns exceeds 20 ms",
                self.transition.p99_ns
            )));
        }
        if self.legal_action_query.p95_ns > 10 * MILLISECOND_NS {
            return Err(workload_error(format!(
                "O2 legal-action query p95 {} ns exceeds 10 ms",
                self.legal_action_query.p95_ns
            )));
        }
        if self.long_replay_events_per_second_at_p50 < 10_000.0 {
            return Err(workload_error(format!(
                "O2 long-replay throughput {:.0} events/s is below 10,000 events/s",
                self.long_replay_events_per_second_at_p50
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct TransitionTiming {
    label: String,
    nanoseconds: u128,
}

pub(super) fn run(config: &PerformanceConfig) -> Result<OrdinaryTwoPlayerReport, PerformanceError> {
    let reference_pack = load_pack()?;
    let mut checked = build_engine(&reference_pack)?;
    let _ = play_transcript(&mut checked)?;

    crate::state::profile::begin_transition_counts();
    let production_pack = load_pack()?;
    let mut production = build_engine(&production_pack)?;
    production.set_execution_mode(ExecutionMode::Production);
    let mut driver = play_transcript(&mut production)?;

    verify_equivalence(&checked, &production)?;
    let initial = production.initial_state().clone();
    let events = production
        .batches()
        .iter()
        .map(|batch| batch.events.len())
        .sum::<usize>();
    let replay_samples = replay_samples(&initial, &production, config.replay_samples)?;
    let query_samples = query_samples(&production, config.query_samples);
    let record = production.state().serialization_record();
    let live_effects = record.effects().len();
    let counters = crate::state::profile::finish_transition_counts();
    if super::diagnostic_counts_enabled() && counters.programs_verified_at_load == 0 {
        return Err(workload_error("cardpack load did not verify any programs"));
    }
    if super::diagnostic_counts_enabled() && counters.programs_verified_during_evaluation != 0 {
        return Err(workload_error(
            "production dispatch repeated program verification",
        ));
    }

    let transition = summarize(driver.timings.iter().map(|timing| timing.elapsed).collect());
    let replay = summarize(replay_samples);
    let replay_event_count = u32::try_from(events)
        .map_err(|_| workload_error("O2 replay event count does not fit u32"))?;
    let replay_p50_ns = u64::try_from(replay.p50_ns)
        .map_err(|_| workload_error("O2 replay p50 does not fit u64 nanoseconds"))?;
    let replay_events_per_second_at_p50 =
        f64::from(replay_event_count) / Duration::from_nanos(replay_p50_ns).as_secs_f64();
    let long_replay_workload =
        super::replay::build(production.state(), P1, super::replay::LONG_REPLAY_EVENTS)?;
    let long_replay = summarize(super::replay::samples(
        &long_replay_workload,
        config.replay_samples,
    )?);
    let long_replay_events_per_second_at_p50 =
        super::replay::events_per_second(super::replay::LONG_REPLAY_EVENTS, long_replay.p50_ns)?;
    let incremental_hash_replay = summarize(super::replay::incremental_samples(
        &long_replay_workload,
        config.replay_samples,
    )?);
    let incremental_hash_events_per_second_at_p50 = super::replay::events_per_second(
        super::replay::LONG_REPLAY_EVENTS,
        incremental_hash_replay.p50_ns,
    )?;
    let reducer_only_replay = summarize(super::replay::reducer_only_samples(
        &long_replay_workload,
        config.replay_samples,
    )?);
    let reducer_only_events_per_second_at_p50 = super::replay::events_per_second(
        super::replay::LONG_REPLAY_EVENTS,
        reducer_only_replay.p50_ns,
    )?;
    driver
        .timings
        .sort_unstable_by_key(|timing| std::cmp::Reverse(timing.elapsed));
    let slowest_transitions = driver
        .timings
        .into_iter()
        .take(5)
        .map(|timing| TransitionTiming {
            label: timing.label,
            nanoseconds: timing.elapsed.as_nanos(),
        })
        .collect();

    Ok(OrdinaryTwoPlayerReport {
        cardpack_bytes: CARDPACK.len(),
        cardpack_sha256: sha256_hex(CARDPACK),
        deck_cards: 120,
        live_objects: production.state().objects().len(),
        live_effects,
        commands: driver.next_command - 1,
        submissions: transition.samples,
        events,
        transition,
        legal_action_query: summarize(query_samples),
        replay,
        replay_events_per_second_at_p50,
        long_replay_events: super::replay::LONG_REPLAY_EVENTS,
        long_replay,
        long_replay_events_per_second_at_p50,
        incremental_hash_replay,
        incremental_hash_events_per_second_at_p50,
        reducer_only_replay,
        reducer_only_events_per_second_at_p50,
        slowest_transitions,
        counters,
    })
}

#[cfg(feature = "allocation-profiling")]
pub(super) fn measure_allocations(
    enforce_budgets: bool,
) -> Result<OrdinaryTwoPlayerAllocationReport, PerformanceError> {
    let pack = load_pack()?;
    let window = super::allocation::AllocationWindow::begin()
        .map_err(|error| workload_error(format!("O2 allocation window: {error}")))?;
    for _ in 1..ALLOCATION_LIFECYCLE_REPETITIONS {
        let mut engine = build_engine(&pack)?;
        engine.set_execution_mode(ExecutionMode::Production);
        let mut driver = Driver::unmeasured();
        drive_transcript(&mut engine, &mut driver)?;
    }
    let mut engine = build_engine(&pack)?;
    engine.set_execution_mode(ExecutionMode::Production);
    let mut driver = Driver::unmeasured();
    drive_transcript(&mut engine, &mut driver)?;
    let live_objects = engine.state().objects().len();
    let live_effects = engine.state().effects().len();
    let commands = driver.next_command - 1;
    drop(driver);
    let retained = window.checkpoint();
    drop(engine);
    let teardown = window.finish();
    let allocation = super::allocation::AllocationReport::from_checkpoints(retained, teardown);
    if allocation.teardown_residue_bytes() != 0 || allocation.preexisting_bytes_released() != 0 {
        return Err(workload_error(format!(
            "O2 allocation window is unbalanced: {allocation:?}"
        )));
    }
    if enforce_budgets && allocation.peak_live_bytes() > 4 * 1024 * 1024 {
        return Err(workload_error(format!(
            "O2 match-owned peak {} bytes exceeds 4 MiB",
            allocation.peak_live_bytes()
        )));
    }
    Ok(OrdinaryTwoPlayerAllocationReport {
        lifecycle_repetitions: ALLOCATION_LIFECYCLE_REPETITIONS,
        live_objects,
        live_effects,
        commands,
        allocation,
    })
}

fn load_pack() -> Result<CardPack, PerformanceError> {
    CardPack::from_artifact(CARDPACK)
        .map_err(|error| workload_error(format!("O2 cardpack: {error}")))
}

fn build_engine(pack: &CardPack) -> Result<MagicEngine, PerformanceError> {
    let red = patterned_deck(MOUNTAIN, BOLT);
    let green = patterned_deck(FOREST, BEARS);
    let compile = |deck: &[&str]| {
        deck.iter()
            .map(|oracle| {
                pack.id_for_oracle(oracle)
                    .ok_or_else(|| workload_error(format!("missing O2 definition {oracle}")))
            })
            .collect::<Result<Vec<_>, _>>()
    };
    MagicEngine::new_with_opening_hands(
        MatchId(*b"runtime-perf-o2-"),
        [1; 32],
        pack.clone(),
        [(P1, compile(&red)?), (P2, compile(&green)?)],
        7,
    )
    .map_err(|error| workload_error(format!("O2 setup: {error}")))
}

fn patterned_deck(land: &'static str, spell: &'static str) -> Vec<&'static str> {
    (0..60)
        .map(|index| if index % 3 == 0 { land } else { spell })
        .collect()
}

fn play_transcript(engine: &mut MagicEngine) -> Result<Driver, PerformanceError> {
    let mut driver = Driver::new();
    drive_transcript(engine, &mut driver)?;
    Ok(driver)
}

fn drive_transcript(engine: &mut MagicEngine, driver: &mut Driver) -> Result<(), PerformanceError> {
    play_land(engine, driver, P1, MOUNTAIN)?;
    driver.finish_turn(engine)?;
    driver.enter_main(engine)?;
    play_land(engine, driver, P2, FOREST)?;
    driver.finish_turn(engine)?;
    driver.enter_main(engine)?;
    play_land(engine, driver, P1, MOUNTAIN)?;
    driver.finish_turn(engine)?;
    driver.enter_main(engine)?;
    play_land(engine, driver, P2, FOREST)?;
    let bear = cast_bear(engine, driver, P2)?;
    driver.finish_turn(engine)?;
    driver.enter_main(engine)?;

    let mountain = object_in(engine, None, ZoneKind::Battlefield, MOUNTAIN, Some(P1))?;
    driver.commit(
        engine,
        P1,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: mountain,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    )?;
    let bolt = object_in(engine, Some(P1), ZoneKind::Hand, BOLT, None)?;
    driver.cast(engine, P1, bolt, Some(Target::Object(bear)))?;
    driver.pass_window(engine)?;
    Ok(())
}

fn play_land(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
    oracle: &str,
) -> Result<(), PerformanceError> {
    let land = object_in(engine, Some(player), ZoneKind::Hand, oracle, None)?;
    driver.commit(engine, player, MagicCommand::PlayLand { object: land })
}

fn cast_bear(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
) -> Result<ObjectId, PerformanceError> {
    let forests = objects_matching(engine, None, ZoneKind::Battlefield, FOREST)
        .into_iter()
        .filter(|object| {
            matches!(
                &engine.state().objects().get(*object).expect("live object").role,
                ObjectRole::Permanent(permanent)
                    if permanent.base_controller == player && !permanent.tapped
            )
        })
        .take(2)
        .collect::<Vec<_>>();
    if forests.len() != 2 {
        return Err(workload_error("O2 expected two untapped Forests"));
    }
    for forest in forests {
        driver.commit(
            engine,
            player,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: forest,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        )?;
    }
    let bear = object_in(engine, Some(player), ZoneKind::Hand, BEARS, None)?;
    driver.cast(engine, player, bear, None)?;
    driver.pass_window(engine)?;
    object_in(engine, None, ZoneKind::Battlefield, BEARS, Some(player))
}

fn object_in(
    engine: &MagicEngine,
    player: Option<PlayerId>,
    zone: ZoneKind,
    oracle: &str,
    controller: Option<PlayerId>,
) -> Result<ObjectId, PerformanceError> {
    objects_matching(engine, player, zone, oracle)
        .into_iter()
        .find(|object| {
            controller.is_none_or(|controller| {
                matches!(
                    &engine.state().objects().get(*object).expect("live object").role,
                    ObjectRole::Permanent(permanent)
                        if permanent.base_controller == controller
                )
            })
        })
        .ok_or_else(|| workload_error(format!("O2 object {oracle} in {zone:?}")))
}

fn objects_matching(
    engine: &MagicEngine,
    player: Option<PlayerId>,
    zone: ZoneKind,
    oracle: &str,
) -> Vec<ObjectId> {
    let Some(definition) = engine.card_pack().id_for_oracle(oracle) else {
        return Vec::new();
    };
    let region = region_for(engine, player, zone);
    engine
        .state()
        .objects()
        .iter()
        .filter_map(|(id, object)| {
            (Some(object.location.region) == region
                && object
                    .representation
                    .card_like()
                    .and_then(CardLikeRepresentation::card_definition)
                    == Some(definition))
            .then_some(id)
        })
        .collect()
}

fn region_for(
    engine: &MagicEngine,
    player: Option<PlayerId>,
    zone: ZoneKind,
) -> Option<crate::state::RegionId> {
    let game = engine.state().root_instance();
    match (zone, player) {
        (ZoneKind::Hand, Some(player)) => game.players.get(&player).map(|value| value.regions.hand),
        (ZoneKind::Library, Some(player)) => {
            game.players.get(&player).map(|value| value.regions.library)
        }
        (ZoneKind::Graveyard, Some(player)) => game
            .players
            .get(&player)
            .map(|value| value.regions.graveyard),
        (_, None) => game
            .regions
            .iter()
            .find_map(|(id, region)| (region.kind == zone).then_some(id)),
        _ => None,
    }
}

fn verify_equivalence(
    checked: &MagicEngine,
    production: &MagicEngine,
) -> Result<(), PerformanceError> {
    if checked.state() != production.state()
        || checked.batches() != production.batches()
        || checked.project(P1) != production.project(P1)
        || checked.project(P2) != production.project(P2)
        || checked.state().canonical_hash() != production.state().canonical_hash()
    {
        return Err(workload_error(
            "O2 checked and production execution diverged",
        ));
    }
    Ok(())
}

fn replay_samples(
    initial: &crate::state::MagicState,
    engine: &MagicEngine,
    count: usize,
) -> Result<Vec<Duration>, PerformanceError> {
    (0..count)
        .map(|_| {
            let replay_initial = initial.clone();
            let started = Instant::now();
            let replayed = MagicEngine::production_replay(replay_initial, engine.batches())
                .map_err(|error| workload_error(format!("O2 replay: {error}")))?;
            let elapsed = started.elapsed();
            if &replayed != engine.state() {
                return Err(workload_error("O2 replay state diverged"));
            }
            Ok(elapsed)
        })
        .collect()
}

fn query_samples(engine: &MagicEngine, count: usize) -> Vec<Duration> {
    (0..count)
        .map(|_| {
            let started = Instant::now();
            black_box(engine.project(P1));
            started.elapsed()
        })
        .collect()
}

fn workload_error(error: impl Into<String>) -> PerformanceError {
    PerformanceError::Workload(error.into())
}

struct Driver {
    next_command: u64,
    timings: Vec<TimedTransition>,
    #[cfg(feature = "allocation-profiling")]
    record_timings: bool,
}

struct TimedTransition {
    label: String,
    elapsed: Duration,
}

impl Driver {
    const fn new() -> Self {
        Self {
            next_command: 1,
            timings: Vec::new(),
            #[cfg(feature = "allocation-profiling")]
            record_timings: true,
        }
    }

    #[cfg(feature = "allocation-profiling")]
    const fn unmeasured() -> Self {
        Self {
            next_command: 1,
            timings: Vec::new(),
            record_timings: false,
        }
    }

    fn commit(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        command: MagicCommand,
    ) -> Result<(), PerformanceError> {
        let outcome = self.submit(engine, player, command);
        if !matches!(outcome, MagicOutcome::Committed(_)) {
            return Err(workload_error(format!("O2 command failed: {outcome:?}")));
        }
        self.next_command += 1;
        Ok(())
    }

    fn cast(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        object: ObjectId,
        target: Option<Target>,
    ) -> Result<(), PerformanceError> {
        let outcome = self.submit(engine, player, MagicCommand::CastSpell { object });
        let outcome = if let Some(target) = target {
            let MagicOutcome::Suspended(decision) = outcome else {
                return Err(workload_error(format!("O2 target decision: {outcome:?}")));
            };
            let choice = decision
                .choose_single(target)
                .ok_or_else(|| workload_error("O2 target choice was rejected"))?;
            self.submit(engine, player, choice)
        } else {
            outcome
        };
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            return Err(workload_error(format!("O2 payment decision: {outcome:?}")));
        };
        self.commit(
            engine,
            payment.authority,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay {
                    sacrifices: Vec::new(),
                },
            },
        )
    }

    fn pass_window(&mut self, engine: &mut MagicEngine) -> Result<(), PerformanceError> {
        for _ in 0..2 {
            let holder = engine
                .project(P1)
                .priority
                .holder
                .ok_or_else(|| workload_error("O2 priority window is unavailable"))?;
            self.commit(engine, holder, MagicCommand::PassPriority)?;
        }
        Ok(())
    }

    fn enter_main(&mut self, engine: &mut MagicEngine) -> Result<(), PerformanceError> {
        loop {
            let view = engine.project(P1);
            if view.turn.phase == PhaseKind::PrecombatMain && view.turn.step.is_none() {
                return Ok(());
            }
            self.pass_window(engine)?;
        }
    }

    fn finish_turn(&mut self, engine: &mut MagicEngine) -> Result<(), PerformanceError> {
        let active = engine
            .project(P1)
            .turn
            .active_player
            .ok_or_else(|| workload_error("O2 active player is unavailable"))?;
        while engine.project(P1).turn.active_player == Some(active) {
            let view = engine.project(P1);
            if view.priority.holder.is_some() {
                self.pass_window(engine)?;
            } else {
                match view.turn.step {
                    Some(StepKind::DeclareAttackers) => self.commit(
                        engine,
                        active,
                        MagicCommand::DeclareAttackers {
                            attacker_defenders: Vec::new(),
                            attackers: Vec::new(),
                            defender: next_player(engine, active)?,
                            bands: Vec::new(),
                        },
                    )?,
                    Some(StepKind::DeclareBlockers) => self.commit(
                        engine,
                        next_player(engine, active)?,
                        MagicCommand::DeclareBlockers { blocks: Vec::new() },
                    )?,
                    step => {
                        return Err(workload_error(format!(
                            "O2 unavailable priority at {step:?}"
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    fn submit(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        command: MagicCommand,
    ) -> MagicOutcome {
        #[cfg(not(feature = "allocation-profiling"))]
        let label = format!("{command:?}");
        #[cfg(not(feature = "allocation-profiling"))]
        let started = Instant::now();
        #[cfg(feature = "allocation-profiling")]
        let label = self.record_timings.then(|| format!("{command:?}"));
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(self.next_command),
            actor: ActorId(100 + u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        #[cfg(feature = "allocation-profiling")]
        let started = self.record_timings.then(Instant::now);
        let outcome = engine.submit(meta, command);
        #[cfg(not(feature = "allocation-profiling"))]
        self.timings.push(TimedTransition {
            label,
            elapsed: started.elapsed(),
        });
        #[cfg(feature = "allocation-profiling")]
        if let (Some(label), Some(started)) = (label, started) {
            self.timings.push(TimedTransition {
                label,
                elapsed: started.elapsed(),
            });
        }
        outcome
    }
}

fn next_player(engine: &MagicEngine, player: PlayerId) -> Result<PlayerId, PerformanceError> {
    let ring = &engine.state().root_instance().player_ring;
    let index = ring
        .iter()
        .position(|candidate| *candidate == player)
        .ok_or_else(|| workload_error("O2 player missing from turn ring"))?;
    Ok(ring[(index + 1) % ring.len()])
}
