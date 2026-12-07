//! Announcement affordability considers one willing helper, without spending.
use super::{
    EngineFault, InFlightSubject, MagicEngine, ManaRequirement, PlayerId, Rules, remaining_cost,
};

pub(in crate::game) fn intrinsic(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    matches!(
        subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) && engine
        .card_definition(subject.object())
        .is_some_and(|d| engine.pack.has_keyword(d, "Assist"))
}

pub(in crate::game) fn additional_capacity(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Result<i64, EngineFault> {
    if !intrinsic(engine, subject) {
        return Ok(0);
    }
    let mut maximum = 0;
    for helper in &engine.rules_query().active_game().player_ring {
        if *helper != player {
            maximum = maximum.max(engine.maximum_available_mana(
                *helper,
                InFlightSubject::ResolutionSpell(subject.object()),
            )?);
        }
    }
    Ok(maximum)
}

pub(in crate::game) fn could_pay(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    requirements: &[ManaRequirement],
) -> bool {
    if !intrinsic(engine, subject)
        || engine
            .in_flight
            .as_ref()
            .is_some_and(|c| c.subject == subject && c.assist.is_some())
    {
        return false;
    }
    let Some(generic) = requirements.iter().try_fold(0_i64, |sum, q| {
        if let ManaRequirement::Generic(n) = q {
            sum.checked_add(n.get())
        } else {
            Some(sum)
        }
    }) else {
        return false;
    };
    if generic <= 0 {
        return false;
    }
    let helper_subject = InFlightSubject::ResolutionSpell(subject.object());
    engine
        .rules_query()
        .active_game()
        .player_ring
        .iter()
        .copied()
        .filter(|p| *p != player)
        .any(|helper| {
            // Generic contribution affordability is monotone; costs for mana
            // abilities and restricted production are handled by the normal planner.
            let mut low = 0_i64;
            let mut high = generic;
            while low < high {
                let middle = low + (high - low) / 2 + (high - low) % 2;
                if engine
                    .auto_pay_plan_for_subject_with_selected(
                        helper,
                        helper_subject,
                        &[ManaRequirement::Generic(middle.into())],
                        &[],
                    )
                    .is_some()
                {
                    low = middle;
                } else {
                    high = middle - 1;
                }
            }
            let Some(residual) = remaining_cost(requirements, low.into(), &Rules) else {
                return false;
            };
            engine
                .auto_pay_plan_for_subject_with_selected(player, subject, &residual, &[])
                .is_some()
                || engine.can_pay_with_special_sources(player, subject, &residual)
        })
}
