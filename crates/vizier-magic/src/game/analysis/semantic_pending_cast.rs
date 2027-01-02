#![forbid(clippy::wildcard_enum_match_arm)]
//! Chooser-visible casting, announcement and entry-value continuations.

#[path = "semantic_pending_entry_values.rs"]
mod entry_values;
pub(super) use entry_values::pending_entry_values;

use super::{
    Closure, CommandOrigin, Context, InFlightStage, InFlightSubject, MagicEngine,
    SemanticObjectReference, SemanticObjectReferences, SemanticPendingSubject,
    SemanticPendingTargetGroup, SemanticPendingTargets, SemanticPendingVariables,
    SemanticReferenceTarget, SemanticSelectedManaSource, SemanticSuspendedManaAbility,
    SemanticTriggeredManaSelection, SimulationError, StackChoices, Target, validate_size,
};
use crate::game::TargetGroupRelation;

pub(super) fn pending_targets(
    engine: &MagicEngine,
    context: &Context,
    closure: &mut Closure<'_>,
) -> Result<Option<SemanticPendingTargets>, SimulationError> {
    use crate::SemanticTargetChoicePurpose as Purpose;
    use crate::game::in_flight::PlayerChoicePurpose;
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || crate::game::resolution_evaluation::public_library_piles::current(engine).is_some()
    {
        return Ok(None);
    }
    let distribution = crate::game::resolution_evaluation::counter_distribution::pending(cursor);
    let entry = crate::game::resolution_evaluation::entry_integer_pending(engine);
    let entry_host = entry
        && crate::game::resolution_evaluation::entry_host_pending(engine)
            .map_err(|_| SimulationError::InvalidObservation)?;
    let aura = crate::game::resolution_evaluation::region_card_move::selected_aura(cursor);
    let empty = StackChoices::default();
    let (groups, choices, purpose) = match &cursor.stage {
        InFlightStage::Targets { groups, choices } => (
            groups.clone(),
            choices,
            if distribution {
                Purpose::CounterDistribution
            } else if entry_host {
                Purpose::EntryHost
            } else if entry {
                Purpose::EntryDefender
            } else if let Some(aura) = aura {
                Purpose::EntryAura {
                    aura: context.bound_object(aura)?,
                    mode_position: cursor
                        .evaluation
                        .as_ref()
                        .and_then(|eval| eval.mode_ordinal),
                }
            } else {
                Purpose::Targets
            },
        ),
        InFlightStage::PlayerChoice {
            candidates,
            purpose,
        } => {
            // A player domain alone does not prove why this rule can request
            // it. Validate its production subject and purpose before export.
            engine
                .validate_in_flight()
                .map_err(|_| SimulationError::InvalidObservation)?;
            let (choices, purpose) = match purpose {
                PlayerChoicePurpose::Gift(choices) => (choices, Purpose::Gift),
                PlayerChoicePurpose::Clash => return Ok(None),
                PlayerChoicePurpose::ResolutionOpponent => (&empty, Purpose::ResolutionOpponent),
                PlayerChoicePurpose::TargetChooser(choices) => (choices, Purpose::TargetChooser),
                PlayerChoicePurpose::ModeChooser(choices) => (choices, Purpose::ModeChooser),
                PlayerChoicePurpose::CostRecipient(choices) => (choices, Purpose::CostRecipient),
                PlayerChoicePurpose::ResolutionNumber(choices) => {
                    (choices, Purpose::ResolutionNumber)
                }
            };
            (
                vec![{
                    let mut group = crate::game::player_choice::pending_group(candidates);
                    if purpose == Purpose::Gift {
                        group.minimum = 0;
                    }
                    group
                }],
                choices,
                purpose,
            )
        }
        InFlightStage::ValueChoice { .. }
        | InFlightStage::CoinFlipDecision { .. }
        | InFlightStage::EntryValues(_)
        | InFlightStage::TriggerOrder { .. }
        | InFlightStage::Modes { .. }
        | InFlightStage::Variables { .. }
        | InFlightStage::ObjectChoice { .. }
        | InFlightStage::TapStateChoice { .. }
        | InFlightStage::TextWordChoice { .. }
        | InFlightStage::ManaAbilityChoice { .. }
        | InFlightStage::DamageOrder { .. }
        | InFlightStage::ReplacementChoice { .. }
        | InFlightStage::ObjectGroupChoice { .. }
        | InFlightStage::ProliferateChoice { .. }
        | InFlightStage::ComponentChoice { .. }
        | InFlightStage::DiscardPlacementChoice { .. }
        | InFlightStage::VentureChoice { .. }
        | InFlightStage::Payment(_) => return Ok(None),
    };
    if engine.boundary_work.is_some()
        || crate::game::resolution_evaluation::entry_question_hidden_from(
            engine,
            context.view.viewer,
        )
        || (cursor.meta.origin != CommandOrigin::Player
            && !entry
            && aura.is_none()
            && !distribution)
        || (cursor.evaluation.is_some()
            && !entry
            && aura.is_none()
            && !crate::game::resolution_evaluation::counter_distribution::public(engine, cursor)
            && !crate::game::resolution_evaluation::stack_copy::public(engine, cursor)
            && !crate::game::resolution_evaluation::retarget::public(engine, cursor)
            && !crate::game::resolution_evaluation::public_discover_cast(engine, cursor)
            && crate::game::resolution_evaluation::draw_cast::instruction(engine).is_none()
            && !crate::game::resolution_evaluation::attacking_copy::public(engine, cursor))
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
    {
        return Ok(None);
    }
    // A recorded entry question of a spell waits on its resolver, and a root
    // tells a spell from an ability by this subject.
    let subject = if (aura.is_some() || entry)
        && engine
            .rules_query()
            .object(cursor.subject.object())
            .is_some()
    {
        pending_resolution_subject(engine, cursor, context)?
    } else {
        pending_subject_with_retained(cursor, context, closure)?
    };
    let Some(subject) = subject else {
        return Ok(None);
    };
    if aura.is_some() {
        engine
            .validate_in_flight()
            .map_err(|_| SimulationError::InvalidObservation)?;
    }
    let division = if purpose == Purpose::CounterDistribution {
        crate::game::resolution_evaluation::counter_distribution::total(cursor)
    } else {
        (purpose == Purpose::Targets)
            .then(|| engine.target_division_total(cursor.subject, choices))
            .flatten()
    };
    let expose_target = |target: &Target| match target {
        Target::Player(player) => Ok(SemanticReferenceTarget::Player(*player)),
        Target::Object(object) => Ok(SemanticReferenceTarget::Object(
            SemanticObjectReference::Present(context.bound_object(*object)?),
        )),
    };
    let groups = groups
        .iter()
        .map(|group| {
            Ok(SemanticPendingTargetGroup {
                id: group.id,
                minimum: group.minimum,
                maximum: group.maximum,
                ordered: group.ordered,
                allow_repeated: group.allow_repeated,
                legal_targets: group
                    .legal_targets
                    .iter()
                    .map(&expose_target)
                    .collect::<Result<_, SimulationError>>()?,
                candidate_partitions: group
                    .candidate_partitions
                    .iter()
                    .map(|partition| partition.iter().map(&expose_target).collect())
                    .collect::<Result<_, SimulationError>>()?,
                relations: group
                    .relations
                    .iter()
                    .map(|relation| {
                        Ok(TargetGroupRelation {
                            rule: relation.rule,
                            members: relation
                                .members
                                .iter()
                                .map(|(member, values)| {
                                    Ok((expose_target(member)?, values.clone()))
                                })
                                .collect::<Result<_, SimulationError>>()?,
                        })
                    })
                    .collect::<Result<_, SimulationError>>()?,
                division_total: division
                    .filter(|(id, _)| *id == group.id)
                    .map(|(_, total)| total),
                division_at_most: division.is_some_and(|(id, _)| id == group.id)
                    && engine.divides_at_most(cursor.subject),
            })
        })
        .collect::<Result<_, SimulationError>>()?;
    let history = if entry {
        engine
            .validate_in_flight()
            .map_err(|_| SimulationError::InvalidObservation)?;
        crate::game::resolution_evaluation::public_entry_history(engine, cursor)
            .map_err(|_| SimulationError::IncompleteKnowledge)?
    } else {
        crate::game::resolution_evaluation::entry_integer::EntryHistory::default()
    };
    let entry_defenders = history
        .defenders
        .iter()
        .map(|target| match target {
            crate::state::TargetRef::Player(player) => Ok(SemanticReferenceTarget::Player(*player)),
            crate::state::TargetRef::Object(object) => Ok(SemanticReferenceTarget::Object(
                SemanticObjectReference::Present(context.bound_object(*object)?),
            )),
            crate::state::TargetRef::Team(_) => Err(SimulationError::InvalidObservation),
        })
        .collect::<Result<Vec<_>, SimulationError>>()?;
    let entry_values = semantic_entry_answers(&history.values)?;
    Ok(Some(SemanticPendingTargets {
        ordered_triggers: Vec::new(),
        entry_values,
        entry_integers: history.integers,
        entry_defenders,
        subject,
        purpose,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        groups,
        announcement: pending_announcement(choices, closure)?,
    }))
}

