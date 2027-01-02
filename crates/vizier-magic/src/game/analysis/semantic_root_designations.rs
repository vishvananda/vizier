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

/// A departed object stood before the object that it chose was built. Give it
/// that choice as it leaves, so that its record keeps it (rule 608.2h).
pub(super) fn choose_before_leaving(
    setup: &mut super::SemanticSetup,
    recorded: &[crate::SemanticDesignation],
    object: ObjectId,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    use crate::game::analysis::semantic_designations::chosen_object;
    let before = setup
        .engine()
        .rules_query()
        .object(object)
        .ok_or(SimulationError::Construction)?
        .designations
        .clone();
    let mut after = before.clone();
    for record in recorded.iter().filter(|record| chosen_object(record)) {
        let held = after
            .iter()
            .any(|held| held.kind == record.kind && held.slot == record.slot);
        let known = matches!(
            &record.value,
            crate::state::TypedValue::Object(reference) if binder.object(reference).is_ok()
        );
        if !held && known {
            after.extend(root_designations(
                setup.engine(),
                std::slice::from_ref(record),
                binder,
                None,
            )?);
        }
    }
    if before == after {
        return Ok(());
    }
    setup
        .stage(vec![
            crate::state::MagicEventKind::ObjectDesignationsChanged {
                object,
                before,
                after,
            },
        ])
        .map_err(super::setup_error)
}

/// A token can attack a planeswalker or battle that is not built yet. Leave
/// that record to the final pass; a departed token keeps it when the
/// permanent is already known.
pub(super) fn without_unbuilt_defenders(
    values: &[crate::SemanticDesignation],
    binder: &mut RootBinder<'_>,
) -> Vec<crate::SemanticDesignation> {
    values
        .iter()
        .filter(|record| {
            !crate::game::analysis::semantic_designations::declared_permanent(record)
                || matches!(
                    &record.value,
                    crate::state::TypedValue::Object(reference) if binder.object(reference).is_ok()
                )
        })
        .cloned()
        .collect()
}

/// A departed token attacker was created before the planeswalker or battle
/// that it attacked was built. Bind that record as the attacker leaves (rules
/// 506.4 and 508.4).
pub(super) fn restore_attacked_permanent(
    engine: &MagicEngine,
    recorded: &[crate::SemanticDesignation],
    object: &mut crate::state::ObjectState,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    use crate::game::analysis::semantic_designations::declared_permanent;
    for record in recorded.iter().filter(|record| declared_permanent(record)) {
        let kept = object
            .designations
            .iter()
            .any(|held| held.kind == record.kind && held.slot == record.slot);
        let known = matches!(
            &record.value,
            crate::state::TypedValue::Object(reference) if binder.object(reference).is_ok()
        );
        if !kept && known {
            object.designations.extend(root_designations(
                engine,
                std::slice::from_ref(record),
                binder,
                None,
            )?);
        }
    }
    Ok(())
}

