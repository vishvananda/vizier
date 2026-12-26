//! CR 702.166: one optional additional sacrifice, through the ordinary cost owner.
use super::evaluator::RuntimeQueries;
use super::in_flight::InFlightSubject;
use super::{CommandRejection, EngineFault, MagicEngine, MagicOutcome};
use crate::state::{ObjectReference, ObjectRole, StackChoices};
use vizier_content_magic::PermanentType;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn available(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    let face = match subject {
        InFlightSubject::Cast(object) => engine.selected_spell_face(object),
        InFlightSubject::CastBack(object) => engine
            .card_definition(object)
            .and_then(|card| engine.pack.cast_back_face(card)),
        _ => None,
    };
    let catalog = engine.pack.catalog();
    face.and_then(|face| catalog.face(face))
        .is_some_and(|face| {
            catalog
                .registries
                .keywords
                .id_for("Bargain")
                .is_some_and(|id| face.keywords.contains(&id))
        })
}

/// Whether the caster elects the cost at payment. A spell with a bargained
/// form elects it by the choice of the form, before its targets (rule 601.2b).
pub(super) fn elects_at_payment(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    available(engine, subject) && !super::casting_branch::bargains(engine, subject)
}

pub(super) fn matches(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    let query = engine.rules_query();
    let reference = ObjectReference::Live(object);
    engine.controller(object) == Some(player)
        && engine.state.objects().get(object).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        })
        && (query.object_is_token(&reference) == Some(true)
            || [PermanentType::Artifact, PermanentType::Enchantment].into_iter().any(|kind| {
                RuntimeQueries::object_has_permanent_type(&query, &reference, kind) == Some(true)
            }))
        && engine.spell_can_sacrifice(player, object)
}

pub(super) fn elect(
    engine: &mut MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> MagicOutcome {
    if choices.bargained.is_paid()
        || !elects_at_payment(engine, subject)
        || !choices.ordered_objects.is_empty()
    {
        return super::command::rejected(CommandRejection::IllegalPaymentDecision);
    }
    let Some(pending) = engine.in_flight.as_mut() else {
        return super::command::rejected(CommandRejection::IllegalPaymentDecision);
    };
    if let Err(error) = pending.record_bargain() {
        return super::command::faulted(error);
    }
    engine.pending_payment().map_or_else(
        || super::command::faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}

/// Admission quotes an optional election without changing state or paying it.
pub(super) fn has_payable_election(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    if !elects_at_payment(engine, subject) {
        return false;
    }
    let mut elected = choices.clone();
    elected.bargained = true.into();
    if !engine.additional_costs_have_completion(player, subject, &elected) {
        return false;
    }
    let Some(options) = engine.spell_payment_options_with_static_modifiers(subject, &elected)
    else {
        return false;
    };
    let Some(account) = engine.player(player) else {
        return false;
    };
    let spend_kind = engine.mana_spend_kind_for_subject(subject);
    let permissions = engine.mana_spend_permissions_for_subject(player, subject);
    options.iter().any(|(cost, _, life)| {
        engine.can_pay_subject_life(player, u64::from(*life), subject)
            && (super::mana::spend_mana(
                &account.mana,
                cost,
                &spend_kind,
                &permissions,
                engine.unlimited_mana_for(player),
            )
            .is_some()
                || engine
                    .auto_source_plan(
                        player,
                        match subject {
                            InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) => {
                                object
                            }
                            _ => return false,
                        },
                        cost,
                    )
                    .is_some()
                || engine.can_pay_with_special_sources(player, subject, cost))
    })
}