pub(super) fn pending_variables(
    engine: &MagicEngine,
    context: &Context,
    closure: &mut Closure<'_>,
) -> Result<Option<SemanticPendingVariables>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::Variables { variables, choices } = &cursor.stage else {
        return Ok(None);
    };
    let entry = crate::game::resolution_evaluation::entry_integer_pending(engine);
    let bounded_draw =
        crate::game::resolution_evaluation::bounded_draws::progress(cursor).is_some();
    let bidding = crate::game::resolution_evaluation::bidding::request(cursor).is_some();
    if (!bidding && engine.decision_authority(cursor.decision_player) != Some(context.view.viewer))
        || engine.boundary_work.is_some()
        || (cursor.meta.origin != CommandOrigin::Player && !entry)
        || (cursor.evaluation.is_some()
            && !entry
            && !bidding
            && !bounded_draw
            && !crate::game::resolution_evaluation::public_discover_cast(engine, cursor)
            && crate::game::resolution_evaluation::draw_cast::instruction(engine).is_none())
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || (!cursor.object_group_selections.is_empty()
            && !crate::game::entry_exile::is_pending(engine))
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
    {
        return Ok(None);
    }
    let subject = if entry
        && engine
            .rules_query()
            .object(cursor.subject.object())
            .is_some_and(|object| matches!(object.role, crate::state::ObjectRole::Spell(_)))
    {
        SemanticPendingSubject::ResolutionSpell(context.bound_object(cursor.subject.object())?)
    } else {
        let Some(subject) = pending_subject_with_retained(cursor, context, closure)? else {
            return Ok(None);
        };
        subject
    };
    if bidding || bounded_draw || crate::game::entry_exile::is_pending(engine) {
        engine
            .validate_in_flight()
            .map_err(|_| SimulationError::InvalidObservation)?;
    }
    let prior = super::object_group_choice::bound_prior(engine, context, cursor)?;
    let history = if entry {
        engine
            .validate_in_flight()
            .map_err(|_| SimulationError::InvalidObservation)?;
        crate::game::resolution_evaluation::public_entry_history(engine, cursor)
            .map_err(|_| SimulationError::IncompleteKnowledge)?
    } else {
        crate::game::resolution_evaluation::entry_integer::EntryHistory::default()
    };
    let entry_values = semantic_entry_answers(&history.values)?;
    Ok(Some(SemanticPendingVariables {
        entry_values,
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        variables: variables.clone(),
        announcement: pending_announcement(choices, closure)?,
        mana_ability: pending_mana_ability(cursor, context)?,
        prior,
        effect_entry: entry,
        entry_integers: history.integers,
    }))
}

