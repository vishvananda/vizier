#![forbid(clippy::wildcard_enum_match_arm)]
use super::{MagicEngine, RootBinder, SemanticEffectBinder, SimulationError};
use crate::state::{DesignationOccurrenceId, DesignationState};
use crate::{SemanticCostSource, SemanticObjectReference, SemanticSnapshotHandle};
use vizier_core::ObjectId;

/// A live row is placed before retained snapshots and abilities are bound.
/// Keep immediately bindable records in place; the strict final pass installs
/// every record after all those occurrences have their local identities.
pub(super) fn before_abilities(
    values: &[crate::SemanticDesignation],
    binder: &RootBinder<'_>,
) -> Vec<crate::SemanticDesignation> {
    values
        .iter()
        .filter(|record| !deferred(record, binder.graph))
        .cloned()
        .collect()
}

fn deferred(record: &crate::SemanticDesignation, graph: &crate::SemanticReferenceGraph) -> bool {
    if record.kind == crate::game::attachment_information::INFORMATION
        || record.kind == crate::state::PREPARED_SOURCE_DESIGNATION
        || record.kind == crate::state::craft::MATERIAL_DESIGNATION
        || record.kind == crate::game::craft_activated::USED
        // Another zone can supply the ability. Bind this history after the
        // active objects and their retained incarnations are all installed.
        || record.kind == crate::game::activation::GRAVEYARD_ACTIVATION_MARKER
        || record.kind == crate::game::trigger_once_each_turn::MARKER
    {
        return true;
    }
    match record.source {
        SemanticCostSource::Ability(_)
        | SemanticCostSource::Object(SemanticObjectReference::Snapshot(_)) => true,
        SemanticCostSource::Object(SemanticObjectReference::Present(handle)) => graph
            .stack
            .iter()
            .any(|entry| entry.object == handle && entry.spell.is_none()),
        SemanticCostSource::Rule(_) | SemanticCostSource::Format(_) => false,
    }
}

pub(super) fn install_current(
    setup: &mut super::SemanticSetup,
    graph: &crate::SemanticReferenceGraph,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    for row in graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .chain(graph.stack.iter().filter_map(|entry| entry.spell.as_ref()))
    {
        if row.designations.is_empty() {
            continue;
        }
        let object = *binder
            .objects
            .get(&row.handle)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let before = setup
            .engine()
            .rules_query()
            .object(object)
            .ok_or(SimulationError::Construction)?
            .designations
            .clone();
        // Restoring a retained incarnation can recreate the current object
        // through a zone change, which clears its original designations.
        if before.len() == row.designations.len()
            && !row
                .designations
                .iter()
                .any(|record| deferred(record, graph))
        {
            continue;
        }
        let after = root_designations(setup.engine(), &row.designations, binder, None)?;
        if before != after {
            setup
                .stage(vec![
                    crate::state::MagicEventKind::ObjectDesignationsChanged {
                        object,
                        before,
                        after,
                    },
                ])
                .map_err(super::setup_error)?;
        }
    }
    Ok(())
}

