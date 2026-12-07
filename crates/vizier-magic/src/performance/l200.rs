use std::hint::black_box;
use std::time::Instant;

use serde::Serialize;
use vizier_content_magic::ProgramId;
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId, ValidateDomain};

use super::fixture;
use super::stats::{DurationSummary, summarize};
use super::{PerformanceConfig, PerformanceError, workload_error};
use crate::CardPack;
use crate::state::{
    AffectedSetPolicy, CharacteristicEffectOperation, CharacteristicRules, ContinuousEffect,
    ContinuousLayer, Duration, EffectId, EffectKind, EffectKindId, EffectState, LayerPart,
    MagicState, ObjectReference, PartAffectedSet, PowerToughnessLayer, RelationEndpoint,
    RelationKind, RelationState, Representation, RuleTag, RulesSource, SOURCE_ATTACHMENT_SELECTOR,
    Timestamp, TypedValue, derive_characteristics,
};

const CARDPACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/supported-playtest.vzc"
));
const SAVANNAH_LIONS: &str = "60ba93eb-39e6-4af2-9c66-cd38f72daff2";
const CRUSADE: &str = "4692740f-be90-459f-8d90-c4ae71771595";
const NIGHTMARE: &str = "375932e6-1b3e-48dc-8154-9b664c3add34";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const PLAYER: PlayerId = PlayerId(1);
const OBJECTS: usize = 200;
const EFFECTS: usize = 200;
const EFFECT_TARGETS: usize = 20;
const LIONS: usize = 140;
const STATIC_SOURCES: usize = 4;
const COUNT_SOURCES: usize = 8;
const COUNTED_LANDS: usize = 48;
const ADD_POWER_TOUGHNESS: EffectKindId = EffectKindId(5200);

