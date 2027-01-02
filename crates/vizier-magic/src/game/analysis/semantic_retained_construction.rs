//! Rebuilds retained information for an independently constructed root. The
//! caller creates each returned incarnation and moves it on through the
//! production zone transition, so production captures the retained
//! information that reconstructed effects and announcements name.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::semantic_intrinsic_costs::IntrinsicSpellCosts;
use std::cell::RefCell;

use super::{
    SemanticAbilitySnapshot, SemanticCostSource, SemanticEffectBinder, SemanticObjectReference,
    SemanticObjectReferences, SemanticObjectState, SemanticReferenceTarget,
};
use crate::state::{
    CastMethod, CounterBag, LockedCost, ObjectLocation, ObjectReference, ObjectRole, PaymentRecord,
    RulesSource, SpellState, StackAbilityState, StackChoices, TargetRef,
};
use crate::{LocalActivatedAnnouncement, MagicEngine, SemanticLocationBindings, SimulationError};
use vizier_core::{ObjectId, PlayerId};

/// Maps a retained activated ability occurrence to the stack ability it was,
/// as the local stack object `object` created by the next staged event.
/// Production selects the program and captures; the source, targets, locked
/// cost and payment bind through the caller's binder. No cost is paid and
/// nothing resolves.
///
/// # Errors
/// Rejects triggered occurrences, whose retired trigger identity a fresh root
/// does not allocate yet, missing bindings and invalid announcements.
pub fn reconstruct_ability_occurrence(
    engine: &MagicEngine,
    row: &SemanticAbilitySnapshot,
    object: ObjectId,
    binder: &mut impl SemanticEffectBinder,
) -> Result<StackAbilityState, SimulationError> {
    let references = &row.references;
    let activated = references
        .activated
        .as_ref()
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let source = binder.object(
        references
            .source
            .as_ref()
            .ok_or(SimulationError::InvalidObservation)?,
    )?;
    let (choices, cost, payment) = announcement(engine, references, binder)?;
    let ability = activated.reconstruct(
        engine,
        LocalActivatedAnnouncement {
            source,
            choices,
            cost,
            payment,
            instance: crate::game::activation::ability_instance(object),
            created_by: engine.state.next_event,
            source_tap_epoch: activated
                .source_tap_epoch
                .map(|epoch| binder.timestamp(epoch))
                .transpose()?,
            link_origin: activated
                .link_origin
                .as_ref()
                .map(|origin| binder.object(origin))
                .transpose()?,
            ninjutsu: activated
                .ninjutsu
                .as_ref()
                .map(|(defender, player)| {
                    let target = match defender {
                        SemanticReferenceTarget::Player(player) => TargetRef::Player(*player),
                        SemanticReferenceTarget::Team(_)
                        | SemanticReferenceTarget::DepartedAbility => {
                            return Err(SimulationError::InvalidObservation);
                        }
                        SemanticReferenceTarget::Object(reference) => TargetRef::Object(
                            engine
                                .rules_query()
                                .reference_object(&binder.object(reference)?)
                                .ok_or(SimulationError::IncompleteKnowledge)?
                                .id,
                        ),
                    };
                    Ok((target, *player))
                })
                .transpose()?,
        },
    )?;
    bind_source_control_epoch(engine, references, ability, binder)
}

/// Maps a triggered ability on the stack to the stack ability it is, as the
/// local stack object `object` created by the next staged event, under a
/// local trigger identity the root has already allocated. Production selects
/// the program; the source, captures, targets and payment bind through the
/// caller's binder. No triggering event is replayed.
///
/// # Errors
/// Rejects a row without a triggered identity, missing bindings and invalid
/// announcements.
pub fn reconstruct_triggered_occurrence(
    engine: &MagicEngine,
    references: &SemanticObjectReferences,
    object: ObjectId,
    trigger: crate::state::TriggerId,
    allow_unselected_modes: bool,
    binder: &mut impl SemanticEffectBinder,
) -> Result<StackAbilityState, SimulationError> {
    let triggered = references
        .triggered
        .as_ref()
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let source = binder.object(
        references
            .source
            .as_ref()
            .ok_or(SimulationError::InvalidObservation)?,
    )?;
    let (choices, cost, payment) = announcement_parts(engine, references, binder, None)?;
    let ability = triggered
        .rebind_registered_timestamp(engine, binder)?
        .reconstruct(
            engine,
            crate::LocalTriggeredAnnouncement {
                source,
                choices,
                cost,
                payment,
                instance: crate::game::activation::ability_instance(object),
                trigger,
                created_by: engine.state.next_event,
                allow_unselected_modes,
            },
            |reference| binder.object(reference),
        )?;
    bind_source_control_epoch(engine, references, ability, binder)
}