pub(super) fn pending_mana_ability(
    cursor: &crate::game::in_flight::InFlightAction,
    context: &Context,
) -> Result<Option<SemanticSuspendedManaAbility>, SimulationError> {
    cursor
        .mana_ability
        .as_deref()
        .map(|suspended| {
            let activation = suspended.activation;
            Ok(SemanticSuspendedManaAbility {
                next_mana_trigger: suspended.next_mana_trigger,
                activation: SemanticSelectedManaSource {
                    source: context.bound_object(activation.source)?,
                    ability_ordinal: activation.ability_ordinal,
                    mana_kind: activation.mana_kind,
                    sacrifice: activation
                        .sacrifice
                        .map(|object| context.bound_object(object))
                        .transpose()?,
                    counters_removed: activation.counters_removed,
                },
                triggered_mana: suspended
                    .triggered_mana
                    .as_ref()
                    .map(|selections| {
                        selections
                            .iter()
                            .map(|selection| {
                                Ok(SemanticTriggeredManaSelection {
                                    source: context.bound_object(selection.source)?,
                                    ability: selection.ability,
                                    amount: selection.amount,
                                    produced_kind: selection.produced_kind,
                                })
                            })
                            .collect::<Result<Vec<_>, SimulationError>>()
                    })
                    .transpose()?,
            })
        })
        .transpose()
}

/// A departed resolving ability lives in the separate public ability namespace.
/// Bind only the selected flow's exact resolver, never a historical successor.
pub(super) fn pending_subject_with_retained(
    cursor: &crate::game::in_flight::InFlightAction,
    context: &Context,
    closure: &mut Closure<'_>,
) -> Result<Option<SemanticPendingSubject>, SimulationError> {
    let engine = closure.engine;
    if let InFlightSubject::ResolutionAbility(object) = cursor.subject
        && engine.rules_query().object(object).is_none()
    {
        engine
            .validate_in_flight()
            .map_err(|_| SimulationError::InvalidObservation)?;
        let reference = engine
            .rules_query()
            .resolution_reference(object)
            .filter(|reference| engine.active_flow().stack.resolving.as_ref() == Some(reference))
            .ok_or(SimulationError::InvalidObservation)?;
        let handle = closure
            .ability(&reference)?
            .ok_or(SimulationError::InvalidObservation)?;
        return Ok(Some(SemanticPendingSubject::RetainedResolutionAbility(
            handle,
        )));
    }
    pending_subject(cursor, context)
}