pub(super) fn root_designations(
    engine: &MagicEngine,
    values: &[crate::SemanticDesignation],
    binder: &mut RootBinder<'_>,
    standing: Option<(SemanticSnapshotHandle, ObjectId)>,
) -> Result<Vec<DesignationState>, SimulationError> {
    let scope = (engine.state.active_game_id(), engine.active_flow_id());
    values
        .iter()
        .zip(engine.state.next_transaction.0..)
        .map(|(designation, id)| {
            use crate::game::phasing::{NEXT_TURN_PHASE_IN as PHASE_IN, PHASING_RULE};
            use crate::state::{
                BLOCKED_SINCE_UPKEEP_DESIGNATION as BLOCK_HISTORY,
                BLOCKED_THIS_TURN_DESIGNATION as BLOCKED_THIS_TURN,
                CHOSEN_BASIC_LAND_TYPE_DESIGNATION as LAND, CHOSEN_COLOR_DESIGNATION as COLOR,
                CHOSEN_INTEGER_DESIGNATION as INTEGER, CHOSEN_PLAYER_DESIGNATION as PLAYER,
                CLASS_LEVEL_DESIGNATION as CLASS, EXERTED_DESIGNATION as EXERTED,
                MONSTROUS_DESIGNATION as MONSTROUS,
                Duration, LAST_AVAILABLE_INFORMATION_DESIGNATION as INFORMATION,
                PREPARED_DESIGNATION as PREPARED, PREPARED_SOURCE_DESIGNATION as PREPARED_SOURCE,
                TypedValue,
            };
            let preparation = designation.slot == 0
                && designation.duration == Duration::Permanent
                && designation.source
                    == SemanticCostSource::Rule(crate::game::prepared::PREPARATION_RULE);
            let supported = match &designation.value {
                TypedValue::BasicLandType(_) => designation.kind == LAND,
                TypedValue::Color(_) => designation.kind == COLOR,
                TypedValue::CreatureType(_) => designation.kind == crate::state::CHOSEN_CREATURE_TYPE_DESIGNATION
                    || (designation.kind == crate::game::prowl_history::ENTITLEMENT
                        && designation.slot == 0
                        && matches!(designation.duration, Duration::UntilEndOfTurn(_))
                        && designation.source == SemanticCostSource::Rule(crate::game::prowl::RULE)),
                TypedValue::CardType(_) => {
                    designation.kind == crate::state::CHOSEN_CARD_TYPE_DESIGNATION
                }
                TypedValue::Integer(level) => (designation.kind == crate::state::room_doors::ROOM_DOORS_DESIGNATION && (0..=3).contains(&level.get()) && designation.slot == 0 && designation.duration == Duration::Permanent && designation.source == SemanticCostSource::Rule(crate::state::room_doors::ROOM_RULE)) || designation.kind == INTEGER
                    || (designation.kind == CLASS && u32::try_from(level.get()).is_ok()
                        && designation.slot == 0 && designation.duration == Duration::Permanent
                        && designation.source == SemanticCostSource::Rule(crate::state::RuleTag(716))),
                TypedValue::Player(_) => {
                    designation.kind == PLAYER
                        || (designation.kind == EXERTED
                            && designation.slot == 0
                            && designation.source == SemanticCostSource::Rule(crate::state::RuleTag(701_043))
                            && matches!(&designation.duration, Duration::UntilNextStep { player, step: crate::state::StepKind::Upkeep, .. }
                                if designation.value == TypedValue::Player(*player)))
                        || (designation.kind == BLOCK_HISTORY
                            && designation.duration == Duration::Permanent)
                        || (designation.kind == PHASE_IN
                            && designation.slot == 0
                            && designation.duration == Duration::Permanent
                            && designation.source == SemanticCostSource::Rule(PHASING_RULE))
                }
                TypedValue::Bool(prepared) => {
                    (designation.kind == crate::state::commander::COMMANDER_RETURN_ARRIVAL
                        && designation.slot == 0
                        && designation.duration == Duration::Permanent
                        && designation.source == SemanticCostSource::Rule(crate::state::commander::COMMANDER_RETURN_RULE))
                    || (designation.kind == crate::state::initiative::DESIGNATION && *prepared
                        && designation.slot == 0 && designation.duration == Duration::Permanent
                        && designation.source == SemanticCostSource::Rule(crate::state::initiative::RULE))
                    || (designation.kind == crate::game::attack_eligibility::COULD_ATTACK
                        && *prepared && designation.slot == 0
                        && matches!(designation.duration, Duration::UntilEndOfTurn(_))
                        && designation.source == SemanticCostSource::Rule(crate::game::attack_eligibility::DECLARE_ATTACKERS))
                    || (designation.kind == crate::state::TRANSFORMED_AT_DESIGNATION && *prepared && designation.slot == 0 && designation.duration == Duration::Permanent && designation.source == SemanticCostSource::Rule(crate::game::transform_guard::RULE)) || (designation.kind == BLOCKED_THIS_TURN
                        && matches!(designation.duration, Duration::UntilEndOfTurn(_)))
                        || (designation.kind == crate::game::combat_casting_restriction::ATTACKED_DESIGNATION
                        && *prepared
                        && designation.slot == 0
                        && matches!(designation.duration, Duration::UntilEndOfCombat(_))
                        && designation.source == SemanticCostSource::Rule(crate::game::combat_casting_restriction::RULE))
                    || (designation.kind == crate::state::enduring_story::DESIGNATION
                        && *prepared && designation.slot == 0
                        && designation.duration == Duration::Permanent
                        && designation.source == SemanticCostSource::Rule(crate::state::enduring_story::RULE))
                    || (designation.kind == crate::state::CITYS_BLESSING_DESIGNATION && *prepared
                            && designation.slot == 0 && designation.duration == Duration::Permanent
                            && designation.source == SemanticCostSource::Rule(crate::game::ascend::RULE))
                    || (designation.kind == crate::state::MONARCH_DESIGNATION && *prepared
                        && designation.slot == 0 && designation.duration == Duration::Permanent
                        && designation.source == SemanticCostSource::Rule(crate::game::monarch::RULE))
                    || (designation.kind == crate::game::freerunning::ENTITLEMENT && *prepared
                        && designation.slot == 0 && matches!(designation.duration, Duration::UntilEndOfTurn(_))
                        && designation.source == SemanticCostSource::Rule(crate::game::freerunning::RULE))
                    || (designation.kind == crate::game::spectacle::ENTITLEMENT && *prepared
                        && designation.slot == 0 && matches!(designation.duration, Duration::UntilEndOfTurn(_))
                        && designation.source == SemanticCostSource::Rule(crate::game::spectacle::RULE))
                    || (designation.kind == crate::state::SADDLED_DESIGNATION && *prepared
                        && designation.slot == 0 && matches!(designation.duration, Duration::UntilEndOfTurn(_))
                        && designation.source == SemanticCostSource::Rule(crate::game::saddle::SADDLE_RULE))
                        || (designation.kind == PREPARED && *prepared && preparation)
                        || (designation.kind == crate::state::SOLVED_DESIGNATION && *prepared && designation.slot == 0
                            && designation.duration == Duration::Permanent && designation.source == SemanticCostSource::Rule(crate::game::case::RULE))
                        || (designation.kind == crate::state::RIOT_HASTE_DESIGNATION && *prepared && designation.slot == 0
                            && designation.duration == Duration::Permanent
                            && designation.source == SemanticCostSource::Rule(crate::state::RuleTag(702_136)))
                        || (designation.kind == crate::state::RENOWNED_DESIGNATION
                            && *prepared && designation.slot == 0
                            && designation.duration == Duration::Permanent
                            && designation.source == SemanticCostSource::Rule(crate::state::RuleTag(702_112)))
                        || (designation.kind == crate::state::SUSPECTED_DESIGNATION && *prepared && designation.slot == 0
                            && matches!(designation.duration, Duration::WhileSource(_))
                            && designation.source == SemanticCostSource::Rule(crate::game::suspect::RULE))
                        || (designation.kind == MONSTROUS && *prepared && designation.slot == 0
                            && designation.duration == Duration::Permanent
                            && designation.source == SemanticCostSource::Rule(crate::state::RuleTag(70137)))
                }
                TypedValue::Object(reference) => {
                    (designation.kind == crate::state::craft::MATERIAL_DESIGNATION
                        && designation.duration == Duration::Permanent
                        && designation.source == SemanticCostSource::Rule(crate::state::RuleTag(702_167)))
                        || (matches!(reference, SemanticObjectReference::Snapshot(_))
                            && (designation.kind == INFORMATION
                                || (designation.kind == PREPARED_SOURCE && preparation)))
                }
                TypedValue::AbilityDefinition(ability) => {
                    designation.kind == crate::game::activation::ACTIVATION_MARKER
                        || crate::game::analysis::semantic_designations::graveyard_activation(designation)
                        || (crate::game::analysis::semantic_designations::trigger_limit(designation)
                            && engine.pack.catalog().ability(*ability)
                                .is_some_and(crate::game::trigger_once_each_turn::uses_limit))
                        || (designation.kind == crate::game::craft_activated::USED
                            && designation.slot == 0
                            && matches!(designation.duration, Duration::UntilEndOfTurn(_))
                            && matches!(designation.source, SemanticCostSource::Object(_)))
                }
                TypedValue::Component(never) => match *never {},
                TypedValue::CardDefinition(_)
                | TypedValue::CardName(_)
                | TypedValue::KeywordAbility(_)
                | TypedValue::Rule(_) => false,
            };
            let attachment_record = attachment_information_record(designation);
            if (!supported && !attachment_record)
                || ((designation.kind == BLOCK_HISTORY || designation.kind == BLOCKED_THIS_TURN)
                    && designation.slot != 0)
            {
                return Err(SimulationError::IncompleteKnowledge);
            }
            let value = designation.value.try_map_references(
                |reference| bind_reference(binder, reference, standing),
                |never| match *never {},
            )?;
            let source = match &designation.source {
                SemanticCostSource::Object(reference) => {
                    crate::state::RulesSource::Object(bind_reference(binder, reference, standing)?)
                }
                SemanticCostSource::Ability(_)
                | SemanticCostSource::Rule(_)
                | SemanticCostSource::Format(_) => binder.source(&designation.source)?,
            };
            Ok(DesignationState {
                id: DesignationOccurrenceId(id),
                kind: designation.kind,
                slot: designation.slot,
                value,
                source,
                created_at: SemanticEffectBinder::timestamp(binder, designation.created_at)?,
                duration: super::super::effect_construction::local_duration_with(
                    &designation.duration,
                    binder,
                    scope,
                    |binder, reference| bind_reference(binder, reference, standing),
                )?,
            })
        })
        .collect()
}

