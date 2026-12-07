use crate::state::{GameInt, ManaRequirement, StackChoices};

/// Every fixed cost a payer may choose between, in printed order.
pub(super) fn alternatives_for_subject(
    engine: &super::MagicEngine,
    subject: super::in_flight::InFlightSubject,
    choices: &StackChoices,
) -> Option<Vec<Vec<ManaRequirement>>> {
    if let Some(cost) = super::payment::assist::pending_cost(engine) {
        return Some(vec![cost]);
    }
    if let Some(request) = super::resolution_evaluation::waterbend::current(engine)
        && engine
            .in_flight
            .as_ref()
            .is_some_and(|cursor| cursor.subject == subject)
    {
        return Some(vec![vec![ManaRequirement::Generic(GameInt::from(
            i64::from(request.cost),
        ))]]);
    }
    if let super::in_flight::InFlightSubject::ResolutionAbility(object) = subject
        && let Some(alternatives) =
            super::counter_unless_paid::resolution_ability_alternatives(engine, object)
    {
        return Some(alternatives);
    }
    if let super::in_flight::InFlightSubject::ResolutionAbility(object) = subject
        && let Some(alternatives) =
            super::triggers::each_player_damage_payment::requirement_alternatives(
                engine, object, choices,
            )
    {
        return Some(alternatives);
    }
    if let super::in_flight::InFlightSubject::ResolutionSpell(object) = subject
        && let Some(alternatives) = super::counter_unless_paid::alternatives(engine, object)
    {
        return Some(alternatives);
    }
    engine
        .requirements_options_with_static_modifiers(subject, choices)
        .map(|options| {
            options
                .into_iter()
                .filter_map(|(requirements, _)| {
                    super::payment::assist::adjust(engine, subject, &requirements)
                })
                .collect()
        })
}

pub(super) fn target_count(choices: &StackChoices) -> Option<usize> {
    choices
        .target_groups
        .iter()
        .try_fold(0_usize, |count, group| {
            count.checked_add(group.targets.len())
        })
}

pub(super) fn scale_requirement(
    requirement: ManaRequirement,
    multiplier: i64,
) -> Option<ManaRequirement> {
    vizier_engine::cost::scale_requirement(requirement, multiplier).ok()
}

pub(super) const fn requirement_amount(requirement: ManaRequirement) -> GameInt {
    match requirement {
        ManaRequirement::Generic(amount)
        | ManaRequirement::Colored(_, amount)
        | ManaRequirement::Hybrid(_, _, amount)
        | ManaRequirement::Colorless(amount)
        | ManaRequirement::Snow(amount) => amount,
    }
}