#[derive(Debug, Serialize)]
pub struct LayeredCharacteristicsReport {
    #[serde(flatten)]
    live: fixture::LiveArenaCounts,
    samples: usize,
    checked_reference_equivalent: bool,
    derivation_batch: DurationSummary,
    counters: crate::state::profile::TransitionCounts,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
pub struct LayeredCharacteristicsAllocationReport {
    #[serde(flatten)]
    live: fixture::LiveArenaCounts,
    allocation: super::allocation::AllocationReport,
}

pub(super) fn run(
    config: &PerformanceConfig,
) -> Result<LayeredCharacteristicsReport, PerformanceError> {
    let pack = CardPack::from_artifact(CARDPACK)
        .map_err(|error| workload_error(format!("L200 cardpack: {error}")))?;
    let (initial, objects, rules) = build_state(&pack)?;
    let expected_power = expected_power_total();
    let mut warm = initial.clone();
    derive_all(&mut warm, &pack, &rules, &objects, expected_power)?;
    if !warm
        .validate_characteristic_effect_index()
        .map_err(|error| workload_error(format!("L200 characteristic reference: {error}")))?
        || !warm
            .validate_static_contribution_source_index(pack.catalog(), &rules)
            .map_err(|error| workload_error(format!("L200 static reference: {error}")))?
    {
        return Err(workload_error("L200 checked reference mismatch"));
    }

    crate::state::profile::begin_transition_counts();
    let mut timings = Vec::with_capacity(config.query_samples);
    for _ in 0..config.query_samples {
        let mut state = initial.clone();
        // Clones share indexes and immutable memo epochs. Each sample measures
        // a cold index and fresh derivations, with within-sample memo reuse.
        state.invalidate_characteristic_effect_index();
        crate::state::forget_derived(&state);
        let started = Instant::now();
        derive_all(&mut state, &pack, &rules, &objects, expected_power)?;
        timings.push(started.elapsed());
        black_box(state);
    }
    let counters = crate::state::profile::finish_transition_counts();
    let expected_count_queries = config.query_samples * COUNT_SOURCES;
    let expected_count_scans = expected_count_queries * OBJECTS;
    // The eight count consumers share one earlier-layer derivation per object.
    // The count consumers and static sources each retain their own source
    // derivation. Checking Crusade's color predicate can also query the
    // empty earlier-layer source set for each Lion and each Crusade.
    let expected_static_queries = config.query_samples * OBJECTS;
    let max_static_queries =
        expected_static_queries + config.query_samples * LIONS * STATIC_SOURCES;
    let expected_static_visits = expected_static_queries * STATIC_SOURCES;
    let expected_derivations =
        config.query_samples * (OBJECTS * 2 + STATIC_SOURCES + COUNT_SOURCES);
    let expected_candidates = config.query_samples * EFFECTS * 2;
    // The eight characteristic-count consumers read earlier-layer facts. They
    // still visit indexed candidates, but must not reapply the 200 P/T parts.
    let expected_applications = config.query_samples * EFFECTS;
    if super::diagnostic_counts_enabled()
        && (counters.characteristic_index_builds != config.query_samples
            || counters.characteristic_effects_scanned != config.query_samples * EFFECTS
            || counters.characteristic_lookups != expected_derivations
            || counters.characteristic_candidates != expected_candidates
            || counters.characteristic_derivations != expected_derivations
            || counters.characteristic_effect_applications != expected_applications
            || counters.characteristic_count_queries != expected_count_queries
            || counters.characteristic_count_objects_scanned != expected_count_scans
            || counters.characteristic_reference_scans != 0
            || counters.static_source_index_builds != config.query_samples
            || counters.static_source_objects_scanned != config.query_samples * OBJECTS
            || counters.static_source_index_candidates != config.query_samples * STATIC_SOURCES
            || !(expected_static_queries..=max_static_queries)
                .contains(&counters.static_source_queries)
            || counters.static_source_candidate_visits != expected_static_visits
            || counters.static_source_reference_scans != 0)
    {
        return Err(workload_error(format!(
            "L200 counters do not describe the workload: {counters:?}"
        )));
    }
    Ok(LayeredCharacteristicsReport {
        live: fixture::live_arena_counts(&initial),
        samples: config.query_samples,
        checked_reference_equivalent: true,
        derivation_batch: summarize(timings),
        counters,
    })
}

#[cfg(feature = "allocation-profiling")]
pub(super) fn measure_allocations(
    enforce_budgets: bool,
) -> Result<LayeredCharacteristicsAllocationReport, PerformanceError> {
    let pack = CardPack::from_artifact(CARDPACK)
        .map_err(|error| workload_error(format!("L200 cardpack: {error}")))?;
    let window = super::allocation::AllocationWindow::begin()
        .map_err(|error| workload_error(format!("L200 allocation window: {error}")))?;
    let (mut state, objects, rules) = build_state(&pack)?;
    derive_all(&mut state, &pack, &rules, &objects, expected_power_total())?;
    let live = fixture::live_arena_counts(&state);
    drop(objects);
    drop(rules);
    let retained = window.checkpoint();
    drop(state);
    let teardown = window.finish();
    let allocation = super::allocation::AllocationReport::from_checkpoints(retained, teardown);
    if allocation.teardown_residue_bytes() != 0 || allocation.preexisting_bytes_released() != 0 {
        return Err(workload_error(format!(
            "L200 allocation window is unbalanced: {allocation:?}"
        )));
    }
    if enforce_budgets && allocation.peak_live_bytes() > 4 * 1024 * 1024 {
        return Err(workload_error(format!(
            "L200 match-owned peak {} bytes exceeds 4 MiB",
            allocation.peak_live_bytes()
        )));
    }
    Ok(LayeredCharacteristicsAllocationReport { live, allocation })
}

fn build_state(
    pack: &CardPack,
) -> Result<(MagicState, Vec<ObjectId>, CharacteristicRules), PerformanceError> {
    let fixture = fixture::two_player_permanents(
        pack,
        SAVANNAH_LIONS,
        MatchId(*b"runtime-l200----"),
        51,
        OBJECTS,
        PLAYER,
        false,
    )?;
    let mut state = fixture.state;
    let objects = fixture.objects;
    for object in &objects[LIONS..LIONS + STATIC_SOURCES] {
        replace_card(&mut state, pack, *object, CRUSADE)?;
    }
    for object in &objects[LIONS + STATIC_SOURCES..LIONS + STATIC_SOURCES + COUNT_SOURCES] {
        replace_card(&mut state, pack, *object, NIGHTMARE)?;
    }
    for object in &objects[LIONS + STATIC_SOURCES + COUNT_SOURCES..] {
        replace_card(&mut state, pack, *object, SWAMP)?;
    }
    let game = state.root_game;
    let mut rules = CharacteristicRules::default();
    rules
        .register_effect_operation(
            ADD_POWER_TOUGHNESS,
            CharacteristicEffectOperation::AddPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            },
        )
        .map_err(|error| workload_error(format!("L200 rules: {error}")))?;
    let mut effect_ids = Vec::<EffectId>::with_capacity(EFFECTS);

