use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::{Duration as WallDuration, Instant};

use serde::Serialize;
use vizier_content_magic::ProgramId;
use vizier_core::{CheckedI64, EventSeq, MatchId, ObjectId, PlayerId, ValidateDomain};

use super::fixture;
use super::stats::{DurationSummary, summarize};
use super::{PerformanceConfig, PerformanceError, workload_error};
use crate::state::{
    AffectedSetPolicy, CauseRef, CharacteristicEffectOperation, CommittedEvent, ContinuousEffect,
    ContinuousLayer, Duration, EffectId, EffectKind, EffectKindId, EffectState, EventProvenance,
    LayerPart, MagicEventKind, ManaRequirement, ObjectReference, ObjectRole, PartAffectedSet,
    PlayerTopology, PowerToughnessLayer, RelationEndpoint, RelationKind, RelationState, RuleTag,
    RulesSource, SOURCE_ATTACHMENT_SELECTOR, SeatId, Timestamp, TopologyDescriptor, TypedValue,
    VisibilityScope, ZoneKind, apply_committed_batch, apply_committed_batch_production,
    derive_characteristics, ensure_event_proposal_resolved, validate_pinned_content,
};
use crate::{CardPack, DefinitionId, ExecutionMode, MagicEngine};

const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAGUE_RATS: &str = "16cf1cf9-6900-406c-a5b4-0e5750f530e0";
const NIGHTMARE: &str = "375932e6-1b3e-48dc-8154-9b664c3add34";
const CRUSADE: &str = "4692740f-be90-459f-8d90-c4ae71771595";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const SAVANNAH_LIONS: &str = "60ba93eb-39e6-4af2-9c66-cd38f72daff2";
const LLANOWAR_ELVES: &str = "68954295-54e3-4303-a6bc-fc4547a4e3a3";
const LIVING_LANDS: &str = "8f0179fe-6d7d-49cc-ab06-d3b402c6fc8d";
const MOUNTAIN: &str = super::p32::MOUNTAIN;
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

