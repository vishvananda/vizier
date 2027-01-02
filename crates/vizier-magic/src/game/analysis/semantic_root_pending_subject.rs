//! Cast subjects use the recipient identity and the pinned content face.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    AbilityActivation, AnalysisHandle, BTreeMap, InFlightAction, InFlightSubject, MagicEngine,
    ObjectId, SemanticPendingSubject, SemanticReferenceGraph, SimulationError,
};

pub(super) fn restore_subject(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    subject: SemanticPendingSubject,
) -> Result<InFlightSubject, SimulationError> {
    use SimulationError as Error;
    if let SemanticPendingSubject::RetainedResolutionAbility(handle) = subject {
        if graph.resolving != Some(crate::SemanticResolvingReference::Ability(handle))
            || !graph
                .ability_snapshots
                .iter()
                .any(|row| row.handle == handle)
        {
            return Err(Error::InvalidObservation);
        }
        let Some(crate::state::ObjectReference::LastKnown(known)) =
            engine.active_flow().stack.resolving.as_ref()
        else {
            return Err(Error::InvalidObservation);
        };
        let query = engine.rules_query();
        let row = query.last_known(*known).ok_or(Error::InvalidObservation)?;
        if !matches!(row.object.role, crate::state::ObjectRole::StackAbility(_))
            || query.resolution_ability(row.object.id).is_none()
        {
            return Err(Error::InvalidObservation);
        }
        return Ok(InFlightSubject::ResolutionAbility(row.object.id));
    }
    // Production cursor validation still checks that the actor owns the card.
    let bound_commander_cast = |handle| {
        graph
            .commander_cast_sources()
            .any(|card| card.handle == handle)
    };
    // A returning card waits face up in its exile zone.
    let exiled = |handle| {
        graph.zones.iter().any(|zone| {
            graph.locations.regions.iter().any(|region| {
                region.handle == zone.location.region
                    && region.configuration.kind == crate::state::ZoneKind::Exile
            }) && zone.cards.iter().any(|card| card.handle == handle)
        })
    };
    let (handle, bound) = match subject {
        SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => {
            return Err(Error::InvalidObservation);
        }
        SemanticPendingSubject::ReturnEntry(handle) => (handle, exiled(handle)),
        SemanticPendingSubject::Cast(handle) => (
            handle,
            bound_commander_cast(handle)
                || graph.announced_library_casts().iter().any(|(source, _, back)| *source == handle && !back)
                || graph
                .recipient_hand
                .iter()
                .any(|card| card.handle == handle)
                || graph
                    .visible_other_hands
                    .iter()
                    .any(|card| card.handle == handle)
                // Binding a public card does not supply cast permission.
                // The reconstructed cursor must pass the production subject
                // validator using pinned flashback or exact exile rights.
                || graph.zones.iter().any(|zone| {
                    graph.locations.regions.iter().any(|region| {
                        region.handle == zone.location.region
                            && matches!(
                                region.configuration.kind,
                                crate::state::ZoneKind::Graveyard | crate::state::ZoneKind::Exile
                            )
                    }) && zone.cards.iter().any(|card| card.handle == handle)
                }),
        ),
        SemanticPendingSubject::CastFace { source: handle, .. } => (
            handle,
            bound_commander_cast(handle)
                || graph
                .recipient_hand
                .iter()
                .any(|card| card.handle == handle)
                || graph
                    .visible_other_hands
                    .iter()
                    .any(|card| card.handle == handle)
                || graph
                    .announced_library_casts()
                    .iter()
                    .any(|(source, _, _)| *source == handle)
                || graph.zones.iter().any(|zone| {
                    graph.locations.regions.iter().any(|region| {
                        region.handle == zone.location.region
                            && matches!(
                                region.configuration.kind,
                                crate::state::ZoneKind::Graveyard | crate::state::ZoneKind::Exile
                            )
                    }) && zone.cards.iter().any(|card| card.handle == handle)
                }),
        ),
        SemanticPendingSubject::CastBack(handle) => (
            handle,
            bound_commander_cast(handle)
                || graph.announced_library_casts().iter().any(|(source, _, back)| *source == handle && *back)
                || graph.recipient_hand.iter().any(|card| card.handle == handle)
                || graph.visible_other_hands.iter().any(|card| card.handle == handle)
                || graph.draw_cast_source.as_ref().is_some_and(|source| {
                    !source.copied && source.selected == Some(handle)
                })
                // A grant can name the back spell face of a card in exile.
                // Bind only the exact card that the restored grant permits.
                || exiled(handle) && bindings.get(&handle).is_some_and(|object| {
                    crate::game::play_grant::may_cast(engine, graph.viewer, *object, true)
                })
                // Production validation separately checks the disturb permission.
                || graph.zones.iter().any(|zone| {
                    graph.locations.regions.iter().any(|region| {
                        region.handle == zone.location.region
                            && region.configuration.kind == crate::state::ZoneKind::Graveyard
                    }) && zone.cards.iter().any(|card| card.handle == handle)
                }),
        ),
        SemanticPendingSubject::ResolutionSpell(handle) => (
            handle,
            graph
                .stack
                .iter()
                .any(|entry| entry.object == handle && entry.spell.is_some()),
        ),
        SemanticPendingSubject::ResolutionAbility(handle) => (
            handle,
            graph.stack.iter().any(|entry| {
                entry.object == handle
                    && (entry.spell.is_none()
                        || entry
                            .spell
                            .as_ref()
                            .and_then(|row| row.representation.card_definition())
                            .and_then(|card| engine.pack.spell_ability_definition(card))
                            .is_some_and(|definition| {
                                vizier_content_magic::is_discover_procedure(
                                    engine.pack.catalog(),
                                    definition,
                                ) || (graph.pending_targets.as_ref().is_some_and(|choice| {
                                    // A spell that waits in one of its modes
                                    // for the targets of a copy.
                                    choice.subject == subject
                                        && choice.purpose == crate::SemanticTargetChoicePurpose::Targets
                                }) && a_mode_copies(engine, definition))
                                    || definition
                                    .programs
                                    .resolution
                                    .and_then(|id| engine.pack.catalog().program(id))
                                    .is_some_and(|program| {
                                        vizier_content_magic::cipher_program::decode_encoding_prefix(
                                            program,
                                        )
                                        .is_some()
                                            // A spell's resolver can wait for a player to
                                            // select objects. The group importer rebuilds the
                                            // instruction and validates the exact candidates.
                                            || (graph.pending_object_group.as_ref().is_some_and(|choice| {
                                                    choice.subject == subject
                                                    && choice.kind == crate::ObjectGroupChoiceKind::LibrarySelection
                                                }) && program.required_capabilities.contains(
                                                   &vizier_rules::Capability::CoreAction(
                                                       vizier_rules::ActionKind::PlayersObjectSelection,
                                                   ),
                                                ))
                                            // A spell that copies a spell, or
                                            // changes its targets, asks for them
                                            // before its later instructions.
                                            || (graph.pending_targets.as_ref().is_some_and(|choice| {
                                                choice.subject == subject
                                                    && choice.purpose == crate::SemanticTargetChoicePurpose::Targets
                                            }) && [
                                                vizier_rules::ActionKind::CopyStackObject,
                                                vizier_rules::ActionKind::RetargetStackObject,
                                            ]
                                            .into_iter()
                                            .any(|kind| program.required_capabilities.contains(
                                                &vizier_rules::Capability::CoreAction(kind),
                                            )))
                                            // Its controller divides counters
                                            // while the spell resolves.
                                            || (graph.pending_targets.as_ref().is_some_and(|choice| {
                                                choice.subject == subject
                                                    && choice.purpose == crate::SemanticTargetChoicePurpose::CounterDistribution
                                            }) && program.required_capabilities.contains(
                                                &vizier_rules::Capability::CoreAction(
                                                    vizier_rules::ActionKind::DistributeCopiedCounterKinds,
                                                ),
                                            ))
                                            || program.required_capabilities.contains(
                                                &vizier_rules::Capability::CoreAction(
                                                    vizier_rules::ActionKind::DistributeCountersAtResolution,
                                                ),
                                            )
                                            || (graph.bidding.is_some() && program.required_capabilities.contains(
                                                &vizier_rules::Capability::CoreAction(vizier_rules::ActionKind::ConductBidding),
                                            ))
                                            || (graph.bounded_draw_progress.is_some()
                                                && vizier_content_magic::bounded_player_draws::decode(program).is_some())
                                    })
                            }))
            }),
        ),
        SemanticPendingSubject::ActivatedAbility { source, .. } => (
            source,
            graph.battlefield.iter().any(|row| row.handle == source)
                || graph
                    .recipient_hand
                    .iter()
                    .any(|card| card.handle == source)
                // An emblem's abilities are activated from the command zone.
                || graph.zones.iter().any(|zone| {
                    zone.cards.iter().any(|row| row.handle == source)
                        || zone.emblems.iter().any(|row| row.handle == source)
                }),
        ),
    };
    if !bound {
        return Err(Error::InvalidObservation);
    }
    let object = *bindings.get(&handle).ok_or(Error::InvalidObservation)?;
    Ok(match subject {
        SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => {
            return Err(Error::InvalidObservation);
        }
        SemanticPendingSubject::Cast(_) | SemanticPendingSubject::CastFace { .. } => {
            InFlightSubject::Cast(object)
        }
        SemanticPendingSubject::CastBack(_) => InFlightSubject::CastBack(object),
        SemanticPendingSubject::ResolutionSpell(_) => InFlightSubject::ResolutionSpell(object),
        SemanticPendingSubject::ResolutionAbility(_) => InFlightSubject::ResolutionAbility(object),
        SemanticPendingSubject::ReturnEntry(_) => InFlightSubject::ReturnEntry(object),
        SemanticPendingSubject::ActivatedAbility {
            ability_ordinal, ..
        } => InFlightSubject::ActivatedAbility(AbilityActivation {
            source: object,
            ability_ordinal,
        }),
    })
}

