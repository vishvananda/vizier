use std::hint::black_box;
use std::time::Instant;

use serde::Serialize;
use vizier_content_magic::{ProgramId, TokenDefId};
use vizier_core::{EventSeq, ObjectId, PlayerId, ValidateDomain};

use super::fixture;
use super::stats::{DurationSummary, summarize};
use super::{PerformanceConfig, PerformanceError, workload_error};
use crate::game::profiling;
use crate::state::{
    CauseRef, CharacteristicRules, CommittedEvent, DelayedTriggerEffect, Duration, EffectKind,
    EffectState, EventProvenance, MagicEventKind, ObjectReference, ObjectRole, RuleTag,
    RulesSource, SourceSnapshotPolicy, VisibilityScope, apply_committed_batch,
    apply_committed_batch_production, derive_characteristics, validate_pinned_content,
};
use crate::{CardPack, MagicEngine};

const CRUSADE: &str = "4692740f-be90-459f-8d90-c4ae71771595";
const PLAYER: PlayerId = PlayerId(1);
const TOKENS: usize = 500;
const DELAYED_TRIGGERS: usize = 500;
const NEXT_END_STEP_SCHEDULE: RuleTag = RuleTag(603_007);

#[derive(Debug, Serialize)]
pub struct MassTokenReport {
    initial_objects: usize,
    token_objects: usize,
    trigger_objects: usize,
    #[serde(flatten)]
    live: fixture::LiveArenaCounts,
    samples: usize,
    trigger_heavy_turn: DurationSummary,
    counters: crate::state::profile::TransitionCounts,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
pub struct MassTokenAllocationReport {
    token_objects: usize,
    trigger_objects: usize,
    #[serde(flatten)]
    live: fixture::LiveArenaCounts,
    allocation: super::allocation::AllocationReport,
}

pub(super) fn run(config: &PerformanceConfig) -> Result<MassTokenReport, PerformanceError> {
    let pack = load_pack()?;
    let base = build_engine(&pack)?;
    let initial_objects = base.state.objects().len();

    let mut checked = base.clone();
    run_workload(&mut checked, true)?;
    verify_result(&checked, &pack, initial_objects)?;
    let mut production = base.clone();
    run_workload(&mut production, false)?;
    verify_result(&production, &pack, initial_objects)?;
    if checked.state != production.state {
        return Err(workload_error(
            "T500 checked and production states do not match",
        ));
    }

    crate::state::profile::begin_transition_counts();
    let mut timings = Vec::with_capacity(config.query_samples);
    let mut final_objects = 0;
    for _ in 0..config.query_samples {
        let mut engine = base.clone();
        let started = Instant::now();
        run_workload(&mut engine, false)?;
        timings.push(started.elapsed());
        verify_shape(&engine, initial_objects)?;
        final_objects = engine.state.objects().len();
        black_box(engine);
    }
    let counters = crate::state::profile::finish_transition_counts();
    let samples = config.query_samples;
    // The creation asks once which rules change the count of its tokens, so it
    // builds the index over the initial objects. The derivation after the
    // batch builds it once more. No read depends on the count of the tokens.
    // With no effects left, derivation never reads the characteristic index.
    if super::diagnostic_counts_enabled()
        && (counters.characteristic_index_invalidations != samples * DELAYED_TRIGGERS * 2
            || counters.characteristic_index_builds != 0
            || counters.characteristic_effects_scanned != 0
            || counters.static_source_index_invalidations != 0
            || counters.static_source_index_builds != samples * 2
            || counters.static_source_objects_scanned
                != samples * (initial_objects + final_objects)
            || counters.delayed_trigger_effects_scanned != samples * DELAYED_TRIGGERS
            || counters.delayed_triggers_materialized != samples * DELAYED_TRIGGERS)
    {
        return Err(workload_error(format!(
            "T500 counters do not describe the workload: {counters:?}"
        )));
    }
    Ok(MassTokenReport {
        initial_objects,
        token_objects: TOKENS,
        trigger_objects: DELAYED_TRIGGERS,
        live: fixture::live_arena_counts(&production.state),
        samples,
        trigger_heavy_turn: summarize(timings),
        counters,
    })
}

#[cfg(feature = "allocation-profiling")]
pub(super) fn measure_allocations(
    enforce_budgets: bool,
) -> Result<MassTokenAllocationReport, PerformanceError> {
    let pack = load_pack()?;
    let mut preflight = build_engine(&pack)?;
    let preflight_objects = preflight.state.objects().len();
    run_workload(&mut preflight, true)?;
    verify_result(&preflight, &pack, preflight_objects)?;
    drop(preflight);
    let window = super::allocation::AllocationWindow::begin()
        .map_err(|error| workload_error(format!("T500 allocation window: {error}")))?;
    let mut engine = build_engine(&pack)?;
    let initial_objects = engine.state.objects().len();
    run_workload(&mut engine, false)?;
    verify_shape(&engine, initial_objects)?;
    let live = fixture::live_arena_counts(&engine.state);
    let retained = window.checkpoint();
    drop(engine);
    let teardown = window.finish();
    let allocation = super::allocation::AllocationReport::from_checkpoints(retained, teardown);
    if allocation.teardown_residue_bytes() != 0 || allocation.preexisting_bytes_released() != 0 {
        return Err(workload_error(format!(
            "T500 allocation window is unbalanced: {allocation:?}"
        )));
    }
    if enforce_budgets && allocation.peak_live_bytes() > 12 * 1024 * 1024 {
        return Err(workload_error(format!(
            "T500 large-state peak {} bytes exceeds 12 MiB",
            allocation.peak_live_bytes()
        )));
    }
    Ok(MassTokenAllocationReport {
        token_objects: TOKENS,
        trigger_objects: DELAYED_TRIGGERS,
        live,
        allocation,
    })
}

fn load_pack() -> Result<CardPack, PerformanceError> {
    CardPack::supported_playtest()
        .map_err(|error| workload_error(format!("T500 cardpack: {error}")))
}

fn build_engine(pack: &CardPack) -> Result<MagicEngine, PerformanceError> {
    super::p32::build_engine(pack, &[super::p32::MOUNTAIN], 0).map(|(engine, _)| engine)
}

fn run_workload(engine: &mut MagicEngine, checked: bool) -> Result<(), PerformanceError> {
    let source = battlefield_source(engine)?;
    let token_events = profiling::token_creations(
        engine,
        &ObjectReference::Live(source),
        PLAYER,
        TokenDefId::from_index(0),
        u16::try_from(TOKENS).expect("T500 token count fits u16"),
    )
    .map_err(|error| workload_error(format!("T500 token plan: {error}")))?;
    commit(engine, token_events, RuleTag(5400), checked)?;

    let ability = delayed_ability(engine.card_pack())?;
    let effect_ids = engine
        .state
        .effects()
        .next_ids_with_limit(DELAYED_TRIGGERS, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|error| workload_error(format!("T500 effect IDs: {error}")))?;
    let effect_events = effect_ids
        .into_iter()
        .map(|id| {
            MagicEventKind::EffectCreated(Box::new(EffectState {
                id,
                game: engine.state.root_game,
                flow: None,
                source: RulesSource::Object(ObjectReference::Live(source)),
                controller: Some(PLAYER),
                created_at: engine.state.next_timestamp,
                duration: Duration::Permanent,
                program: ProgramId::from_index(0),
                kind: EffectKind::DelayedTrigger(DelayedTriggerEffect {
                    event_kind: NEXT_END_STEP_SCHEDULE,
                    ability,
                    predicate: None,
                    source_policy: SourceSnapshotPolicy::LastKnownAtTrigger,
                    cancellation_cost: None,
                }),
                captured: Vec::new(),
            }))
        })
        .collect();
    commit(engine, effect_events, RuleTag(5401), checked)?;

    let trigger_events = profiling::next_end_step_mutations(engine, engine.state.next_event())
        .map_err(|error| workload_error(format!("T500 trigger plan: {error}")))?;
    commit(engine, trigger_events, RuleTag(5402), checked)?;
    loop {
        let events = profiling::trigger_placement_mutations(engine)
            .map_err(|error| workload_error(format!("T500 placement: {error}")))?;
        if events.is_empty() {
            break;
        }
        commit(engine, events, RuleTag(5403), checked)?;
    }

    let rules = CharacteristicRules::default();
    black_box(
        derive_characteristics(&engine.state, engine.card_pack().catalog(), &rules, source)
            .map_err(|error| workload_error(format!("T500 post-turn derivation: {error}")))?,
    );
    Ok(())
}

fn battlefield_source(engine: &MagicEngine) -> Result<ObjectId, PerformanceError> {
    engine
        .state
        .objects()
        .iter()
        .find_map(|(id, object)| matches!(object.role, ObjectRole::Permanent(_)).then_some(id))
        .ok_or_else(|| workload_error("T500 battlefield source is missing"))
}

fn delayed_ability(
    pack: &CardPack,
) -> Result<vizier_content_magic::AbilityDefId, PerformanceError> {
    let definition = pack
        .id_for_oracle(CRUSADE)
        .ok_or_else(|| workload_error("T500 Crusade definition is missing"))?;
    pack.default_face(definition)
        .and_then(|face| face.abilities.first())
        .copied()
        .ok_or_else(|| workload_error("T500 delayed-trigger ability is missing"))
}

fn commit(
    engine: &mut MagicEngine,
    kinds: Vec<MagicEventKind>,
    tag: RuleTag,
    checked: bool,
) -> Result<(), PerformanceError> {
    let first = engine.state.next_event().0;
    let transaction = engine.state.next_transaction;
    let events = kinds
        .into_iter()
        .enumerate()
        .map(|(offset, kind)| CommittedEvent {
            sequence: EventSeq(first + u64::try_from(offset).expect("T500 event offsets fit u64")),
            provenance: EventProvenance {
                source: RulesSource::Rule(tag),
                cause: CauseRef::Rule(tag),
                parent: None,
                transaction,
            },
            visibility: VisibilityScope::Public,
            kind,
        })
        .collect::<Vec<_>>();
    let result = if checked {
        apply_committed_batch(&mut engine.state, &events)
    } else {
        apply_committed_batch_production(&mut engine.state, &events)
    };
    result.map_err(|error| workload_error(format!("T500 reducer: {error}")))
}

fn verify_result(
    engine: &MagicEngine,
    pack: &CardPack,
    initial_objects: usize,
) -> Result<(), PerformanceError> {
    verify_shape(engine, initial_objects)?;
    engine
        .state
        .validate()
        .map_err(|error| workload_error(format!("T500 validation: {error}")))?;
    validate_pinned_content(&engine.state, pack)
        .map_err(|error| workload_error(format!("T500 content validation: {error}")))?;
    if !engine
        .state
        .validate_characteristic_effect_index()
        .map_err(|error| workload_error(format!("T500 characteristic index: {error}")))?
        || !engine
            .state
            .validate_static_contribution_source_index(
                pack.catalog(),
                &CharacteristicRules::default(),
            )
            .map_err(|error| workload_error(format!("T500 static index: {error}")))?
    {
        return Err(workload_error("T500 derived index mismatch"));
    }
    Ok(())
}

fn verify_shape(engine: &MagicEngine, initial_objects: usize) -> Result<(), PerformanceError> {
    let token_objects = engine
        .state
        .objects()
        .iter()
        .filter(|(_, object)| {
            object.representation.card_like().is_some_and(|card| {
                matches!(card.substrate, crate::state::CardSubstrate::Token { .. })
            })
        })
        .count();
    let trigger_objects = engine
        .state
        .objects()
        .iter()
        .filter(|(_, object)| matches!(object.role, ObjectRole::StackAbility(_)))
        .count();
    if token_objects != TOKENS
        || trigger_objects != DELAYED_TRIGGERS
        || engine.state.objects().len() != initial_objects + TOKENS + DELAYED_TRIGGERS
        || !engine.state.effects().is_empty()
    {
        return Err(workload_error("T500 produced the wrong live arenas"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mass_tokens_coalesce_index_rebuilds_and_materialize_triggers() {
        let report = run(&PerformanceConfig {
            query_samples: 1,
            ..PerformanceConfig::default()
        })
        .expect("T500 report");
        assert_eq!(report.token_objects, TOKENS);
        assert_eq!(report.trigger_objects, DELAYED_TRIGGERS);
        assert_eq!(report.counters.characteristic_index_builds, 0);
        assert_eq!(report.counters.static_source_index_builds, 2);
        assert_eq!(
            report.counters.delayed_triggers_materialized,
            DELAYED_TRIGGERS
        );
    }
}