const PLAYERS: [PlayerId; 4] = [PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
const MANA_SOURCES: usize = 32;
const EFFECTS: usize = 96;
const EFFECT_TARGETS: usize = 24;
const ATTACHMENTS: usize = EFFECTS / 4;
const STATIC_SOURCES: usize = 8;
const COUNT_SOURCES: usize = 24;
const SELECTED_SOURCES: usize = 3;
const ADD_POWER_TOUGHNESS: EffectKindId = EffectKindId(5600);

#[derive(Debug, Serialize)]
pub struct CommanderReport {
    #[serde(flatten)]
    live: fixture::LiveArenaCounts,
    mana_sources: usize,
    static_sources: usize,
    count_sources: usize,
    samples: usize,
    payment_query: DurationSummary,
    characteristic_sweep: DurationSummary,
    tap_transaction: DurationSummary,
    replay_events: usize,
    long_replay: DurationSummary,
    replay_events_per_second_at_p50: f64,
    incremental_hash_replay: DurationSummary,
    incremental_hash_events_per_second_at_p50: f64,
    reducer_only_replay: DurationSummary,
    reducer_only_events_per_second_at_p50: f64,
    counters: crate::state::profile::TransitionCounts,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
pub struct CommanderAllocationReport {
    #[serde(flatten)]
    live: fixture::LiveArenaCounts,
    allocation: super::allocation::AllocationReport,
}

struct Fixture {
    engine: MagicEngine,
    subject: ObjectId,
    permanents: Vec<ObjectId>,
}

struct SampleDurations {
    payment: WallDuration,
    characteristics: WallDuration,
    reducer: WallDuration,
}

pub(super) fn run(config: &PerformanceConfig) -> Result<CommanderReport, PerformanceError> {
    let pack = load_pack()?;
    let fixture = build_fixture(&pack)?;
    let base_revision = fixture.engine.state.revision().0;
    let replay_workload = super::replay::build(
        &fixture.engine.state,
        PLAYERS[0],
        super::replay::LONG_REPLAY_EVENTS,
    )?;

    let mut checked = fixture.engine.clone();
    run_sample(&mut checked, fixture.subject, &fixture.permanents, true)?;
    verify_result(&checked, &pack, base_revision)?;
    let mut production = fixture.engine.clone();
    run_sample(&mut production, fixture.subject, &fixture.permanents, false)?;
    verify_result(&production, &pack, base_revision)?;
    if checked.state != production.state {
        return Err(workload_error(
            "C4 checked and production states do not match",
        ));
    }

    crate::state::profile::begin_transition_counts();
    let mut payments = Vec::with_capacity(config.query_samples);
    let mut characteristics = Vec::with_capacity(config.query_samples);
    let mut reducers = Vec::with_capacity(config.query_samples);
    for _ in 0..config.query_samples {
        let mut engine = fixture.engine.clone();
        // The warmed clone shares an immutable memo epoch with the fixture.
        // Reset its shared characteristic index too, so each sample still
        // includes the cold index build and fresh derived facts.
        engine.state.invalidate_characteristic_effect_index();
        crate::state::forget_derived(&engine.state);
        let durations = run_sample(&mut engine, fixture.subject, &fixture.permanents, false)?;
        verify_shape(&engine, base_revision)?;
        payments.push(durations.payment);
        characteristics.push(durations.characteristics);
        reducers.push(durations.reducer);
        black_box(engine);
    }
    let counters = crate::state::profile::finish_transition_counts();
    let long_replay = summarize(super::replay::samples(
        &replay_workload,
        config.replay_samples,
    )?);
    let replay_events_per_second_at_p50 =
        super::replay::events_per_second(super::replay::LONG_REPLAY_EVENTS, long_replay.p50_ns)?;
    let incremental_hash_replay = summarize(super::replay::incremental_samples(
        &replay_workload,
        config.replay_samples,
    )?);
    let incremental_hash_events_per_second_at_p50 = super::replay::events_per_second(
        super::replay::LONG_REPLAY_EVENTS,
        incremental_hash_replay.p50_ns,
    )?;
    let reducer_only_replay = summarize(super::replay::reducer_only_samples(
        &replay_workload,
        config.replay_samples,
    )?);
    let reducer_only_events_per_second_at_p50 = super::replay::events_per_second(
        super::replay::LONG_REPLAY_EVENTS,
        reducer_only_replay.p50_ns,
    )?;
    let samples = config.query_samples;
    if super::diagnostic_counts_enabled()
        && (counters.payment_searches != samples
            || counters.payment_sources != samples * MANA_SOURCES
            || counters.payment_limit_exhaustions != 0
            || counters.characteristic_index_builds != samples
            || counters.characteristic_effects_scanned != samples * EFFECTS
            || counters.characteristic_count_queries < samples * COUNT_SOURCES
            || counters.static_source_index_builds != samples
            || counters.static_source_index_candidates != samples * STATIC_SOURCES
            || counters.proposal_tap_state_queries != samples * SELECTED_SOURCES
            || counters.proposal_index_builds != samples
            || counters.proposal_index_effects_scanned != samples * EFFECTS
            || counters.programs_verified_during_evaluation != 0)
    {
        return Err(workload_error(format!(
            "C4 counters do not describe the workload: {counters:?}"
        )));
    }
    if config.enforce_budgets && replay_events_per_second_at_p50 < 10_000.0 {
        return Err(workload_error(format!(
            "C4 long-replay throughput {replay_events_per_second_at_p50:.0} events/s is below 10,000 events/s"
        )));
    }
    let state = &fixture.engine.state;
    Ok(CommanderReport {
        live: fixture::live_arena_counts(state),
        mana_sources: MANA_SOURCES,
        static_sources: STATIC_SOURCES,
        count_sources: COUNT_SOURCES,
        samples,
        payment_query: summarize(payments),
        characteristic_sweep: summarize(characteristics),
        tap_transaction: summarize(reducers),
        replay_events: super::replay::LONG_REPLAY_EVENTS,
        long_replay,
        replay_events_per_second_at_p50,
        incremental_hash_replay,
        incremental_hash_events_per_second_at_p50,
        reducer_only_replay,
        reducer_only_events_per_second_at_p50,
        counters,
    })
}

#[cfg(feature = "allocation-profiling")]
pub(super) fn measure_allocations(
    enforce_budgets: bool,
) -> Result<CommanderAllocationReport, PerformanceError> {
    let pack = load_pack()?;
    let preflight = build_fixture(&pack)?;
    let mut checked = preflight.engine;
    let base_revision = checked.state.revision().0;
    run_sample(&mut checked, preflight.subject, &preflight.permanents, true)?;
    verify_result(&checked, &pack, base_revision)?;
    drop(checked);

    let window = super::allocation::AllocationWindow::begin()
        .map_err(|error| workload_error(format!("C4 allocation window: {error}")))?;
    let Fixture {
        mut engine,
        subject,
        permanents,
    } = build_fixture(&pack)?;
    let base_revision = engine.state.revision().0;
    run_sample(&mut engine, subject, &permanents, false)?;
    verify_shape(&engine, base_revision)?;
    let live = fixture::live_arena_counts(&engine.state);
    drop(permanents);
    let retained = window.checkpoint();
    drop(engine);
    let teardown = window.finish();
    let allocation = super::allocation::AllocationReport::from_checkpoints(retained, teardown);
    if allocation.teardown_residue_bytes() != 0 || allocation.preexisting_bytes_released() != 0 {
        return Err(workload_error(format!(
            "C4 allocation window is unbalanced: {allocation:?}"
        )));
    }
    if enforce_budgets && allocation.peak_live_bytes() > 12 * 1024 * 1024 {
        return Err(workload_error(format!(
            "C4 match-owned peak {} bytes exceeds 12 MiB",
            allocation.peak_live_bytes()
        )));
    }
    Ok(CommanderAllocationReport { live, allocation })
}

fn load_pack() -> Result<CardPack, PerformanceError> {
    CardPack::supported_playtest().map_err(|error| workload_error(format!("C4 cardpack: {error}")))
}

fn build_fixture(pack: &CardPack) -> Result<Fixture, PerformanceError> {
    let topology = TopologyDescriptor {
        players: PLAYERS
            .into_iter()
            .zip([SeatId(0), SeatId(1), SeatId(2), SeatId(3)])
            .map(|(player, seat)| PlayerTopology {
                seat,
                player,
                starting_life: CheckedI64::new(40),
            })
            .collect(),
        teams: Vec::new(),
        active_player: PLAYERS[0],
        enabled_shared_zones: BTreeSet::from([
            ZoneKind::Battlefield,
            ZoneKind::Exile,
            ZoneKind::Command,
        ]),
    };
    let decks = vec![
        (PLAYERS[0], deck(pack, &[(MOUNTAIN, 32), (BEARS, 8)])?),
        (
            PLAYERS[1],
            deck(pack, &[(SAVANNAH_LIONS, 20), (CRUSADE, 4), (PLAINS, 16)])?,
        ),
        (
            PLAYERS[2],
            deck(pack, &[(SWAMP, 16), (NIGHTMARE, 16), (PLAGUE_RATS, 8)])?,
        ),
        (
            PLAYERS[3],
            deck(
                pack,
                &[(FOREST, 20), (LLANOWAR_ELVES, 16), (LIVING_LANDS, 4)],
            )?,
        ),
    ];
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"runtime-c4------"),
        [64; 32],
        pack.clone(),
        &topology,
        decks,
        40,
    )
    .map_err(|error| workload_error(format!("C4 setup: {error}")))?;
    engine.set_execution_mode(ExecutionMode::Production);
    let (subject, permanents) = move_opening_hands_to_battlefield(&mut engine, pack)?;
    std::sync::Arc::make_mut(&mut engine.characteristic_rules)
        .register_effect_operation(
            ADD_POWER_TOUGHNESS,
            CharacteristicEffectOperation::AddPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            },
        )
        .map_err(|error| workload_error(format!("C4 characteristic rules: {error}")))?;
    add_layered_effects(&mut engine, &permanents, pack)?;
    if engine.state.relations().len() != ATTACHMENTS {
        return Err(workload_error("C4 attachment count is wrong"));
    }
    engine.state.invalidate_characteristic_effect_index();
    engine.state.invalidate_static_contribution_source_index();
    engine.state.invalidate_proposal_effect_index();
    engine
        .state
        .validate()
        .map_err(|error| workload_error(format!("C4 validation: {error}")))?;
    validate_pinned_content(&engine.state, pack)
        .map_err(|error| workload_error(format!("C4 content validation: {error}")))?;
    Ok(Fixture {
        engine,
        subject,
        permanents,
    })
}