fn deferred(record: &crate::SemanticDesignation, graph: &crate::SemanticReferenceGraph) -> bool {
    if record.kind == crate::game::attachment_information::INFORMATION
        || record.kind == crate::state::PREPARED_SOURCE_DESIGNATION
        || crate::state::exile_record::entry_rule(record.kind).is_some()
        || record.kind == crate::game::craft_activated::USED
        // Another zone can supply the ability. Bind this history after the
        // active objects and their retained incarnations are all installed.
        || record.kind == crate::game::activation::GRANTED_ACTIVATION_MARKER
        || record.kind == crate::game::trigger_once_each_turn::MARKER
        || record.kind == crate::game::modes_chosen::MARKER
        // The attacked planeswalker or battle can be placed after its
        // attacker, or be known only as it last was (rule 508.4).
        || crate::game::analysis::semantic_designations::declared_permanent(record)
        // The object that made spent mana can be placed later, or be known
        // only as it last was (rule 608.2h).
        || crate::game::analysis::semantic_designations::mana_source(record)
        || crate::game::analysis::semantic_designations::chosen_object(record)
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
        // A printed observer reads one permanent entry choice from this
        // incarnation. A permanent that became a copy need not have made it.
        let pack = &setup.engine().pack;
        if row.permanent.is_some()
            && pack.has_mana_activation_triggers()
            && row
                .representation
                .known()
                .is_some_and(|card| card.copy.is_none())
            && row.characteristics.abilities.iter().any(|id| {
                pack.catalog()
                    .ability(*id)
                    .and_then(|ability| ability.trigger.as_ref())
                    .is_some_and(|trigger| {
                        trigger.activation_kind_filter
                            == vizier_content_magic::TriggerActivationKindFilter::ManaOfChosenColor
                    })
            })
        {
            let mut colors = row
                .designations
                .iter()
                .filter(|row| row.kind == crate::state::CHOSEN_COLOR_DESIGNATION);
            if !colors.next().is_some_and(|record| {
                record.slot == 0
                    && record.duration == crate::state::Duration::Permanent
                    && record.source == SemanticCostSource::Rule(crate::state::RuleTag(48))
            }) || colors.next().is_some()
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
        row.validate_entry_colors(&setup.engine().pack)?;
        if row.designations.is_empty() {
            continue;
        }
        if !row.last_player_record_is_valid() {
            return Err(SimulationError::InvalidObservation);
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
        // through a zone change, which clears its original designations. A
        // perpetual record rides that change with the values of the earlier
        // incarnation.
        if before.len() == row.designations.len()
            && !row.designations.iter().any(|record| {
                deferred(record, graph)
                    || crate::game::analysis::semantic_references::layered_row_admitted(record)
            })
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
                        after: after.into(),
                    },
                ])
                .map_err(super::setup_error)?;
        }
    }
    install_concealed(setup, graph, binder)
}