/// The cursor subject of an entry question. The resolver of a spell waits as
/// a resolution ability, except in the procedures that ask as the spell.
pub(super) fn entry_question_subject(
    engine: &MagicEngine,
    subject: InFlightSubject,
) -> InFlightSubject {
    match subject {
        InFlightSubject::ResolutionSpell(object) | InFlightSubject::ResolutionAbility(object) => {
            if crate::game::linked_exile::entry::returns(engine, object) {
                InFlightSubject::ReturnEntry(object)
            } else if crate::game::tribute::applicable(engine, object)
                || crate::game::each_player_put_permanent::is_spell(engine, object)
            {
                InFlightSubject::ResolutionSpell(object)
            } else {
                InFlightSubject::ResolutionAbility(object)
            }
        }
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::OpeningHand => subject,
    }
}

pub(super) fn restore_cast_form(
    engine: &MagicEngine,
    cursor: &mut InFlightAction,
    subject: SemanticPendingSubject,
) -> Result<(), SimulationError> {
    use crate::game::resolution_evaluation::draw_cast;

    match subject {
        SemanticPendingSubject::CastFace { face, .. } => {
            let definition = engine
                .card_definition(cursor.subject.object())
                .ok_or(SimulationError::InvalidObservation)?;
            if engine.pack.split_half(definition, face) != Some(face)
                && engine.selected_spell_face(cursor.subject.object()) != Some(face)
            {
                return Err(SimulationError::InvalidObservation);
            }
            cursor.cast_face = Some(face);
        }
        SemanticPendingSubject::CastBack(_) => {
            let definition = engine
                .card_definition(cursor.subject.object())
                .ok_or(SimulationError::InvalidObservation)?;
            if engine.pack.cast_back_face(definition).is_none() {
                return Err(SimulationError::InvalidObservation);
            }
        }
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::ResolutionSpell(_)
        | SemanticPendingSubject::ResolutionAbility(_)
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => {}
    }
    if let Some(request) = draw_cast::instruction(engine)
        && matches!(
            cursor.subject,
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
        )
    {
        let prior = engine
            .in_flight
            .as_ref()
            .ok_or(SimulationError::InvalidObservation)?;
        if draw_cast::chooses_face(engine)
            && (prior.meta.player != cursor.meta.player
                || draw_cast::cast_context(engine, cursor.subject.object(), request.player)
                    .is_none())
        {
            return Err(SimulationError::InvalidObservation);
        }
        cursor.evaluation.clone_from(&prior.evaluation);
    }
    cursor.refresh_hash();
    Ok(())
}

/// Whether a mode of the definition copies an object on the stack.
fn a_mode_copies(
    engine: &MagicEngine,
    definition: &vizier_content_magic::AbilityDefinition,
) -> bool {
    definition.mode_choice.as_ref().is_some_and(|choice| {
        choice.modes.iter().any(|mode| {
            engine
                .pack
                .catalog()
                .program(mode.program)
                .is_some_and(|program| {
                    program
                        .required_capabilities
                        .contains(&vizier_rules::Capability::CoreAction(
                            vizier_rules::ActionKind::CopyStackObject,
                        ))
                })
        })
    })
}