fn deck(pack: &CardPack, entries: &[(&str, usize)]) -> Result<Vec<DefinitionId>, PerformanceError> {
    entries
        .iter()
        .flat_map(|(oracle, count)| std::iter::repeat_n(*oracle, *count))
        .map(|oracle| {
            pack.id_for_oracle(oracle)
                .ok_or_else(|| workload_error(format!("C4 definition {oracle} is missing")))
        })
        .collect()
}

fn move_opening_hands_to_battlefield(
    engine: &mut MagicEngine,
    pack: &CardPack,
) -> Result<(ObjectId, Vec<ObjectId>), PerformanceError> {
    let bears = pack
        .id_for_oracle(BEARS)
        .ok_or_else(|| workload_error("C4 Bears definition is missing"))?;
    let game = engine.state.root_game;
    let battlefield = engine
        .state
        .instances
        .get(game)
        .expect("C4 root game")
        .regions
        .iter()
        .find_map(|(id, region)| (region.kind == ZoneKind::Battlefield).then_some(id))
        .expect("C4 battlefield");
    let mut subject = None;
    let mut permanents = Vec::new();
    for player in PLAYERS {
        let hand = engine
            .state
            .instances
            .get(game)
            .and_then(|instance| instance.players.get(&player))
            .expect("C4 player")
            .regions
            .hand;
        let objects = engine
            .state
            .instances
            .get(game)
            .and_then(|instance| instance.regions.get(hand))
            .expect("C4 hand")
            .loose_objects
            .to_vec();
        let mut moving = Vec::new();
        for object in objects {
            let definition = engine
                .state
                .objects()
                .get(object)
                .and_then(|object| object.representation.card_like())
                .and_then(crate::state::CardLikeRepresentation::card_definition);
            if player == PLAYERS[0] && definition == Some(bears) && subject.is_none() {
                subject = Some(object);
            } else {
                moving.push(object);
            }
        }
        engine
            .state
            .instances
            .get_mut(game)
            .and_then(|instance| instance.regions.get_mut(hand))
            .expect("C4 hand")
            .loose_objects
            .retain(|object| !moving.contains(object));
        engine
            .state
            .instances
            .get_mut(game)
            .and_then(|instance| instance.regions.get_mut(battlefield))
            .expect("C4 battlefield")
            .loose_objects
            .extend(moving.iter().copied());
        for object in &moving {
            let state = engine
                .state
                .objects_mut()
                .get_mut(*object)
                .expect("C4 object");
            state.location.region = battlefield;
            state.role = ObjectRole::Permanent(fixture::permanent(player, false));
        }
        permanents.extend(moving);
    }
    Ok((
        subject.ok_or_else(|| workload_error("C4 payment subject is missing"))?,
        permanents,
    ))
}

