//! CR 702.180: graveyard permission, alternative mana cost and optional power reduction.
use super::in_flight::InFlightSubject;
use super::{MagicEngine, ObjectId, PlayerId};
use crate::state::{CostAdjustment, ObjectReference, RuleTag, RulesSource, StackChoices, ZoneKind};
use vizier_content_magic::{AdditionalCostDefinition, CostExprId, TargetPredicate};

pub(super) const HARMONIZE_CAST: RuleTag = RuleTag(70_180);

pub(super) fn cost_id(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<CostExprId> {
    let current = engine.state.active_object(object)?;
    (current.location == engine.location(ZoneKind::Graveyard, Some(player))
        && engine.owner(object) == Some(player))
    .then_some(())?;
    let face = engine.pack.default_face(engine.card_definition(object)?)?;
    let held = super::casting_abilities::held(engine, object);
    super::casting_abilities::harmonize(&engine.pack, face, held.as_deref())
}

pub(super) fn can_cast(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost_id(engine, object, player).is_some()
}

pub(super) fn available(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    let InFlightSubject::Cast(object) = subject else {
        return false;
    };
    engine
        .owner(object)
        .is_some_and(|player| can_cast(engine, object, player))
}

pub(super) fn selected_tap(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<ObjectId> {
    if !available(engine, subject)
        || choices.ordered_objects.len() <= engine.static_sacrifice_count(subject)
    {
        return None;
    }
    match choices.ordered_objects.first()? {
        ObjectReference::Live(object) => Some(*object),
        ObjectReference::LastKnown(_) => None,
    }
}

fn predicate(engine: &MagicEngine) -> Option<TargetPredicate> {
    Some(TargetPredicate::SourceControllerPermanentTypes(vec![
        engine
            .pack
            .catalog()
            .registries
            .card_types
            .id_for("Creature")?,
    ]))
}

/// Ordered cost objects use the existing tap-cost validator and transaction owner.
/// No tap is mandatory; when selected, exactly one creature precedes static sacrifices.
pub(super) fn append_cost(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    costs: &mut Vec<AdditionalCostDefinition>,
) -> Option<()> {
    if available(engine, subject)
        && choices.ordered_objects.len() > engine.static_sacrifice_count(subject)
    {
        costs.push(AdditionalCostDefinition::TapPermanent(predicate(engine)?));
    }
    Some(())
}

pub(super) fn pending(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<Vec<ObjectId>> {
    if !available(engine, subject) || !choices.ordered_objects.is_empty() {
        return None;
    }
    let Some(predicate) = predicate(engine) else {
        return Some(Vec::new());
    };
    Some(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|object| {
                engine.tap_cost_object_matches(player, subject, &predicate, *object)
                    && !engine.selected_mana_activation_disposes(*object)
            })
            .collect(),
    )
}

/// CR 601.2f: apply this reduction after increases, before total-cost floors.
/// Power is read while locking the cost, not after mana abilities or payment.
pub(super) fn reduction(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    requirements: &mut Vec<crate::state::ManaRequirement>,
) -> Option<Vec<CostAdjustment>> {
    if choices.ordered_objects.is_empty()
        || !available(engine, subject)
        || choices.ordered_objects.len() <= engine.static_sacrifice_count(subject)
    {
        return Some(Vec::new());
    }
    let reference = choices.ordered_objects.first()?;
    let ObjectReference::Live(object) = reference else {
        return None;
    };
    let power = engine.power(*object)?.get().max(0);
    let amount = u32::try_from(power).ok()?;
    let removed = super::cost_increase::reduce_generic_cost(requirements, amount, 0)?;
    Some(vec![CostAdjustment {
        source: RulesSource::Object(reference.clone()),
        amount: removed,
    }])
}

pub(super) fn has_payable_election(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    if !choices.ordered_objects.is_empty() {
        return false;
    }
    pending(engine, player, subject, choices).is_some_and(|objects| {
        objects.into_iter().any(|object| {
            let mut elected = choices.clone();
            elected.ordered_objects.push(ObjectReference::Live(object));
            engine.subject_can_pay(player, subject, &elected)
        })
    })
}

#[cfg(test)]
#[path = "harmonize_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "harmonize_view_tests.rs"]
pub(crate) mod view_tests;