/// Give each concealed card its perpetual record. The hypothesis states the
/// card, and the graph alone states what changed it.
fn install_concealed(
    setup: &mut super::SemanticSetup,
    graph: &crate::SemanticReferenceGraph,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    for (handle, rows) in crate::game::analysis::semantic_references::concealed_records(graph) {
        if rows.is_empty() {
            continue;
        }
        if !rows.iter().all(crate::perpetual_row_admitted) {
            return Err(SimulationError::IncompleteKnowledge);
        }
        let object = *binder
            .objects
            .get(&handle)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let before = setup
            .engine()
            .rules_query()
            .object(object)
            .ok_or(SimulationError::Construction)?
            .designations
            .clone();
        let mut after = before
            .iter()
            .filter(|row| !crate::state::perpetual::is_record(row.kind))
            .cloned()
            .collect::<Vec<_>>();
        after.extend(root_designations(setup.engine(), rows, binder, None)?);
        if before.as_slice() != after.as_slice() {
            setup
                .stage(vec![
                    crate::state::MagicEventKind::ObjectDesignationsChanged {
                        object,
                        before,
                        after: after.into(),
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
    let mut last_player = false;
    let scope = (engine.state.active_game_id(), engine.active_flow_id());
    let mut direction_seen = false;
    let mut linked = false;
    // The stated zone of a cast is in the spell of the root, not on its object.
    let records = values
        .iter()
        .filter(|record| record.kind != crate::game::cast_record::STATED_CAST_ORIGIN)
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
            if designation.kind == crate::game::attack_direction::CHOICE
                && std::mem::replace(&mut direction_seen, true)
            {
                return Err(SimulationError::InvalidObservation);
            }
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
                TypedValue::CardName(_) => {
                    designation.kind == crate::state::CHOSEN_CARD_NAME_DESIGNATION
                }
                TypedValue::Integer(level) => (designation.kind == crate::state::CAST_ORIGIN_DESIGNATION
                    && crate::game::cast_record::valid_origin(level.get()) && designation.slot == 0
                    && designation.duration == Duration::Permanent
                    && designation.source == SemanticCostSource::Rule(crate::game::cast_record::ORIGIN_RULE))
                    || (designation.kind == crate::state::CAST_COSTS_DESIGNATION
                    && crate::game::cast_costs::valid_record(level.get()) && designation.slot == 0
                    && designation.duration == Duration::Permanent
                    && designation.source == SemanticCostSource::Rule(crate::game::cast_costs::RULE))
                    || (designation.kind == crate::state::KICKER_DESIGNATION
                    && u32::try_from(level.get()).is_ok() && designation.slot == 0
                    && designation.duration == Duration::Permanent
                    && designation.source == SemanticCostSource::Rule(crate::game::kicker_record::RULE))
                    || (designation.kind == crate::state::CAST_X_DESIGNATION && designation.slot == 0 && designation.duration == Duration::Permanent && designation.source == SemanticCostSource::Rule(crate::game::kicker_record::CAST_X_RULE))
                    || (designation.kind == crate::state::room_doors::ROOM_DOORS_DESIGNATION && (0..=3).contains(&level.get()) && designation.slot == 0 && designation.duration == Duration::Permanent && designation.source == SemanticCostSource::Rule(crate::state::room_doors::ROOM_RULE)) || designation.kind == INTEGER
                    || (designation.kind == MONSTROUS && level.get() >= 0 && designation.slot == 0
                        && designation.duration == Duration::Permanent
                        && designation.source == SemanticCostSource::Rule(crate::state::RuleTag(70137)))
                    || (designation.kind == crate::state::CHOSEN_ANCHOR_WORD_DESIGNATION
                        && designation.slot == 0 && designation.duration == Duration::Permanent)
                    || (designation.kind == crate::game::casting_mana::MARKER
                        && level.get() > 0 && designation.slot < 7 && designation.duration == Duration::Permanent
                        && designation.source == SemanticCostSource::Rule(crate::game::casting_mana::RULE))
                    || (designation.kind == crate::state::ring::TEMPTATIONS && level.get() > 0
                        && designation.slot == 0 && designation.duration == Duration::Permanent
                        && designation.source == SemanticCostSource::Rule(crate::state::ring::RULE))
                    || (designation.kind == CLASS && u32::try_from(level.get()).is_ok()
                        && designation.slot == 0 && designation.duration == Duration::Permanent
                        && designation.source == SemanticCostSource::Rule(crate::state::RuleTag(716))),
                TypedValue::Player(player) => {
                    designation.kind == PLAYER
                        || designation.kind == crate::game::remembered_player::MARKER
                        || (designation.kind == crate::state::LAST_CHOSEN_PLAYER
                            && !std::mem::replace(&mut last_player, true)
                            && designation.slot == 0
                            && designation.duration == Duration::Permanent
                            && designation.source == SemanticCostSource::Rule(crate::state::LAST_CHOSEN_PLAYER_RULE)
                            && engine.player(*player).is_some())
                        || ((designation.kind == crate::state::DECLARED_DEFENDER
                            || designation.kind == crate::state::ATTACKED_PLAYER)
                            && designation.slot == 0
                            && matches!(designation.duration, Duration::UntilEndOfTurn(_))
                            && designation.source == SemanticCostSource::Rule(crate::game::attack_eligibility::DECLARE_ATTACKERS))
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
                    (designation.kind == crate::state::FACE_UP_CHOICE_DESIGNATION && *prepared
                        && designation.slot == 0 && designation.duration == Duration::Permanent
                        && designation.source == SemanticCostSource::Rule(crate::game::face_up_choice::RULE))
                    || (designation.kind == crate::state::commander::COMMANDER_RETURN_ARRIVAL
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
                    || (designation.kind == crate::state::MANA_HASTE_DESIGNATION && *prepared
                        && designation.slot == 0
                        && matches!(designation.duration, Duration::Permanent | Duration::UntilEndOfTurn(_))
                        && designation.source == SemanticCostSource::Rule(crate::game::mana::MANA_HASTE_RULE))
                    || (designation.kind == crate::state::SADDLED_DESIGNATION && *prepared
                        && designation.slot == 0 && matches!(designation.duration, Duration::UntilEndOfTurn(_))
                        && designation.source == SemanticCostSource::Rule(crate::game::saddle::SADDLE_RULE))
                        || (designation.kind == PREPARED && *prepared && preparation)
                        || (designation.kind == crate::state::HARNESSED_DESIGNATION
                            && *prepared && designation.slot == 0
                            && designation.duration == Duration::Permanent
                            && designation.source == SemanticCostSource::Rule(crate::game::permanent_designation::HARNESS_RULE))
                        || (designation.kind == crate::state::SOLVED_DESIGNATION && *prepared && designation.slot == 0
                            && designation.duration == Duration::Permanent && designation.source == SemanticCostSource::Rule(crate::game::case::RULE))
                        || (designation.kind == crate::state::RIOT_HASTE_DESIGNATION && *prepared && designation.slot == 0
                            && designation.duration == Duration::Permanent
                            && designation.source == SemanticCostSource::Rule(crate::state::RuleTag(702_136)))
                        || (designation.kind == crate::game::attack_direction::CHOICE
                            && designation.slot == 0 && designation.duration == Duration::Permanent
                            && designation.source == SemanticCostSource::Rule(crate::game::attack_direction::RULE))
                        || (designation.kind == crate::state::RENOWNED_DESIGNATION
                            && *prepared && designation.slot == 0
                            && designation.duration == Duration::Permanent
                            && designation.source == SemanticCostSource::Rule(crate::state::RuleTag(702_112)))
                        || (designation.kind == crate::state::SUSPECTED_DESIGNATION && *prepared && designation.slot == 0
                            && matches!(designation.duration, Duration::WhileSource(_))
                            && designation.source == SemanticCostSource::Rule(crate::game::suspect::RULE))
                }
                TypedValue::Object(reference) => {
                    crate::game::analysis::semantic_designations::combat_opponent(designation)
                        || crate::game::analysis::semantic_designations::declared_permanent(designation)
                        || crate::game::analysis::semantic_designations::mana_source(designation)
                        || crate::game::analysis::semantic_designations::chosen_object(designation)
                        || (designation.kind == crate::state::ring::BEARER
                            && matches!(reference, SemanticObjectReference::Present(_))
                            && designation.slot == 0 && designation.duration == Duration::Permanent
                            && designation.source == SemanticCostSource::Rule(crate::state::ring::RULE))
                        || (designation.duration == Duration::Permanent
                        && crate::state::exile_record::entry_rule(designation.kind).is_some_and(
                            |rule| designation.source == SemanticCostSource::Rule(rule)))
                        || (matches!(reference, SemanticObjectReference::Snapshot(_))
                            && (designation.kind == INFORMATION
                                || (designation.kind == PREPARED_SOURCE && preparation)))
                }
                TypedValue::AbilityDefinition(ability) => {
                    crate::game::ability_resolutions::per_ability_use(designation.kind)
                        || designation.kind == crate::game::remembered_player::MARKER
                        || crate::game::analysis::semantic_designations::granted_activation(designation)
                        || (crate::game::analysis::semantic_designations::chosen_mode(designation)
                            && engine.pack.catalog().ability(*ability)
                                .and_then(|definition| definition.mode_choice.as_ref())
                                .is_some_and(|choice| choice.unchosen.is_some()))
                        || (crate::game::analysis::semantic_designations::trigger_limit(designation)
                            && (engine.pack.catalog().ability(*ability)
                                .is_some_and(crate::game::trigger_once_each_turn::uses_limit)
                                || crate::game::trigger_once_each_turn::marks_action(&engine.pack, *ability)))
                        || (designation.kind == crate::game::craft_activated::USED
                            && designation.slot == 0
                            && matches!(designation.duration, Duration::UntilEndOfTurn(_))
                            && matches!(designation.source, SemanticCostSource::Object(_)))
                }
                TypedValue::Component(never) => match *never {},
                TypedValue::CardDefinition(_)
                | TypedValue::KeywordAbility(_)
                | TypedValue::Rule(_) => false,
            };
            linked |= designation.kind == crate::game::remembered_player::MARKER;
            let attachment_record = attachment_information_record(designation);
            let perpetual_record =
                crate::game::analysis::semantic_references::layered_row_admitted(designation);
            if (!supported && !attachment_record && !perpetual_record)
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
            // A record row keeps out of the identities that a later zone
            // change gives an entering object.
            let id = if perpetual_record {
                id | crate::state::perpetual::FIRST_ID
            } else {
                id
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
        .collect::<Result<Vec<_>, SimulationError>>()?;
    if linked && !crate::game::remembered_player::valid(engine.pack.catalog(), &records) {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(records)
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
            standing: BTreeMap::new(),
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