fn add_layered_effects(
    engine: &mut MagicEngine,
    permanents: &[ObjectId],
    pack: &CardPack,
) -> Result<(), PerformanceError> {
    let creatures = permanents
        .iter()
        .copied()
        .filter(|object| {
            engine
                .state
                .objects()
                .get(*object)
                .and_then(|object| object.representation.card_like())
                .and_then(crate::state::CardLikeRepresentation::card_definition)
                .is_some_and(|definition| pack.is_creature(definition))
        })
        .collect::<Vec<_>>();
    if creatures.len() < EFFECT_TARGETS {
        return Err(workload_error("C4 creature targets are missing"));
    }
    let game = engine.state.root_game;
    let mut effect_ids = Vec::<EffectId>::with_capacity(EFFECTS);
    for index in 0..EFFECTS {
        let target = creatures[index % EFFECT_TARGETS];
        let source = permanents[(index + 40) % permanents.len()];
        let affected = match index % 4 {
            0 => AffectedSetPolicy::Locked(vec![ObjectReference::Live(target)]),
            1 => AffectedSetPolicy::LockedSpellToPermanent(vec![ObjectReference::Live(target)]),
            2 => AffectedSetPolicy::PerPart(vec![PartAffectedSet {
                part: 0,
                objects: vec![ObjectReference::Live(target)],
            }]),
            3 => {
                engine
                    .state
                    .relations_mut()
                    .insert_with(|id| RelationState {
                        id,
                        game,
                        kind: RelationKind::Attachment,
                        from: RelationEndpoint::Object(source),
                        to: RelationEndpoint::Object(target),
                        source: RulesSource::Rule(RuleTag(5600)),
                        created_at: Timestamp(1),
                        duration: Duration::Permanent,
                    })
                    .map_err(|error| workload_error(format!("C4 relation: {error}")))?;
                AffectedSetPolicy::Dynamic(SOURCE_ATTACHMENT_SELECTOR)
            }
            _ => unreachable!(),
        };
        let created_at = Timestamp(
            u64::try_from(index + 2).expect("C4 effect timestamps fit the timestamp domain"),
        );
        let depends_on = index
            .checked_sub(EFFECT_TARGETS)
            .map(|previous| vec![effect_ids[previous]])
            .unwrap_or_default();
        let id = engine
            .state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: if matches!(affected, AffectedSetPolicy::Dynamic(_)) {
                    RulesSource::Object(ObjectReference::Live(source))
                } else {
                    RulesSource::Rule(RuleTag(5600))
                },
                controller: Some(PLAYERS[0]),
                created_at,
                duration: Duration::Permanent,
                // A rule made these effects, and no card of the match has to
                // hold a program for them.
                program: ProgramId::from_index(u32::MAX),
                kind: EffectKind::Continuous(ContinuousEffect {
                    affected,
                    duration_conditions: Vec::new(),
                    parts: vec![LayerPart {
                        layer: ContinuousLayer::PowerToughness(PowerToughnessLayer::Modify),
                        operation: ADD_POWER_TOUGHNESS,
                        capture_range: 0..3,
                        timestamp: created_at,
                        depends_on,
                        reads: Vec::new(),
                        writes: Vec::new(),
                    }],
                }),
                captured: vec![
                    TypedValue::Object(ObjectReference::Live(target)),
                    TypedValue::Integer(CheckedI64::new(1)),
                    TypedValue::Integer(CheckedI64::new(1)),
                ],
            })
            .map_err(|error| workload_error(format!("C4 effect: {error}")))?;
        effect_ids.push(id);
    }
    Ok(())
}