    for index in 0..EFFECTS {
        let target = objects[index % EFFECT_TARGETS];
        let source = objects[(index + 50) % objects.len()];
        let affected = match index % 4 {
            0 => AffectedSetPolicy::Locked(vec![ObjectReference::Live(target)]),
            1 => AffectedSetPolicy::LockedSpellToPermanent(vec![ObjectReference::Live(target)]),
            2 => AffectedSetPolicy::PerPart(vec![PartAffectedSet {
                part: 0,
                objects: vec![ObjectReference::Live(target)],
            }]),
            3 => {
                state
                    .relations_mut()
                    .insert_with(|id| RelationState {
                        id,
                        game,
                        kind: RelationKind::Attachment,
                        from: RelationEndpoint::Object(source),
                        to: RelationEndpoint::Object(target),
                        source: RulesSource::Rule(RuleTag(5200)),
                        created_at: Timestamp(1),
                        duration: Duration::Permanent,
                    })
                    .map_err(|error| workload_error(format!("L200 relation: {error}")))?;
                AffectedSetPolicy::Dynamic(SOURCE_ATTACHMENT_SELECTOR)
            }
            _ => unreachable!(),
        };
        let depends_on = index
            .checked_sub(EFFECT_TARGETS)
            .map(|previous| vec![effect_ids[previous]])
            .unwrap_or_default();
        let created_at = Timestamp(
            u64::try_from(index + 2).expect("L200 effect timestamps fit the timestamp domain"),
        );
        let id = state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: if matches!(affected, AffectedSetPolicy::Dynamic(_)) {
                    RulesSource::Object(ObjectReference::Live(source))
                } else {
                    RulesSource::Rule(RuleTag(5200))
                },
                controller: Some(PLAYER),
                created_at,
                duration: Duration::Permanent,
                program: ProgramId::from_index(0),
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
            .map_err(|error| workload_error(format!("L200 effect: {error}")))?;
        effect_ids.push(id);
    }
    state
        .validate()
        .map_err(|error| workload_error(format!("L200 validation: {error}")))?;
    Ok((state, objects, rules))
}

fn derive_all(
    state: &mut MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    objects: &[ObjectId],
    expected_power: i64,
) -> Result<(), PerformanceError> {
    let total_power = objects.iter().try_fold(0_i64, |total, object| {
        let current = derive_characteristics(state, pack.catalog(), rules, *object)
            .map_err(|error| workload_error(format!("L200 derivation: {error}")))?;
        let power = current.power.map_or(0, CheckedI64::get);
        total
            .checked_add(power)
            .ok_or_else(|| workload_error("L200 power checksum overflow"))
    })?;
    if total_power != expected_power {
        return Err(workload_error(format!(
            "L200 power checksum {total_power} != {expected_power}"
        )));
    }
    black_box(total_power);
    Ok(())
}

