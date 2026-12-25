//! CR 702.119: one alternative mana cost, reduced by a sacrificed creature's mana value.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{CostAdjustment, ModeId, ObjectReference, RuleTag, RulesSource, StackChoices};
use std::borrow::Cow;
use vizier_content_magic::AdditionalCostDefinition;
use vizier_content_magic::{AbilityDefinition, CostExprId};
use vizier_core::{ObjectId, PlayerId};

#[path = "emerge_offering.rs"]
pub(in crate::game) mod offering;

#[path = "emerge_granted.rs"]
mod granted;

pub(super) const EMERGE_CAST: RuleTag = RuleTag(70_119);
pub(super) const CAST_OPTIONS: [ModeId; 2] = [ModeId(1), ModeId(2)];

/// The emerge or offering declaration of the card (rules 702.119 and 702.48).
pub(super) fn ability(engine: &MagicEngine, object: ObjectId) -> Option<&AbilityDefinition> {
    let mechanics = &engine.pack.catalog().registries.mechanics;
    let declared = [mechanics.id_for("emerge"), mechanics.id_for("offering")];
    if declared.iter().all(Option::is_none) {
        return None;
    }
    engine
        .pack
        .abilities(engine.card_definition(object)?)
        .into_iter()
        .find(|ability| declared.contains(&Some(ability.mechanic)) && ability.activation.is_some())
}

/// The mana cost that the elected cast pays: the emerge cost, or for an
/// offering the printed mana cost of the card.
pub(super) fn cost_id(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    if offering::is_offering(engine, object) {
        return engine
            .rules_query()
            .payable_reference_face_mana_cost(&ObjectReference::Live(object));
    }
    let Some(declared) = ability(engine, object) else {
        return granted::cost_id(engine, object);
    };
    declared.activation.as_ref()?.mana_cost
}

/// The costs that the elected cast pays beside the mana (rule 702.119a).
pub(super) fn additional_costs(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Cow<'_, [AdditionalCostDefinition]>> {
    if let Some(declared) = ability(engine, object) {
        return Some(Cow::Borrowed(&declared.additional_costs));
    }
    granted::cost_id(engine, object)?;
    Some(Cow::Owned(vec![granted::sacrifice(engine)?]))
}

/// Quote the elected alternative through the ordinary typed mana-cost owner.
pub(super) fn payment_options(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
    can_elect(engine, object, engine.owner(object)?).then_some(())?;
    engine
        .pack
        .locked_cost_payment_options(cost_id(engine, object)?, &choices.variables)
}

pub(super) fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost_id(engine, object).is_some()
        && (ability(engine, object).is_some() || granted::applies(engine, object, player))
        && super::delayed_free_cast::cast_context(engine, object, player).is_none()
        && super::cascade::cast_context(engine, object, player).is_none()
        && !super::plot::can_cast(engine, player, object)
        && super::madness::cast_source(engine, object, player).is_none()
        && !super::escape::can_cast(engine, object, player)
        && !super::flashback::can_cast(engine, object, player)
        && !super::graveyard_power_cast::can_cast(engine, object, player)
        && !super::foretell::can_cast(engine, object, player)
}

pub(super) fn mode_contract(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(u32, u32, Vec<ModeId>)> {
    let InFlightSubject::Cast(object) = cursor.subject else {
        return None;
    };
    can_elect(engine, object, cursor.decision_player).then(|| {
        (
            1,
            1,
            offering::cast_options(engine, object, cursor.decision_player),
        )
    })
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    if !engine.can_play_card_from_hand_or_exile(object, meta.player) {
        return rejected(CommandRejection::NotInHand);
    }
    let cursor = match InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        InFlightSubject::Cast(object),
        1,
        1,
        offering::cast_options(engine, object, meta.player),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || faulted(EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    modes: &[ModeId],
) -> MagicOutcome {
    engine.resume_cast_choices(
        meta,
        object,
        StackChoices {
            emerged: (modes == [ModeId(2)]).into(),
            ..Default::default()
        },
    )
}

/// Called by the shared adjustment pipeline after increases, before cost floors.
/// The ordinary sacrifice planner locks this exact reference to last known information.
pub(super) fn reduction(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    requirements: &mut Vec<crate::state::ManaRequirement>,
) -> Option<Vec<CostAdjustment>> {
    if !choices.emerged.is_paid() {
        return Some(Vec::new());
    }
    additional_costs(engine, subject.object())?;
    let Some(reference) = choices.ordered_objects.first() else {
        return Some(Vec::new());
    };
    let query = engine.rules_query();
    let removed = if offering::is_offering(engine, subject.object()) {
        // A token or a land can have no mana cost.
        let symbols = query
            .object_reference_mana_cost(reference)
            .and_then(|id| engine.pack.catalog().cost(id))
            .map_or(&[][..], |cost| cost.symbols.as_slice());
        offering::reduce_by_mana_cost(requirements, symbols)?
    } else {
        let mana_value = query.object_reference_mana_value(reference)?;
        let amount = u32::try_from(mana_value.get()).ok()?;
        super::cost_increase::reduce_generic_cost(requirements, amount, 0)?
    };
    Some(vec![CostAdjustment {
        source: RulesSource::Object(reference.clone()),
        amount: removed,
    }])
}

pub(super) fn elected_is_payable(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    choices.emerged.is_paid() && has_payable_election(engine, player, subject)
}

/// Quote each possible sacrifice through the ordinary payment owner for action admission.
pub(super) fn has_payable_election(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> bool {
    if !can_elect(engine, subject.object(), player) {
        return false;
    }
    let Some(account) = engine.player(player) else {
        return false;
    };
    engine.state.objects().iter().any(|(object, _)| {
        let choices = StackChoices {
            emerged: true.into(),
            ordered_objects: vec![ObjectReference::Live(object)],
            ..Default::default()
        };
        engine.additional_costs_satisfied(player, subject, &choices)
            && engine
                .spell_payment_options_with_static_modifiers(subject, &choices)
                .is_some_and(|options| {
                    options.iter().any(|(requirements, _, life)| {
                        super::life_paid_mana::can_pay_life(
                            engine.rules_query(),
                            player,
                            u64::from(*life),
                        ) && (super::mana::spend_mana(
                            &account.mana,
                            requirements,
                            &engine.mana_spend_kind_for_subject(subject),
                            &engine.mana_spend_permissions_for_subject(player, subject),
                            engine.unlimited_mana_for(player),
                        )
                        .is_some()
                            || engine
                                .auto_source_plan(player, subject.object(), requirements)
                                .is_some())
                    })
                })
    })
}

/// Resolve the quantity from the captured pre-entry spell and its paid sacrifice.
pub(super) fn sacrificed_toughness(
    query: super::query::RulesQuery<'_>,
    object: &ObjectReference,
    otherwise: i64,
) -> Option<i64> {
    use super::evaluator::RuntimeQueries;
    let object = query.reference_object(object)?;
    match &object.role {
        crate::state::ObjectRole::Spell(spell) if spell.choices.emerged.is_paid() => query
            .object_toughness(spell.choices.ordered_objects.first()?)
            .map(|value| value.max(0)),
        _ => Some(otherwise),
    }
}

#[cfg(test)]
#[path = "emerge_tests.rs"]
pub(crate) mod tests;
