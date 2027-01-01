//! Instance-local casting elections, shared by conspire, replicate and squad.
//! Historical replicate field/action names remain wire compatible; typed captures distinguish the costs.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    CommandRejection, EngineFault, MagicEngine, MagicOutcome, in_flight::InFlightSubject,
    query::RulesQuery,
};
use crate::state::{
    LastKnownId, MagicCost as _, ObjectReference, ObjectRole, ObjectState, StackChoices,
};
use vizier_content_magic::{
    AbilityDefId, ActivationSourceDisposition, AdditionalCostDefinition, CostExprId, TriggerCapture,
};

pub(super) fn face(
    engine: &MagicEngine,
    subject: InFlightSubject,
) -> Option<&vizier_content_magic::FaceDefinition> {
    let id = match subject {
        InFlightSubject::Cast(object) if engine.chose_adventure_face(object) => {
            super::adventure_layout::spell_face(&engine.pack, engine.card_definition(object)?)?
        }
        InFlightSubject::Cast(object) => engine.selected_spell_face(object)?,
        InFlightSubject::CastBack(object) => engine
            .pack
            .cast_back_face(engine.card_definition(object)?)?,
        InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::SpecialAction(_) => return None,
    };
    engine.pack.catalog().face(id)
}

#[path = "replicate_energy.rs"]
pub(super) mod energy;

enum CastingCost {
    /// The least power, and the number of instances that rules give.
    Casualty(u16, u32),
    Conspire(u32),
    Energy(u16),
    Flash(vizier_content_magic::ManaCostExpr),
    Repeated(vizier_content_magic::SquadCost<CostExprId>),
}

fn cost(engine: &MagicEngine, subject: InFlightSubject, id: AbilityDefId) -> Option<CastingCost> {
    let face = face(engine, subject)?;
    let conspire_limit = super::conspire_grant::limit(engine, subject, id);
    if conspire_limit > 0 {
        return Some(CastingCost::Conspire(conspire_limit));
    }
    // A rule can give a spell the ability; `available` holds its test.
    if !face.abilities.contains(&id)
        && !super::replicate_grant::is_replicate(engine.pack.catalog(), id)
    {
        return None;
    }
    if let Some(mana) = super::paid_flash::cost(engine, subject, id) {
        return Some(CastingCost::Flash(mana.clone()));
    }
    match engine
        .pack
        .catalog()
        .ability(id)?
        .trigger
        .as_ref()?
        .captures
        .as_slice()
    {
        [TriggerCapture::ReplicatePayments(vizier_content_magic::ReplicateCost::Mana(cost))] => {
            Some(CastingCost::Repeated(
                vizier_content_magic::SquadCost::Mana(*cost),
            ))
        }
        [TriggerCapture::ReplicatePayments(vizier_content_magic::ReplicateCost::Energy(count))] => {
            Some(CastingCost::Energy(*count))
        }
        [TriggerCapture::ReplicatePayments(vizier_content_magic::ReplicateCost::SpellMana)] => {
            // An object with no mana cost cannot be paid for (rule 118.6).
            let symbols = &engine.pack.catalog().cost(face.mana_cost)?.symbols;
            (!symbols.is_empty()).then_some(CastingCost::Repeated(
                vizier_content_magic::SquadCost::Mana(face.mana_cost),
            ))
        }
        [
            TriggerCapture::ReplicatePayments(vizier_content_magic::ReplicateCost::Casualty(power)),
        ] => {
            let instances = super::replicate_grant::grants(engine, subject)
                .iter()
                .filter(|granted| **granted == id)
                .count();
            (instances > 0).then(|| {
                CastingCost::Casualty(*power, u32::try_from(instances).unwrap_or(u32::MAX))
            })
        }
        [TriggerCapture::SquadPayments(cost)] => Some(CastingCost::Repeated(*cost)),
        _ => None,
    }
}