fn run_sample(
    engine: &mut MagicEngine,
    subject: ObjectId,
    permanents: &[ObjectId],
    checked: bool,
) -> Result<SampleDurations, PerformanceError> {
    let payment_started = Instant::now();
    let plan = engine
        .profiling_auto_pay_plan(
            PLAYERS[0],
            subject,
            &[ManaRequirement::Generic(CheckedI64::new(3))],
            &[],
        )
        .ok_or_else(|| workload_error("C4 payment plan is missing"))?;
    let payment = payment_started.elapsed();
    if plan.len() != SELECTED_SOURCES {
        return Err(workload_error("C4 payment selected the wrong source count"));
    }

    let characteristics_started = Instant::now();
    let checksum = permanents.iter().try_fold(0_i64, |total, object| {
        let current = derive_characteristics(
            &engine.state,
            engine.card_pack().catalog(),
            &engine.characteristic_rules,
            *object,
        )
        .map_err(|error| workload_error(format!("C4 derivation: {error}")))?;
        let value =
            current.power.map_or(0, CheckedI64::get) + current.toughness.map_or(0, CheckedI64::get);
        total
            .checked_add(value)
            .ok_or_else(|| workload_error("C4 characteristic checksum overflow"))
    })?;
    black_box(checksum);
    let characteristics = characteristics_started.elapsed();

    let reducer_started = Instant::now();
    commit_taps(engine, &plan, checked)?;
    let reducer = reducer_started.elapsed();
    Ok(SampleDurations {
        payment,
        characteristics,
        reducer,
    })
}