fn expected_power_total() -> i64 {
    let lion_power = LIONS * (2 + STATIC_SOURCES);
    let nightmare_power = COUNT_SOURCES * COUNTED_LANDS;
    i64::try_from(lion_power + nightmare_power + EFFECTS).expect("L200 power fits i64")
}

pub(super) fn replace_card(
    state: &mut MagicState,
    pack: &CardPack,
    object: ObjectId,
    oracle: &str,
) -> Result<(), PerformanceError> {
    let definition = pack
        .id_for_oracle(oracle)
        .ok_or_else(|| workload_error(format!("L200 cardpack is missing {oracle}")))?;
    let face = pack
        .get(definition)
        .ok_or_else(|| workload_error(format!("L200 definition {oracle} is missing")))?
        .default_face;
    let state = state
        .objects_mut()
        .get_mut(object)
        .ok_or_else(|| workload_error("L200 replacement object is missing"))?;
    let Representation::CardLike(card) = &mut state.representation else {
        return Err(workload_error("L200 replacement object is not card-like"));
    };
    let crate::state::CardSubstrate::Virtual {
        definition: current,
        ..
    } = &mut card.substrate
    else {
        return Err(workload_error("L200 replacement object is not virtual"));
    };
    *current = definition;
    card.face.face = face;
    card.copy = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_exercises_every_affected_set_policy_and_dependency_ordering() {
        let report = run(&PerformanceConfig {
            query_samples: 1,
            ..PerformanceConfig::default()
        })
        .expect("L200 report");
        assert_eq!(report.live.live_objects, OBJECTS);
        assert_eq!(report.live.live_effects, EFFECTS);
        assert_eq!(report.live.live_relations, EFFECTS / 4);
        assert_eq!(report.counters.characteristic_candidates, EFFECTS * 2);
        assert_eq!(
            report.counters.characteristic_effect_parts_ordered,
            EFFECTS * 2
        );
        assert_eq!(
            report.counters.static_source_index_candidates,
            STATIC_SOURCES
        );
        assert_eq!(report.counters.characteristic_count_queries, COUNT_SOURCES);
    }

    #[test]
    fn static_source_index_keeps_real_contributors_and_checked_scan_detects_omission() {
        use crate::state::StaticContributionSourceScope::{All, BeforePowerToughness};
        let pack = CardPack::from_artifact(CARDPACK).expect("supported cardpack");
        let fixture = fixture::two_player_permanents(
            &pack,
            CRUSADE,
            MatchId(*b"runtime-static--"),
            53,
            2,
            PLAYER,
            false,
        )
        .expect("static source fixture");
        let mut state = fixture.state;
        replace_card(
            &mut state,
            &pack,
            fixture.objects[1],
            "a24e05fb-dffb-4400-b4ca-22fdde45e7a7",
        )
        .expect("earlier-layer static source");
        let rules = CharacteristicRules::default();
        assert_eq!(
            state
                .static_contribution_source_candidates(
                    state.active_game_id(),
                    pack.catalog(),
                    &rules,
                    All
                )
                .expect("static candidates"),
            fixture.objects
        );
        assert_eq!(
            state
                .static_contribution_source_candidates(
                    state.active_game_id(),
                    pack.catalog(),
                    &rules,
                    BeforePowerToughness
                )
                .expect("earlier-layer candidates"),
            vec![fixture.objects[1]],
        );
        assert_eq!(
            state.validate_static_contribution_source_index(pack.catalog(), &rules),
            Ok(true)
        );
        for scope in [All, BeforePowerToughness] {
            let mut omitted = state.clone();
            omitted
                .static_contribution_source_candidates(
                    state.active_game_id(),
                    pack.catalog(),
                    &rules,
                    scope,
                )
                .expect("initialize cloned index");
            omitted.omit_static_contribution_sources_for_test(scope);
            assert_eq!(
                omitted.validate_static_contribution_source_index(pack.catalog(), &rules),
                Ok(false)
            );
        }
    }
}