fn bind_source_control_epoch(
    engine: &MagicEngine,
    references: &SemanticObjectReferences,
    mut ability: StackAbilityState,
    binder: &mut impl SemanticEffectBinder,
) -> Result<StackAbilityState, SimulationError> {
    if let Some(epoch) = references.source_control_epoch {
        if !references.valid_source_control_shape()
            || !crate::game::program_action::records_source_control(
                engine.pack.catalog(),
                ability.program,
            )
        {
            return Err(SimulationError::InvalidObservation);
        }
        ability.source_control_epoch = Some(binder.timestamp(epoch)?);
    }
    Ok(ability)
}

/// Where and as what a local card is placed for a live row, or stands in for
/// a retained card snapshot before production moves it on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectPlacement {
    pub location: ObjectLocation,
    pub role: ObjectRole,
    pub counters: CounterBag,
    pub keyword_counter_stamps: crate::state::KeywordCounterStamps,
}

/// Maps a live row or a retained card snapshot to the placement of `witness`,
/// a local card of the same definition and owner, in one staged event. For a
/// snapshot the caller then moves the witness on, and production captures the
/// retained information. A spell's program comes from production selection;
/// its choices, cost and payment bind through the binder. Cast origin and
/// method are not graph facts, so the spell is cast normally from where the
/// witness is.
///
/// Relations are not placed here; the caller installs them once both
/// endpoints exist.
///
/// # Errors
/// Rejects another card, stack abilities, missing bindings and invalid
/// announcements. The caller restores stored designations after placement.
pub fn reconstruct_object_placement<H>(
    engine: &MagicEngine,
    row: &SemanticObjectState<H>,
    witness: ObjectId,
    locations: &SemanticLocationBindings,
    binder: &mut impl SemanticEffectBinder,
    intrinsic_self: Option<SemanticObjectReference>,
) -> Result<ObjectPlacement, SimulationError> {
    reconstruct_placement_with_owner(
        engine,
        row,
        (witness, row.owner),
        locations,
        binder,
        intrinsic_self,
    )
}

/// Plan the next placement from a visit that has a different recorded owner.
/// The history builder restores the destination's owner with the move.
pub(super) fn reconstruct_placement_with_owner<H>(
    engine: &MagicEngine,
    row: &SemanticObjectState<H>,
    witness: (ObjectId, PlayerId),
    locations: &SemanticLocationBindings,
    binder: &mut impl SemanticEffectBinder,
    intrinsic_self: Option<SemanticObjectReference>,
) -> Result<ObjectPlacement, SimulationError> {
    let (witness, expected_owner) = witness;
    let current = engine
        .rules_query()
        .object(witness)
        .ok_or(SimulationError::InvalidObservation)?;
    if engine.owner(witness) != Some(expected_owner) {
        return Err(SimulationError::InvalidObservation);
    }
    let cast_method = match &row.representation {
        crate::SemanticRowRepresentation::Known(representation) => {
            if engine.card_definition(witness) != representation.card_definition() {
                return Err(SimulationError::InvalidObservation);
            }
            representation.face.cast_method
        }
        crate::SemanticRowRepresentation::OpaqueFaceDown(value) => {
            if !matches!(
                current
                    .representation
                    .card_like()
                    .map(|card| &card.substrate),
                Some(
                    crate::state::CardSubstrate::Components { .. }
                        | crate::state::CardSubstrate::Opaque { .. }
                )
            ) {
                return Err(SimulationError::InvalidObservation);
            }
            value.cast_method
        }
    };
    let role = reconstruct_object_role(
        engine,
        row,
        Some(witness),
        current.location,
        cast_method,
        binder,
        intrinsic_self,
    )?;
    Ok(ObjectPlacement {
        location: locations.location(&row.location)?,
        role,
        counters: row.counters.clone(),
        keyword_counter_stamps: restore_keyword_counter_stamps(row, binder)?,
    })
}