fn commit_taps(
    engine: &mut MagicEngine,
    plan: &[crate::ManaAbilityActivation],
    checked: bool,
) -> Result<(), PerformanceError> {
    let first = engine.state.next_event().0;
    let transaction = engine.state.next_transaction;
    let events = plan
        .iter()
        .enumerate()
        .map(|(offset, activation)| {
            let before = engine
                .state
                .objects()
                .get(activation.source)
                .and_then(|object| match &object.role {
                    ObjectRole::Permanent(permanent) => Some(permanent.clone()),
                    _ => None,
                })
                .ok_or_else(|| workload_error("C4 payment source is not a permanent"))?;
            let mut after = before.clone();
            after.tapped = true;
            let kind = MagicEventKind::PermanentChanged {
                object: activation.source,
                before,
                after,
                tapped_by: None,
            };
            ensure_event_proposal_resolved(&engine.state, &kind, &BTreeSet::new())
                .map_err(|error| workload_error(format!("C4 tap proposal: {error}")))?;
            Ok(CommittedEvent {
                sequence: EventSeq(
                    first + u64::try_from(offset).expect("C4 payment event offsets fit u64"),
                ),
                provenance: EventProvenance {
                    source: RulesSource::Object(ObjectReference::Live(activation.source)),
                    cause: CauseRef::Rule(RuleTag(5601)),
                    parent: None,
                    transaction,
                },
                visibility: VisibilityScope::Public,
                kind,
            })
        })
        .collect::<Result<Vec<_>, PerformanceError>>()?;
    let result = if checked {
        apply_committed_batch(&mut engine.state, &events)
    } else {
        apply_committed_batch_production(&mut engine.state, &events)
    };
    result.map_err(|error| workload_error(format!("C4 tap reducer: {error}")))
}

fn verify_shape(engine: &MagicEngine, base_revision: u64) -> Result<(), PerformanceError> {
    let tapped = engine
        .state
        .objects()
        .iter()
        .filter(|(_, object)| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped)
        })
        .count();
    if engine.state.revision().0 != base_revision + 1 || tapped != SELECTED_SOURCES {
        return Err(workload_error("C4 produced the wrong tap transaction"));
    }
    Ok(())
}

fn verify_result(
    engine: &MagicEngine,
    pack: &CardPack,
    base_revision: u64,
) -> Result<(), PerformanceError> {
    verify_shape(engine, base_revision)?;
    engine
        .state
        .validate()
        .map_err(|error| workload_error(format!("C4 final validation: {error}")))?;
    validate_pinned_content(&engine.state, pack)
        .map_err(|error| workload_error(format!("C4 final content: {error}")))?;
    if !engine
        .state
        .validate_characteristic_effect_index()
        .map_err(|error| workload_error(format!("C4 characteristic index: {error}")))?
        || !engine
            .state
            .validate_static_contribution_source_index(pack.catalog(), &engine.characteristic_rules)
            .map_err(|error| workload_error(format!("C4 static index: {error}")))?
    {
        return Err(workload_error("C4 derived index mismatch"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commander_fixture_combines_payment_dependencies_and_tap_reduction() {
        let report = run(&PerformanceConfig {
            replay_samples: 1,
            query_samples: 1,
            ..PerformanceConfig::default()
        })
        .expect("C4 report");
        assert_eq!(report.live.live_players, 4);
        assert_eq!(report.live.live_objects, 160);
        assert_eq!(report.live.live_effects, EFFECTS);
        assert_eq!(report.live.live_relations, ATTACHMENTS);
        assert_eq!(report.counters.payment_sources, MANA_SOURCES);
        assert!(report.counters.characteristic_count_queries >= COUNT_SOURCES);
    }
}
