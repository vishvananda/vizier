use super::super::command::rejected;
use super::super::in_flight::InFlightSubject;
use super::super::{CommandRejection, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::StackChoices;

pub(super) fn applies(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    let (InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)) = subject else {
        return false;
    };
    engine
        .spell_payment_options_with_static_modifiers(subject, choices)
        .is_some_and(|options| options.iter().any(|(_, _, life)| *life > 0))
}

pub(super) fn pay(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    choices: &StackChoices,
    prefer_life: bool,
) -> MagicOutcome {
    let (InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)) = subject else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    if !applies(engine, subject, choices)
        || !engine.additional_costs_satisfied(meta.player, subject, choices)
    {
        return rejected(CommandRejection::CannotPay);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    let selected = in_flight.activated_mana_abilities.clone();
    let special = in_flight.activated_special_mana.clone();
    let protected = super::payment_protected_sources(choices);
    let Some(mut options) = engine.spell_payment_options_with_static_modifiers(subject, choices)
    else {
        return rejected(CommandRejection::CannotPay);
    };
    if prefer_life {
        options.reverse();
    }
    let Some((sources, requirements)) = options.into_iter().find_map(|(requirements, _, life)| {
        if (prefer_life && life == 0)
            || !super::super::life_paid_mana::can_pay_life(&*engine, meta.player, u64::from(life))
        {
            return None;
        }
        let sources = engine.auto_pay_plan_for_subject_with_payment_selected_and_protected(
            meta.player,
            subject,
            &requirements,
            &selected,
            &special,
            &protected,
        )?;
        Some((sources, requirements))
    }) else {
        return rejected(CommandRejection::CannotPay);
    };
    // Automatic payment must select floating units just as the shared
    // payment owner does; the cast consumes only explicitly selected units.
    if engine
        .choose_floating_for_auto_pay_cost(&sources, &requirements)
        .is_none()
    {
        return rejected(CommandRejection::CannotPay);
    }
    engine.finish_cast_with_sources_preferring_life(meta, subject, choices, &sources, prefer_life)
}
