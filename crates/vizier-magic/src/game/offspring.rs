//! Offspring's additional-cost election; the normal casting/payment path owns payment.
use super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ModeId, ObjectRole, StackChoices};
use vizier_core::ObjectId;
pub(super) const CAST_OPTIONS: [ModeId; 2] = [ModeId(1), ModeId(2)];

pub(super) fn cost(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<&vizier_content_magic::ManaCostExpr> {
    engine
        .pack
        .abilities(engine.card_definition(object)?)
        .into_iter()
        .find_map(
            |ability| match ability.trigger.as_ref()?.intervening_condition.as_ref()? {
                vizier_content_magic::TriggerConditionDefinition::SourceOffspringPaid(cost) => {
                    Some(cost)
                }
                _ => None,
            },
        )
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return super::command::rejected(super::CommandRejection::NoPriority);
    }
    if !engine.can_play_card_from_hand_or_exile(object, meta.player) {
        return super::command::rejected(super::CommandRejection::NotInHand);
    }
    let cursor = match super::in_flight::InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        super::in_flight::InFlightSubject::Cast(object),
        1,
        1,
        CAST_OPTIONS.to_vec(),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return super::command::faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || super::command::faulted(super::EngineFault::DecisionRouting),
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
            offspring: if modes == [ModeId(2)] {
                crate::state::OffspringCost::Paid
            } else {
                crate::state::OffspringCost::Unpaid
            },
            ..Default::default()
        },
    )
}

pub(super) fn paid(role: &ObjectRole) -> crate::state::OffspringCost {
    if let ObjectRole::Spell(spell) = role {
        spell.choices.offspring
    } else {
        crate::state::OffspringCost::Unpaid
    }
}
