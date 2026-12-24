//! Announce a target-changing optional cost before computing target offers.
use super::in_flight::{InFlightStage, InFlightSubject};
use super::{
    CommandRejection, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
    TeamworkAvailability,
};
use crate::state::{StackChoices, TeamworkPayment};

pub(super) fn required(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    super::casting_branch::follows_teamwork(engine, subject)
        || engine.ability_for_subject(subject).is_some_and(|ability| {
            ability.targets.iter().any(|target| {
                matches!(
                    target.predicate,
                    vizier_content_magic::TargetPredicate::TeamworkConditionalManaValue { .. }
                )
            })
        })
}

pub(super) fn offer(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> TeamworkAvailability {
    if choices.teamwork_paid != TeamworkPayment::Unpaid
        || !choices.ordered_objects.is_empty()
        || !super::teamwork::available(engine, subject)
    {
        return TeamworkAvailability::Unavailable;
    }
    if required(engine, subject) {
        TeamworkAvailability::BeforeTargets
    } else {
        TeamworkAvailability::Offered
    }
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<MagicOutcome> {
    (required(engine, subject)
        && choices.teamwork_paid == TeamworkPayment::Unpaid
        && super::teamwork::available(engine, subject))
    .then(|| engine.suspend_subject_for_payment(meta, subject, choices))
}

pub(super) fn answer(engine: &mut MagicEngine, choice: &ManaPaymentChoice) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return None;
    };
    if !offer(engine, cursor.subject, choices).precedes_targets() {
        return None;
    }
    let mut selected = choices.clone();
    selected.teamwork_paid = match choice {
        ManaPaymentChoice::Teamwork => TeamworkPayment::Paid,
        ManaPaymentChoice::Pay(_) | ManaPaymentChoice::AutoPay { .. } => TeamworkPayment::Declined,
        ManaPaymentChoice::Cancel => return None,
        ManaPaymentChoice::Assist { .. }
        | ManaPaymentChoice::Contribute { .. }
        | ManaPaymentChoice::Replicate { .. }
        | ManaPaymentChoice::Kick
        | ManaPaymentChoice::KickSecond
        | ManaPaymentChoice::Bargain
        | ManaPaymentChoice::Buyback
        | ManaPaymentChoice::Splice { .. }
        | ManaPaymentChoice::PayLife => {
            return Some(super::command::rejected(
                CommandRejection::IllegalPaymentDecision,
            ));
        }
    };
    if !engine.additional_costs_have_completion(cursor.meta.player, cursor.subject, &selected) {
        return Some(super::command::rejected(CommandRejection::CannotPay));
    }
    let previous = engine.in_flight.take()?;
    let (object, back) = match previous.subject {
        InFlightSubject::Cast(object) => (object, false),
        InFlightSubject::CastBack(object) => (object, true),
        _ => {
            engine.in_flight = Some(previous);
            return Some(super::command::rejected(
                CommandRejection::IllegalPaymentDecision,
            ));
        }
    };
    let mut outcome = engine.begin_cast_selected_face(previous.meta, object, back, selected, false);
    if let Some(cursor) = engine.in_flight.as_mut() {
        cursor.decision_revision.0 = cursor
            .decision_revision
            .0
            .max(previous.decision_revision.0.saturating_add(1));
        cursor.refresh_hash();
        if let MagicOutcome::Suspended(targets) = &mut outcome {
            targets.expected_revision = cursor.decision_revision;
        }
        if let MagicOutcome::SuspendedPayment(payment) = &mut outcome {
            payment.expected_revision = cursor.decision_revision;
        }
    } else if matches!(outcome, MagicOutcome::Rejected(_)) {
        engine.in_flight = Some(previous);
    }
    Some(outcome)
}

pub(super) fn target_completion(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<bool> {
    if !required(engine, subject) || choices.teamwork_paid != TeamworkPayment::Unpaid {
        return None;
    }
    let completes = |choices: &StackChoices| {
        let mut choices = choices.clone();
        // The election of this preview gives the form of the spell.
        super::casting_branch::elected(engine, subject, &mut choices);
        super::actions::target_groups_have_completion(
            &engine.legal_target_groups_for_subject_with_choices(subject, &choices),
        )
    };
    let mut paid = choices.clone();
    paid.teamwork_paid = TeamworkPayment::Paid;
    Some(
        completes(choices)
            || (engine.additional_costs_have_completion(player, subject, &paid)
                && completes(&paid)),
    )
}