pub(in crate::game::analysis) fn restore_keyword_counter_stamps<H>(
    row: &SemanticObjectState<H>,
    binder: &mut impl SemanticEffectBinder,
) -> Result<crate::state::KeywordCounterStamps, SimulationError> {
    use crate::state::keyword_counter_stamps;
    if !keyword_counter_stamps::matches_bag(&row.keyword_counter_stamps, &row.counters) {
        return Err(SimulationError::InvalidObservation);
    }
    if row.keyword_counter_stamps.is_none() {
        return Ok(None);
    }
    let entered = row
        .permanent
        .as_ref()
        .map(|permanent| binder.timestamp(permanent.battlefield_timestamp))
        .transpose()?;
    keyword_counter_stamps::map(row.keyword_counter_stamps.as_deref(), |time| {
        let time = binder.timestamp(*time)?;
        if entered.is_some_and(|entered| time < entered) {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(time)
    })
}

/// Maps only recorded role facts; an opaque cost witness has no physical
/// spell program and cannot resolve beyond its current cost boundary.
pub(in crate::game::analysis) fn reconstruct_object_role<H>(
    engine: &MagicEngine,
    row: &SemanticObjectState<H>,
    witness: Option<ObjectId>,
    cast_from: ObjectLocation,
    cast_method: Option<crate::state::RuleTag>,
    binder: &mut impl SemanticEffectBinder,
    intrinsic_self: Option<SemanticObjectReference>,
) -> Result<ObjectRole, SimulationError> {
    // Relations are the caller's: combat derives some, and the rest are
    // stored records installed once both endpoints exist.
    let references = &row.references;
    if !row.harness_is_valid()
        || !references.valid_spell_copy_shape()
        || (references.spell_is_copy
            && (row.permanent.is_some()
                || cast_from != engine.location(crate::state::ZoneKind::Stack, None)
                || !row.representation.is_spell_copy()
                || row
                    .representation
                    .known()
                    .is_none_or(|card| card.copy.is_none())))
    {
        return Err(SimulationError::InvalidObservation);
    }
    // A stack witness can come from a temporary library slot. Only the
    // original hand recorded for this cast identifies the reveal actor.
    let masked_hand = if row.representation.face_down_rule()
        == Some(crate::game::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS)
        && (row.permanent.is_some() || references.choices.is_some())
        && engine.pack.tracks_player_acts()
    {
        Some(
            row.recorded_hand(
                engine,
                crate::state::CAST_ORIGIN_DESIGNATION,
                references.choices.is_some(),
            )
            .ok_or(SimulationError::InvalidObservation)?,
        )
    } else {
        None
    };
    let role = match (&row.permanent, &references.choices) {
        (Some(permanent), None) => {
            let binder = RefCell::new(binder);
            ObjectRole::Permanent(permanent.try_map_references(
                |reference| binder.borrow_mut().object(reference),
                |time| binder.borrow_mut().timestamp(*time),
                |event| binder.borrow_mut().event(*event),
                |turn| binder.borrow_mut().turn(*turn),
            )?)
        }
        (None, Some(_)) if references.source.is_none() => {
            let profile = row
                .representation
                .known()
                .map_or_else(IntrinsicSpellCosts::default, |card| {
                    IntrinsicSpellCosts::for_card(&engine.pack, card)
                });
            let intrinsic = intrinsic_self
                .filter(|handle| {
                    references.paid_cost.as_ref().is_some_and(|paid| {
                        profile.has_self_adjustment(paid, SemanticCostSource::Object(*handle))
                    })
                })
                .zip(witness)
                .map(|(handle, witness)| (handle, witness, profile));
            let (choices, cost, payment) =
                announcement_parts(engine, references, binder, intrinsic)?;
            let cost = cost.ok_or(SimulationError::InvalidObservation)?;
            let copy_cost = || {
                let mut expected = crate::game::copy_spell_object::spell_copy_cost(&choices);
                crate::game::compleated::copy(&cost, &mut expected);
                expected
            };
            if references.spell_is_copy && (cost != copy_cost() || !payment.payments.is_empty()) {
                return Err(SimulationError::InvalidObservation);
            }
            let known = row.representation.known();
            let mutating = known.is_some_and(|card| {
                matches!(
                    card.substrate,
                    crate::state::CardSubstrate::Components { .. }
                ) && crate::game::mutate::selected_definition(
                    card.card_definition()
                        .and_then(|definition| engine.pack.default_face(definition))
                        .and_then(|face| face.mutate),
                    &choices,
                )
                .is_some()
            });
            let program = known.map_or_else(
                || {
                    witness.map_or(
                        crate::game::query_spell_program::CORE_SPELL_PROGRAM,
                        |witness| engine.spell_program_with_choices(witness, &choices),
                    )
                },
                |card| {
                    crate::game::query_spell_program::program_for_ability(
                        &engine.pack,
                        engine
                            .pack
                            .spell_ability_definition_for_face(card.face.face),
                        &choices,
                    )
                },
            );
            // Aftermath's pinned face or an explicit graveyard cast marker
            // fixes a physical spell's origin; a virtual copy was not cast.
            let cast_from = if let Some(actor) = masked_hand {
                if references.spell_is_copy
                    || cast_method
                        != Some(
                            crate::game::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS,
                        )
                {
                    return Err(SimulationError::InvalidObservation);
                }
                engine.location(crate::state::ZoneKind::Hand, Some(actor))
            } else if cast_method == Some(crate::game::cast_method::FILTERED_EXILE_CAST) {
                if references.spell_is_copy
                    || !known.is_some_and(|card| {
                        matches!(
                            card.substrate,
                            crate::state::CardSubstrate::Components { .. }
                        ) && card.copy.is_none()
                    })
                {
                    return Err(SimulationError::InvalidObservation);
                }
                engine.location(crate::state::ZoneKind::Graveyard, Some(row.owner))
            } else if cast_method == Some(crate::game::cast_method::OFFER_BOTTOM_CAST) {
                if references.spell_is_copy || known.is_none() {
                    return Err(SimulationError::InvalidObservation);
                }
                // Both the linked offer and the free grant name cards in exile.
                engine.location(crate::state::ZoneKind::Exile, None)
            } else if known.is_some_and(|card| {
                matches!(
                    card.substrate,
                    crate::state::CardSubstrate::Components { .. }
                ) && (crate::game::aftermath::has(&engine.pack, card.face.face)
                    // A granted ability is not on the face, and these
                    // markers are set by a graveyard cast alone.
                    || (engine.pack.rules_graveyard_cards()
                        && [
                            crate::game::graveyard_power_cast::HARMONIZE_CAST,
                            crate::game::escape::ESCAPE_CAST,
                            crate::game::flashback::FLASHBACK_CAST,
                            crate::game::jump_start::JUMP_START_CAST,
                            crate::game::retrace::RETRACE_CAST,
                        ]
                        .into_iter()
                        .any(|marker| cast_method == Some(marker)))
                    || (cast_method == Some(crate::game::graveyard_power_cast::HARMONIZE_CAST)
                        && engine
                            .pack
                            .catalog()
                            .face(card.face.face)
                            .is_some_and(|face| face.harmonize_cost.is_some()))
                    || (cast_method == Some(crate::game::flashback::FLASHBACK_CAST)
                        && engine
                            .pack
                            .catalog()
                            .face(card.face.face)
                            .is_some_and(|face| face.flashback_cost.is_some()))
                    || (cast_method == Some(crate::game::escape::ESCAPE_CAST)
                        && engine
                            .pack
                            .catalog()
                            .face(card.face.face)
                            .is_some_and(|face| face.escape.is_some()))
                    || (cast_method == Some(crate::game::jump_start::JUMP_START_CAST)
                        && crate::game::jump_start::has(&engine.pack, card.face.face))
                    || (cast_method
                        == Some(crate::game::graveyard_discard::GRAVEYARD_DISCARD_CAST)
                        && crate::game::graveyard_discard::has(&engine.pack, card.face.face))
                    || (cast_method == Some(crate::game::retrace::RETRACE_CAST)
                        && crate::game::retrace::has(&engine.pack, card.face.face)))
            }) {
                engine.location(crate::state::ZoneKind::Graveyard, Some(row.owner))
            } else if cast_method == Some(crate::game::madness::MADNESS_CAST)
                && !references.spell_is_copy
                && known.is_some_and(|card| {
                    engine
                        .pack
                        .catalog()
                        .face(card.face.face)
                        .is_some_and(|face| face.madness_cost.is_some())
                })
            {
                // Rule 702.35a fixes this origin even after the trigger retires.
                engine.location(crate::state::ZoneKind::Exile, None)
            } else if let Some(actor) =
                // Stated for the current controller, who can have taken the
                // spell from its caster.
                row.recorded_hand(
                    engine,
                    crate::game::cast_record::STATED_CAST_ORIGIN,
                    false,
                )
            {
                engine.location(crate::state::ZoneKind::Hand, Some(actor))
            } else {
                unstated_origin(engine, cast_from, references.spell_is_copy)
            };
            ObjectRole::Spell(vizier_core::Shared::new(SpellState {
                controller: row
                    .characteristics
                    .controller
                    .ok_or(SimulationError::InvalidObservation)?,
                cast_from,
                cast_via: if references.spell_is_copy {
                    CastMethod::Copy
                } else if mutating {
                    CastMethod::Alternative(crate::game::mutate::MUTATE_CAST)
                } else if choices.prowl == crate::state::ProwlCost::Paid {
                    CastMethod::Alternative(crate::game::prowl::RULE)
                } else if choices.freerunning == crate::state::FreerunningCost::Paid {
                    CastMethod::Alternative(crate::game::freerunning::RULE)
                } else if choices.blitzed == crate::state::BlitzCost::Paid {
                    CastMethod::Alternative(crate::game::blitz::BLITZ_CAST)
                } else if choices.web_slinging {
                    CastMethod::Alternative(crate::game::web_slinging::RULE)
                } else if choices.sneak.is_some() {
                    CastMethod::Alternative(crate::game::sneak::SNEAK_CAST)
                } else if let Some(method) = cast_method {
                    CastMethod::Alternative(method)
                } else if retained_cleave(&engine.pack, known, &choices) {
                    CastMethod::Alternative(crate::game::casting_form::CLEAVE_CAST)
                } else {
                    CastMethod::Normal
                },
                program,
                choices,
                cost,
                payment,
                cast_event: engine.state.next_event,
            }))
        }
        (None, None) if references.source.is_none() => ObjectRole::ZoneCard,
        (Some(_), Some(_)) | (None, Some(_) | None) => {
            return Err(SimulationError::InvalidObservation);
        }
    };
    Ok(role)
}

/// The origin of a cast that the row does not name. `placed` is the zone of
/// the card that stands for the spell. Where a row states each cast from a
/// hand, a row without that statement was cast from another zone, and the
/// command zone stands for it: no test of an origin names that zone.
fn unstated_origin(engine: &MagicEngine, placed: ObjectLocation, copy: bool) -> ObjectLocation {
    let hand = engine
        .rules_query()
        .active_game()
        .regions
        .get(placed.region)
        .is_some_and(|region| region.kind == crate::state::ZoneKind::Hand);
    if hand && !copy && engine.pack.records_cast_origins() {
        engine.location(crate::state::ZoneKind::Command, None)
    } else {
        placed
    }
}

/// A paid Cleave casting form is a public mode of the known spell face.
/// A face-down spell and a competing alternative cost do not prove this form.
fn retained_cleave(
    pack: &crate::CardPack,
    known: Option<&crate::SemanticCardRepresentation>,
    choices: &StackChoices,
) -> bool {
    cleave_announcement(choices)
        && known.is_some_and(|card| {
            card.face.face_down.is_none()
                && card.copy.is_none()
                && matches!(
                    card.substrate,
                    crate::state::CardSubstrate::Components { .. }
                )
                && pack
                    .spell_ability_definition_for_face(card.face.face)
                    .and_then(|ability| ability.mode_choice.as_ref())
                    .is_some_and(|choice| choice.cleave.is_some())
        })
}

fn cleave_announcement(choices: &StackChoices) -> bool {
    use crate::state::{DashCost, FreerunningCost, ModeId, ProwlCost, SpectacleCost, WarpCost};
    choices.modes == [ModeId(2)]
        && choices.collect_evidence().is_none()
        && choices.offered.is_none()
        && choices.prowl != ProwlCost::Paid
        && choices.freerunning != FreerunningCost::Paid
        && choices.spectacle != SpectacleCost::Paid
        && choices.dashed != DashCost::Paid
        && choices.warped != WarpCost::Paid
}

/// Binds an announcement's choices, locked cost and payment.
fn announcement(
    engine: &MagicEngine,
    references: &SemanticObjectReferences,
    binder: &mut impl SemanticEffectBinder,
) -> Result<(StackChoices, LockedCost, PaymentRecord), SimulationError> {
    let (choices, cost, payment) = announcement_parts(engine, references, binder, None)?;
    Ok((
        choices,
        cost.ok_or(SimulationError::InvalidObservation)?,
        payment,
    ))
}

/// Binds an announcement's choices, optional locked cost and payment.
fn announcement_parts(
    engine: &MagicEngine,
    references: &SemanticObjectReferences,
    binder: &mut impl SemanticEffectBinder,
    intrinsic_self: Option<(SemanticObjectReference, ObjectId, IntrinsicSpellCosts)>,
) -> Result<(StackChoices, Option<LockedCost>, PaymentRecord), SimulationError> {
    let binder = RefCell::new(binder);
    let choices = references
        .choices
        .as_ref()
        .ok_or(SimulationError::InvalidObservation)?
        .reconstruct(
            references,
            |target| {
                Ok(match *target {
                    SemanticReferenceTarget::Player(player) => TargetRef::Player(player),
                    SemanticReferenceTarget::Team(team) => TargetRef::Team(team),
                    SemanticReferenceTarget::DepartedAbility => {
                        TargetRef::Object(crate::state::DEPARTED_ABILITY_TARGET)
                    }
                    SemanticReferenceTarget::Object(reference) => {
                        let local = binder.borrow_mut().object(&reference)?;
                        TargetRef::Object(incarnation(engine, &local)?)
                    }
                })
            },
            |reference| binder.borrow_mut().object(reference),
        )?;
    let paid = references
        .paid_cost
        .as_ref()
        .ok_or(SimulationError::InvalidObservation)?;
    let (cost, payment) = if let Some((handle, witness, profile)) = intrinsic_self {
        paid.reconstruct_spell_intrinsic(
            SemanticCostSource::Object(handle),
            &RulesSource::Object(ObjectReference::Live(witness)),
            profile,
            |source| binder.borrow_mut().source(source),
            |event| binder.borrow_mut().event(*event),
        )?
    } else {
        paid.reconstruct(
            |source| binder.borrow_mut().source(source),
            |event| binder.borrow_mut().event(*event),
        )?
    };
    Ok((choices, cost, payment))
}

/// A target names an incarnation, even one known only by retained information.
fn incarnation(
    engine: &MagicEngine,
    reference: &ObjectReference,
) -> Result<ObjectId, SimulationError> {
    match reference {
        ObjectReference::Live(object) => Ok(*object),
        ObjectReference::LastKnown(id) => engine
            .rules_query()
            .last_known(*id)
            .map(|snapshot| snapshot.object.id)
            .ok_or(SimulationError::IncompleteKnowledge),
    }
}

#[cfg(test)]
mod cleave_tests {
    use super::cleave_announcement;
    use crate::state::{DashCost, ModeId, StackChoices, VariableId};

    #[test]
    fn cleave_restoration_requires_its_single_mode_and_no_prior_cost() {
        let mut choices = StackChoices::default();
        assert!(!cleave_announcement(&choices));
        choices.modes.push(ModeId(1));
        assert!(!cleave_announcement(&choices));
        choices.modes = vec![ModeId(2)];
        assert!(cleave_announcement(&choices));
        choices.variables.insert(VariableId(0), 0.into());
        assert!(cleave_announcement(&choices));
        choices.dashed = DashCost::Paid;
        assert!(!cleave_announcement(&choices));
        choices.dashed = DashCost::Unpaid;
        choices.modes.push(ModeId(1));
        assert!(!cleave_announcement(&choices));
    }
}