pub(super) fn pending_subject(
    cursor: &crate::game::in_flight::InFlightAction,
    context: &Context,
) -> Result<Option<SemanticPendingSubject>, SimulationError> {
    Ok(Some(match cursor.subject {
        InFlightSubject::Cast(object) => match cursor.cast_face {
            Some(face) => SemanticPendingSubject::CastFace {
                source: context.bound_object(object)?,
                face,
            },
            None => SemanticPendingSubject::Cast(context.bound_object(object)?),
        },
        InFlightSubject::CastBack(object) => {
            SemanticPendingSubject::CastBack(context.bound_object(object)?)
        }
        InFlightSubject::ResolutionSpell(object) => {
            SemanticPendingSubject::ResolutionSpell(context.bound_object(object)?)
        }
        InFlightSubject::ResolutionAbility(object) => {
            SemanticPendingSubject::ResolutionAbility(context.bound_object(object)?)
        }
        InFlightSubject::ReturnEntry(object) => {
            SemanticPendingSubject::ReturnEntry(context.bound_object(object)?)
        }
        InFlightSubject::ActivatedAbility(activation) => SemanticPendingSubject::ActivatedAbility {
            source: context.bound_object(activation.source)?,
            ability_ordinal: activation.ability_ordinal,
        },
        InFlightSubject::TurnBoundary => SemanticPendingSubject::TurnBoundary,
        InFlightSubject::SpecialAction(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    }))
}

pub(super) fn pending_announcement(
    choices: &StackChoices,
    closure: &mut Closure<'_>,
) -> Result<SemanticObjectReferences, SimulationError> {
    validate_size(choices, true)?;
    Ok(SemanticObjectReferences {
        source_control_epoch: None,
        spell_is_copy: false,
        source: None,
        sneak_defender: crate::game::sneak_recipient::export_defender(
            choices.sneak_defender(),
            |reference| closure.reference(reference),
        )?,
        choices: Some(super::super::semantic_announcements::export(
            choices,
            true,
            |source| closure.reference(source),
        )?),
        paid_cost: None,
        activated: None,
        triggered: None,
        inherent: None,
        target_groups: choices
            .target_groups
            .iter()
            .map(|group| {
                group
                    .targets
                    .iter()
                    .map(|target| closure.target(target))
                    .collect()
            })
            .collect::<Result<_, _>>()?,
        ordered: choices
            .ordered_objects
            .iter()
            .map(|object| Ok(SemanticReferenceTarget::Object(closure.reference(object)?)))
            .collect::<Result<_, SimulationError>>()?,
    })
}

/// Evaluated choice cursors share one native subject type, but recipient roots
/// must distinguish a physical resolving spell from a stack ability.
pub(super) fn pending_resolution_subject(
    engine: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
    context: &Context,
) -> Result<Option<SemanticPendingSubject>, SimulationError> {
    use crate::state::ObjectRole;
    let Some(subject) = pending_subject(cursor, context)? else {
        return Ok(None);
    };
    let handle = match subject {
        SemanticPendingSubject::ResolutionAbility(handle) => handle,
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::ResolutionSpell(_)
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::CombatDeclaration
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary => return Ok(Some(subject)),
    };
    let role = &engine
        .rules_query()
        .resolution_object(cursor.subject.object())
        .ok_or(SimulationError::IncompleteKnowledge)?
        .role;
    match role {
        ObjectRole::Spell(_) => Ok(Some(SemanticPendingSubject::ResolutionSpell(handle))),
        ObjectRole::StackAbility(_) => Ok(Some(subject)),
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => Err(SimulationError::InvalidObservation),
    }
}

fn semantic_entry_answers(
    answers: &[Option<crate::state::TypedValue>],
) -> Result<Vec<Option<crate::SemanticEntryValue>>, SimulationError> {
    answers
        .iter()
        .map(|value| {
            value
                .as_ref()
                .map(|value| {
                    crate::SemanticEntryValue::from_typed(value)
                        .ok_or(SimulationError::InvalidObservation)
                })
                .transpose()
        })
        .collect()
}