fn bind_reference(
    binder: &mut RootBinder<'_>,
    reference: &SemanticObjectReference,
    standing: Option<(SemanticSnapshotHandle, ObjectId)>,
) -> Result<crate::state::ObjectReference, SimulationError> {
    if let (Some((handle, object)), SemanticObjectReference::Snapshot(source)) =
        (standing, reference)
        && handle == *source
    {
        return Ok(crate::state::ObjectReference::Live(object));
    }
    binder.object(reference)
}

fn attachment_information_record(value: &crate::SemanticDesignation) -> bool {
    use crate::state::{Duration, TypedValue};
    value.kind == crate::game::attachment_information::INFORMATION
        && value.source == SemanticCostSource::Rule(crate::game::attachment_information::RULE)
        && value.duration == Duration::Permanent
        && match value.value {
            TypedValue::Bool(true) => value.slot == 0,
            TypedValue::Object(SemanticObjectReference::Snapshot(_)) => value.slot != 0,
            TypedValue::Object(SemanticObjectReference::Present(_))
            | TypedValue::Bool(false)
            | TypedValue::Integer(_)
            | TypedValue::Player(_)
            | TypedValue::AbilityDefinition(_)
            | TypedValue::BasicLandType(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::CardName(_)
            | TypedValue::CreatureType(_)
            | TypedValue::CardType(_)
            | TypedValue::Color(_)
            | TypedValue::KeywordAbility(_)
            | TypedValue::Rule(_) => false,
            TypedValue::Component(never) => match never {},
        }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::state::{
        CHOSEN_INTEGER_DESIGNATION, Duration, ObjectReference, RulesSource, TypedValue,
    };
    use crate::{CardPack, SemanticDesignationHandle};
    use vizier_core::{MatchId, PlayerId};

    #[test]
    fn retained_designation_source_binds_to_its_standing_incarnation() {
        let pack = CardPack::from_json_lines(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/analysis/stored-choice-history.jsonl"
        )))
        .unwrap();
        let card = pack.id_for_name("Shapeshifter").unwrap();
        let engine = MagicEngine::new(
            MatchId([109; 16]),
            [109; 32],
            pack,
            [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
        )
        .unwrap();
        let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
        let handle = SemanticSnapshotHandle(1);
        let object = engine
            .objects_in(engine.location(crate::state::ZoneKind::Library, Some(PlayerId(1))))[0];
        let designation = crate::SemanticDesignation {
            id: SemanticDesignationHandle(1),
            kind: CHOSEN_INTEGER_DESIGNATION,
            slot: 0,
            value: TypedValue::Integer(6.into()),
            source: SemanticCostSource::Object(SemanticObjectReference::Snapshot(handle)),
            created_at: graph.history.timestamps[0],
            duration: Duration::Permanent,
        };
        let mut binder = RootBinder {
            graph: &graph,
            objects: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            abilities: BTreeMap::new(),
            first: engine.state.next_timestamp,
            events: Vec::new(),
            turns: BTreeMap::new(),
        };
        assert_eq!(
            root_designations(
                &engine,
                std::slice::from_ref(&designation),
                &mut binder,
                None
            ),
            Err(SimulationError::IncompleteKnowledge)
        );
        let bound = root_designations(&engine, &[designation], &mut binder, Some((handle, object)))
            .unwrap();
        assert_eq!(
            bound[0].source,
            RulesSource::Object(ObjectReference::Live(object))
        );
    }
}