/// The creatures that the caster could sacrifice for a casualty of `power`.
/// One pass over the battlefield.
fn casualty_creatures(engine: &MagicEngine, power: u16) -> u32 {
    let Some(player) = engine
        .in_flight
        .as_ref()
        .map(|cursor| cursor.decision_player)
    else {
        return 0;
    };
    let battlefield = engine.location(crate::state::ZoneKind::Battlefield, None);
    let count = engine
        .objects_in(battlefield)
        .iter()
        .filter(|object| super::casualty::matches(engine, player, power, **object))
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

pub(super) fn available(engine: &MagicEngine, subject: InFlightSubject) -> Vec<AbilityDefId> {
    let Some(face) = face(engine, subject) else {
        return Vec::new();
    };
    face.abilities
        .iter()
        .copied()
        .chain(super::conspire_grant::grants(engine, subject))
        .chain(super::replicate_grant::grants(engine, subject))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .filter(|id| cost(engine, subject, *id).is_some())
        .filter(|id| {
            let count = engine
                .in_flight
                .as_ref()
                .and_then(|cursor| {
                    if let super::in_flight::InFlightStage::Payment(choices) = &cursor.stage {
                        choices.replicate_payments().get(id).copied()
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            count
                < match cost(engine, subject, *id) {
                    Some(CastingCost::Conspire(limit)) => limit,
                    Some(CastingCost::Casualty(power, instances)) => {
                        instances.min(casualty_creatures(engine, power))
                    }
                    Some(CastingCost::Flash(_)) => 1,
                    Some(CastingCost::Repeated(_) | CastingCost::Energy(_)) => {
                        u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                    }
                    None => 0,
                }
        })
        .collect()
}

pub(super) fn elect(
    engine: &mut MagicEngine,
    subject: InFlightSubject,
    ability: AbilityDefId,
) -> MagicOutcome {
    if !available(engine, subject).contains(&ability) {
        return super::command::rejected(CommandRejection::IllegalPaymentDecision);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return super::command::rejected(CommandRejection::IllegalPaymentDecision);
    };
    let super::in_flight::InFlightStage::Payment(choices) = &cursor.stage else {
        return super::command::rejected(CommandRejection::IllegalPaymentDecision);
    };
    let mut prospective = choices.clone();
    let count = prospective
        .extras_mut()
        .replicate_payments
        .entry(ability)
        .or_default();
    *count += 1;
    if energy::plan(engine, cursor.decision_player, subject, &prospective, &[]).is_none() {
        return super::command::rejected(CommandRejection::IllegalPaymentDecision);
    }
    if engine
        .spell_payment_options_with_static_modifiers(subject, &prospective)
        .is_none()
    {
        return super::command::rejected(CommandRejection::IllegalPaymentDecision);
    }
    let Some(cursor) = engine.in_flight.as_mut() else {
        return super::command::rejected(CommandRejection::IllegalPaymentDecision);
    };
    if let Err(error) = cursor.record_replicate(ability) {
        return super::command::faulted(error);
    }
    engine.pending_payment().map_or_else(
        || super::command::faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}

/// Adds the parts that the elected replicate and squad costs take beside
/// their mana, once for each payment (rules 702.56a and 702.157a). The work
/// is linear in the payments, which the bounded item limit caps.
pub(super) fn append_parts(
    engine: &MagicEngine,
    choices: &StackChoices,
    costs: &mut Vec<AdditionalCostDefinition>,
) -> Option<()> {
    for (id, count) in choices.replicate_payments() {
        // Only the trigger of a replicate or squad cost has parts.
        let times = u16::try_from(*count)
            .ok()
            .filter(|times| *times <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)?;
        let ability = engine.pack.catalog().ability(*id)?;
        for part in &ability.additional_costs {
            repeated(part, times, costs)?;
        }
        if let Some(trigger) = &ability.trigger
            && let [
                TriggerCapture::ReplicatePayments(vizier_content_magic::ReplicateCost::Casualty(
                    power,
                )),
            ] = trigger.captures.as_slice()
        {
            costs.extend(std::iter::repeat_n(
                AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(*power),
                usize::from(times),
            ));
        }
    }
    Some(())
}

/// Whether the retained card `id` is one that the elected squad costs of this
/// spell discarded. The announcement is public and a discarded card goes to
/// the graveyard face up (rule 404.2). Every chosen object must be one of
/// these discards.
pub(super) fn paid_discard(engine: &MagicEngine, object: &ObjectState, id: LastKnownId) -> bool {
    let ObjectRole::Spell(spell) = &object.role else {
        return false;
    };
    let mandatory = object
        .representation
        .card_like()
        .and_then(|card| {
            engine
                .pack
                .spell_ability_definition_for_face(card.face.face)
        })
        .is_some_and(|definition| !definition.additional_costs.is_empty());
    let mut parts = Vec::new();
    if mandatory || append_parts(engine, &spell.choices, &mut parts).is_none() {
        return false;
    }
    let selected = &spell.choices.ordered_objects;
    selected.len() == parts.len()
        && parts
            .iter()
            .all(|part| *part == AdditionalCostDefinition::DiscardChosenCard)
        && spell
            .cost
            .additional_object_cost_group_count(ActivationSourceDisposition::None)
            == Some(selected.len())
        && selected.contains(&ObjectReference::LastKnown(id))
        && selected.iter().enumerate().all(|(index, reference)| {
            matches!(reference, ObjectReference::LastKnown(_))
                && !selected[..index].contains(reference)
        })
}

/// `part` paid `times` times. `None` for a part that has no such form.
fn repeated(
    part: &AdditionalCostDefinition,
    times: u16,
    costs: &mut Vec<AdditionalCostDefinition>,
) -> Option<()> {
    if let AdditionalCostDefinition::TapPermanent(predicate) = part {
        costs.push(AdditionalCostDefinition::TapPermanentCount {
            count: times,
            predicate: predicate.clone(),
        });
    } else if let AdditionalCostDefinition::TapPermanentCount { count, predicate } = part {
        costs.push(AdditionalCostDefinition::TapPermanentCount {
            count: count.checked_mul(times)?,
            predicate: predicate.clone(),
        });
    } else if let AdditionalCostDefinition::DiscardChosenCard = part {
        costs.extend(std::iter::repeat_n(part.clone(), usize::from(times)));
    } else {
        return None;
    }
    Some(())
}

pub(super) fn add_costs(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    mut options: Vec<crate::cardpack::CostPaymentOption>,
) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
    let timing_choices = super::paid_flash::timing_choices(engine, subject, choices);
    let choices = timing_choices.as_ref();
    super::conspire::tap_count(engine, subject, choices)?;
    subject_exile_count(engine, subject, choices)?;
    for (id, count) in choices.replicate_payments() {
        if *count == 0 || *count > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return None;
        }
        let added = match cost(engine, subject, *id)? {
            CastingCost::Flash(mana) => {
                if *count != 1 {
                    return None;
                }
                crate::CardPack::mana_expression_payment_options(&mana, &choices.variables)?
            }
            CastingCost::Repeated(vizier_content_magic::SquadCost::Mana(cost)) => engine
                .pack
                .locked_cost_payment_options(cost, &choices.variables)?,
            CastingCost::Energy(_)
            | CastingCost::Casualty(..)
            | CastingCost::Conspire(_)
            | CastingCost::Repeated(vizier_content_magic::SquadCost::ExileGraveyard(_)) => continue,
        };
        // Bound the Cartesian product before allocating it. Alternative choices
        // remain independent; refusal is the existing finite payment work bound.
        let alternatives = added
            .len()
            .checked_pow(*count)?
            .checked_mul(options.len())?;
        if alternatives > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return None;
        }
        options = crate::cardpack::CostPaymentOption::repeat(options, &added, *count);
    }
    Some(options)
}

pub(super) fn captured_count(
    query: RulesQuery<'_>,
    ability: AbilityDefId,
    source: &ObjectReference,
) -> Result<u32, EngineFault> {
    let object = query
        .reference_object(source)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let ObjectRole::Spell(spell) = &object.role else {
        return Err(EngineFault::ProgramEvaluation);
    };
    Ok(spell
        .choices
        .replicate_payments()
        .get(&ability)
        .copied()
        .unwrap_or(0))
}

#[cfg(test)]
#[path = "squad_cost_bounds_tests.rs"]
pub(in crate::game) mod squad_bounds;

#[cfg(test)]
#[path = "replicate_tests.rs"]
pub(in crate::game) mod tests;

/// Sum squad exile costs across independent instances on the pinned face.
pub(in crate::game) fn exile_count(
    engine: &MagicEngine,
    face: vizier_content_magic::FaceDefId,
    choices: &StackChoices,
) -> Option<u16> {
    let mut total = 0_u16;
    for (id, count) in choices.replicate_payments() {
        if *count == 0
            || *count > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            || (!engine.pack.catalog().face(face)?.abilities.contains(id)
                && !super::conspire_grant::is_conspire(engine.pack.catalog(), *id)
                && !super::replicate_grant::is_replicate(engine.pack.catalog(), *id))
        {
            return None;
        }
        if super::paid_flash::face_cost(engine, face, *id).is_some() {
            if *count != 1 {
                return None;
            }
            continue;
        }
        let capture = engine
            .pack
            .catalog()
            .ability(*id)?
            .trigger
            .as_ref()?
            .captures
            .as_slice();
        let [capture] = capture else {
            return None;
        };
        match capture {
            TriggerCapture::SquadPayments(vizier_content_magic::SquadCost::ExileGraveyard(
                each,
            )) => {
                total = total.checked_add(each.checked_mul(u16::try_from(*count).ok()?)?)?;
            }
            TriggerCapture::ConspirePaid
            | TriggerCapture::ReplicatePayments(_)
            | TriggerCapture::SquadPayments(vizier_content_magic::SquadCost::Mana(_)) => {}
            TriggerCapture::PaidCounterAmount
            | TriggerCapture::SourceCastFromHand
            | TriggerCapture::ZoneChangePredecessor
            | TriggerCapture::TimesKicked
            | TriggerCapture::ExploitedBySource
            | TriggerCapture::ActivatedStackAbility
            | TriggerCapture::ActivatedObject
            | TriggerCapture::SourceZoneChangeSuccessor
            | TriggerCapture::ZoneChangeSuccessor
            | TriggerCapture::ActivePlayerUntappedLandsAtTurnStart
            | TriggerCapture::DamagedBySourceThisTurnDied
            | TriggerCapture::LifeLost
            | TriggerCapture::LifeGained
            | TriggerCapture::DefendingPlayer
            | TriggerCapture::GiftRecipient
            | TriggerCapture::PriorSpellsCastThisTurn
            | TriggerCapture::PriorQualifiedCasts(_)
            | TriggerCapture::SpellManaSpent
            | TriggerCapture::SpellColorsSpent
            | TriggerCapture::SpellColoredManaSpent
            | TriggerCapture::DamageRecipientObject
            | TriggerCapture::StepAttachedObject
            | TriggerCapture::BattlefieldEntryActor
            | TriggerCapture::DrawingPlayer
            | TriggerCapture::BattlefieldEntryController
            | TriggerCapture::DiscardCauseController
            | TriggerCapture::DiscardingPlayer
            | TriggerCapture::SpellCaster
            | TriggerCapture::AttackingPlayer
            | TriggerCapture::EventMembers
            | TriggerCapture::BlockPairMembers
            | TriggerCapture::EnlistedCreature => return None,
        }
    }
    Some(total)
}

pub(in crate::game) fn subject_exile_count(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<u16> {
    let Some(face) = face(engine, subject) else {
        return Some(0);
    };
    exile_count(engine, face.id, choices)
}
