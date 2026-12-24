use std::hint::black_box;
use std::time::Instant;
use vizier_content_magic::content_parts::{load_pack, supported_playtest_pack};

use serde::Serialize;
use vizier_content_magic::{PermanentSetCondition, PermanentSetController, PermanentSetPredicate};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

use super::fixture;
use super::stats::{DurationSummary, summarize};
use super::{PerformanceConfig, PerformanceError, workload_error};
use crate::CardPack;
use crate::state::{CharacteristicQuery, CharacteristicRules, MagicState};

#[path = "l200_conditions_command.rs"]
mod command;

#[cfg(test)]
#[path = "l200_conditions_query_tests.rs"]
mod query_tests;

const LIONS: &str = "60ba93eb-39e6-4af2-9c66-cd38f72daff2";
const MODIFIER: &str = "4692740f-be90-459f-8d90-c4ae71771595";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const OBJECTS: usize = 200;
const SOURCES: usize = 4;

#[derive(Debug, Serialize)]
pub struct ConditionalCharacteristicsReport {
    matching_permanent_present: bool,
    live_objects: usize,
    static_sources: usize,
    samples: usize,
    checked_reference_equivalent: bool,
    derivation_batch: DurationSummary,
    counters: crate::state::profile::TransitionCounts,
    ordinary_command: command::ConditionalCommandReport,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
pub struct ConditionalCharacteristicsAllocationReport {
    matching_permanent_present: bool,
    live_objects: usize,
    allocation: super::allocation::AllocationReport,
}

pub(super) fn run(
    config: &PerformanceConfig,
) -> Result<Vec<ConditionalCharacteristicsReport>, PerformanceError> {
    let pack = guarded_pack()?;
    [false, true]
        .into_iter()
        .map(|present| run_variant(config, &pack, present, OBJECTS))
        .collect()
}

fn run_variant(
    config: &PerformanceConfig,
    pack: &CardPack,
    present: bool,
    object_count: usize,
) -> Result<ConditionalCharacteristicsReport, PerformanceError> {
    let (initial, objects, rules) = build_state(pack, present, object_count)?;
    derive_all(&initial, pack, &rules, &objects, present)?;
    if !initial
        .validate_characteristic_effect_index()
        .map_err(|error| workload_error(format!("condition effect index: {error}")))?
        || !initial
            .validate_static_contribution_source_index(pack.catalog(), &rules)
            .map_err(|error| workload_error(format!("condition static index: {error}")))?
    {
        return Err(workload_error("condition index reference mismatch"));
    }
    crate::state::profile::begin_transition_counts();
    let mut timings = Vec::with_capacity(config.query_samples);
    for _ in 0..config.query_samples {
        let state = initial.clone();
        // Setup queries must not supply the timed sample's characteristics.
        crate::state::forget_derived(&state);
        let started = Instant::now();
        derive_all(&state, pack, &rules, &objects, present)?;
        timings.push(started.elapsed());
        black_box(state);
    }
    let counters = crate::state::profile::finish_transition_counts();
    let queries = config.query_samples * (object_count - SOURCES - 1) * SOURCES;
    let misses = config.query_samples * SOURCES;
    if super::diagnostic_counts_enabled()
        && (counters.permanent_condition_queries != queries
            || counters.permanent_condition_cache_misses != misses
            || counters.permanent_condition_cache_hits != queries - misses
            || counters.permanent_condition_reference_checks != 0
            || counters.permanent_condition_candidates != misses * object_count
            || counters.permanent_condition_characteristics != misses * object_count)
    {
        return Err(workload_error(format!(
            "condition fixture did not reuse query-local live-set scans: {counters:?}"
        )));
    }
    Ok(ConditionalCharacteristicsReport {
        matching_permanent_present: present,
        live_objects: object_count,
        static_sources: SOURCES,
        samples: config.query_samples,
        checked_reference_equivalent: true,
        derivation_batch: summarize(timings),
        counters,
        ordinary_command: command::run(config, pack, &initial)?,
    })
}

// Compose a guarded global modifier from typed catalog data. This fixture is
// deliberately independent of an unadmitted card or a compiler dependency.
fn guarded_pack() -> Result<CardPack, PerformanceError> {
    let base = CardPack::supported_playtest()
        .map_err(|error| workload_error(format!("condition base pack: {error}")))?;
    let modifier = base
        .id_for_oracle(MODIFIER)
        .and_then(|id| base.default_face(id))
        .and_then(|face| face.abilities.first())
        .copied()
        .ok_or_else(|| workload_error("condition fixture modifier is missing"))?;
    let mut loaded = load_pack(&supported_playtest_pack())
        .map_err(|error| workload_error(format!("condition loaded pack: {error}")))?;
    let swamp = loaded
        .catalog
        .registries
        .subtypes
        .id_for("Swamp")
        .ok_or_else(|| workload_error("condition fixture subtype is missing"))?;
    let land = loaded
        .catalog
        .registries
        .card_types
        .id_for("Land")
        .ok_or_else(|| workload_error("condition fixture type is missing"))?;
    let contribution = loaded
        .catalog
        .abilities
        .iter_mut()
        .find(|ability| ability.id == modifier)
        .and_then(|ability| ability.static_contributions.first_mut())
        .ok_or_else(|| workload_error("condition fixture contribution is missing"))?;
    contribution.condition = Some(PermanentSetCondition {
        predicate: PermanentSetPredicate {
            card_types: vec![land],
            required_subtypes: vec![swamp],
            controller: Some(PermanentSetController::SourceController),
            ..PermanentSetPredicate::default()
        },
        quantifier: vizier_content_magic::PermanentSetQuantifier::AnyPermanent,
        negated: false,
    });
    // A release with reserved IDs has no whole artifact, so the edited catalog
    // is admitted as it stands.
    let identity = loaded.catalog.canonical_hash();
    CardPack::from_release_catalog(loaded.catalog, loaded.ruleset, identity)
        .map_err(|error| workload_error(format!("condition fixture loading: {error}")))
}

fn build_state(
    pack: &CardPack,
    present: bool,
    object_count: usize,
) -> Result<(MagicState, Vec<ObjectId>, CharacteristicRules), PerformanceError> {
    let fixture = fixture::two_player_permanents(
        pack,
        LIONS,
        MatchId(*b"runtime-cond----"),
        59,
        object_count,
        PlayerId(1),
        false,
    )?;
    let mut state = fixture.state;
    for object in &fixture.objects[object_count - SOURCES - 1..object_count - 1] {
        super::l200::replace_card(&mut state, pack, *object, MODIFIER)?;
    }
    // Put the witness last so a successful existence check cannot conceal the
    // cost of scanning an effect-heavy board with no earlier matching object.
    super::l200::replace_card(
        &mut state,
        pack,
        fixture.objects[object_count - 1],
        if present { SWAMP } else { FOREST },
    )?;
    Ok((state, fixture.objects, CharacteristicRules::default()))
}

fn derive_all(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    objects: &[ObjectId],
    present: bool,
) -> Result<(), PerformanceError> {
    let mut query = CharacteristicQuery::cached(state, pack.catalog(), rules, false);
    for (index, object) in objects.iter().enumerate() {
        let current = query
            .derive(*object)
            .map_err(|error| workload_error(format!("condition derivation: {error}")))?;
        let expected = (index < objects.len() - SOURCES - 1)
            .then_some(CheckedI64::new(if present { 6 } else { 2 }));
        if current.power != expected {
            return Err(workload_error("condition fixture power mismatch"));
        }
        black_box(current);
    }
    Ok(())
}

#[cfg(feature = "allocation-profiling")]
pub(super) fn measure_allocations(
    enforce_budgets: bool,
) -> Result<Vec<ConditionalCharacteristicsAllocationReport>, PerformanceError> {
    let pack = guarded_pack()?;
    [false, true]
        .into_iter()
        .map(|present| {
            let window = super::allocation::AllocationWindow::begin()
                .map_err(|error| workload_error(format!("condition allocation: {error}")))?;
            let (state, objects, rules) = build_state(&pack, present, OBJECTS)?;
            derive_all(&state, &pack, &rules, &objects, present)?;
            drop(objects);
            drop(rules);
            let retained = window.checkpoint();
            drop(state);
            let allocation =
                super::allocation::AllocationReport::from_checkpoints(retained, window.finish());
            if allocation.teardown_residue_bytes() != 0
                || allocation.preexisting_bytes_released() != 0
                || (enforce_budgets && allocation.peak_live_bytes() > 4 * 1024 * 1024)
            {
                return Err(workload_error(format!(
                    "condition heap contract: {allocation:?}"
                )));
            }
            Ok(ConditionalCharacteristicsAllocationReport {
                matching_permanent_present: present,
                live_objects: OBJECTS,
                allocation,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarded_global_modifiers_scan_current_permanents_and_match_the_reference() {
        let config = PerformanceConfig {
            query_samples: 1,
            ..PerformanceConfig::default()
        };
        let pack = guarded_pack().expect("guarded pack");
        query_tests::verify_contract(&pack);
        for present in [false, true] {
            let report =
                run_variant(&config, &pack, present, 8).expect("small guarded modifier reference");
            assert!(report.checked_reference_equivalent);
            assert_eq!(report.live_objects, 8);
        }
    }
}
