//! CR 702.194: elect an optional total-power tap cost on this spell.
use super::in_flight::InFlightSubject;
use super::{CommandRejection, EngineFault, MagicEngine, MagicOutcome};
use crate::state::StackChoices;

pub(super) fn threshold(engine: &MagicEngine, subject: InFlightSubject) -> Option<u16> {
    let face = match subject {
        InFlightSubject::Cast(object) => engine.selected_spell_face(object)?,
        InFlightSubject::CastBack(object) => engine
            .pack
            .cast_back_face(engine.card_definition(object)?)?,
        _ => return None,
    };
    let catalog = engine.pack.catalog();
    catalog
        .face(face)?
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|id| catalog.program(*id))
        .find_map(vizier_content_magic::decode_teamwork)
}

pub(super) fn available(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    threshold(engine, subject).is_some()
}

pub(super) fn elect(
    engine: &mut MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> MagicOutcome {
    if choices.teamwork_paid != crate::state::TeamworkPayment::Unpaid
        || !available(engine, subject)
        || !choices.ordered_objects.is_empty()
    {
        return super::command::rejected(CommandRejection::IllegalPaymentDecision);
    }
    let Some(pending) = engine.in_flight.as_mut() else {
        return super::command::rejected(CommandRejection::IllegalPaymentDecision);
    };
    if let Err(error) = pending.record_teamwork() {
        return super::command::faulted(error);
    }
    engine.pending_payment().map_or_else(
        || super::command::faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}
