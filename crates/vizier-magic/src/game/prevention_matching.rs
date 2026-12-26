#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;
use vizier_engine::prevention::{DamageAmount, Shield};

pub(super) fn damage_options(
    candidates: Vec<&PreventionCandidate>,
) -> Vec<DamageInterceptionOption> {
    candidates
        .into_iter()
        .enumerate()
        .map(|(index, candidate)| DamageInterceptionOption {
            id: u32::try_from(index + 1).expect("bounded prevention candidate count"),
            interception: candidate.interception,
            kind: candidate.kind,
            source: candidate.source,
        })
        .collect()
}

pub(super) fn live_rules_source(source: &RulesSource) -> Option<ObjectId> {
    match source {
        RulesSource::Object(ObjectReference::Live(object)) => Some(*object),
        RulesSource::Ability(_)
        | RulesSource::Rule(_)
        | RulesSource::Format(_)
        | RulesSource::Object(ObjectReference::LastKnown(_)) => None,
    }
}

pub(super) fn prevention_affected(
    engine: &RulesQuery<'_>,
    damage: &DamageEvent,
    effect: &EffectState,
    prevention: &PreventionEffect,
) -> Result<Vec<DamageAffected>, EngineFault> {
    if super::described::is_general(effect) {
        return super::described::affected(engine, damage, effect);
    }
    if let Some(
        predicate @ (CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE
        | CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE),
    ) = prevention.predicate
    {
        return Ok(crate::state::partial_damage_prevention::affected_player(
            damage,
            predicate,
            &effect.captured,
            Some(engine.active_flow()),
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?
        .map(DamageAffected::Player)
        .into_iter()
        .collect());
    }
    let mut affected = BTreeSet::new();
    for assignment in &damage.assignments {
        if prevention.predicate == Some(SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE) {
            let [TypedValue::Object(target)] = effect.captured.as_slice() else {
                continue;
            };
            if !assignment.combat || &assignment.source != target {
                continue;
            }
            affected.extend(
                assignment
                    .recipients
                    .iter()
                    .filter(|recipient| recipient_amount(recipient) > CheckedI64::ZERO)
                    .map(|recipient| match recipient {
                        DamageRecipient::Player { player, .. } => DamageAffected::Player(*player),
                        DamageRecipient::Object { object, .. } => DamageAffected::Object(*object),
                    }),
            );
            continue;
        }
        if prevention.predicate == Some(OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE) {
            let [TypedValue::Object(target)] = effect.captured.as_slice() else {
                continue;
            };
            if !assignment.combat {
                continue;
            }
            if &assignment.source == target {
                affected.extend(
                    assignment
                        .recipients
                        .iter()
                        .filter(|recipient| recipient_amount(recipient) > CheckedI64::ZERO)
                        .map(|recipient| match recipient {
                            DamageRecipient::Player { player, .. } => {
                                DamageAffected::Player(*player)
                            }
                            DamageRecipient::Object { object, .. } => {
                                DamageAffected::Object(*object)
                            }
                        }),
                );
            } else if let ObjectReference::Live(target) = target
                && assignment.recipients.iter().any(|recipient| {
                    matches!(recipient, DamageRecipient::Object { object, amount }
                        if object == target && *amount > CheckedI64::ZERO)
                })
            {
                affected.insert(DamageAffected::Object(*target));
            }
            continue;
        }
        let source_matches = match prevention.predicate {
            Some(
                CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
                | CHOSEN_SOURCE_OBJECT_DAMAGE_PREVENTION_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE,
            ) => matches!(
                effect.captured.as_slice(),
                [TypedValue::Player(_), TypedValue::Object(source), ..] if source == &assignment.source
            ),
            Some(CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE) => {
                super::target_chosen_source::source_matches(&effect.captured, &assignment.source)
            }
            Some(FILTERED_CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE) => {
                matches!(effect.captured.as_slice(),
                    [TypedValue::Player(_), TypedValue::Object(source), ..] if source == &assignment.source)
                    && engine
                        .chosen_source_filter_matches(&assignment.source, &effect.captured[2..])?
            }
            Some(
                FLYING_CREATURE_DAMAGE_PREVENTION_PREDICATE
                | ATTACKING_CREATURE_WITHOUT_FLYING_DAMAGE_PREVENTION_PREDICATE,
            ) => matches_damage_source_characteristics(
                engine,
                prevention.predicate,
                &assignment.source,
            )?,
            Some(OBJECT_DAMAGE_PREVENTION_PREDICATE) => matches!(
                effect.captured.as_slice(),
                [TypedValue::Object(source)] if source == &assignment.source
            ),
            Some(COMBAT_DAMAGE_PREVENTION_PREDICATE) => assignment.combat,
            Some(LOCKED_DAMAGE_PREVENTION_PREDICATE) | None => true,
            Some(_) => false,
        };
        if !source_matches {
            continue;
        }
        for recipient in &assignment.recipients {
            if recipient_amount(recipient) <= CheckedI64::ZERO
                || !prevention_matches_recipient(prevention.predicate, &effect.captured, recipient)
            {
                continue;
            }
            affected.insert(match recipient {
                DamageRecipient::Player { player, .. } => DamageAffected::Player(*player),
                DamageRecipient::Object { object, .. } => DamageAffected::Object(*object),
            });
        }
    }
    Ok(affected.into_iter().collect())
}

pub(super) fn redirection_affected(
    damage: &DamageEvent,
    effect: &EffectState,
) -> Option<DamageAffected> {
    let [
        TypedValue::Player(_),
        TypedValue::Object(source),
        TypedValue::Object(ObjectReference::Live(target)),
    ] = effect.captured.as_slice()
    else {
        return None;
    };
    damage.assignments.iter().any(|assignment| {
        &assignment.source == source
            && assignment.recipients.iter().any(|recipient| {
                matches!(recipient, DamageRecipient::Object { object, amount } if object == target && *amount > CheckedI64::ZERO)
            })
    })
    .then_some(DamageAffected::Object(*target))
}

pub(super) fn reflection_affected(
    damage: &DamageEvent,
    effect: &EffectState,
) -> Option<DamageAffected> {
    let [TypedValue::Player(player), TypedValue::Object(source)] = effect.captured.as_slice()
    else {
        return None;
    };
    damage
        .assignments
        .iter()
        .any(|assignment| {
            &assignment.source == source
                && assignment.recipients.iter().any(|recipient| {
                    matches!(recipient, DamageRecipient::Player { player: recipient, amount, .. }
                        if recipient == player && *amount > CheckedI64::ZERO)
                })
        })
        .then_some(DamageAffected::Player(*player))
}

pub(super) fn damage_redirection_to_player_affected(
    damage: &DamageEvent,
    effect: &EffectState,
) -> Option<DamageAffected> {
    let [
        TypedValue::Player(_),
        TypedValue::Object(ObjectReference::Live(target)),
    ] = effect.captured.as_slice()
    else {
        return None;
    };
    damage.assignments.iter().any(|assignment| {
        assignment.recipients.iter().any(|recipient| {
            matches!(recipient, DamageRecipient::Object { object, amount } if object == target && *amount > CheckedI64::ZERO)
        })
    })
    .then_some(DamageAffected::Object(*target))
}

pub(super) fn prevention_matches_recipient(
    predicate: Option<PredicateId>,
    captured: &[TypedValue],
    recipient: &DamageRecipient,
) -> bool {
    match predicate {
        Some(
            FILTERED_CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
            | CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
            | CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE
            | CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE
            | CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE,
        ) => matches!(
            (captured.first(), recipient),
            (Some(TypedValue::Player(expected)), DamageRecipient::Player { player, .. }) if expected == player
        ),
        Some(CHOSEN_SOURCE_OBJECT_DAMAGE_PREVENTION_PREDICATE) => matches!(
            (captured.get(2), recipient),
            (Some(TypedValue::Object(ObjectReference::Live(expected))), DamageRecipient::Object { object, .. }) if expected == object
        ),
        Some(CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE) => {
            super::target_chosen_source::recipient_matches(captured, recipient)
        }
        Some(
            FLYING_CREATURE_DAMAGE_PREVENTION_PREDICATE
            | ATTACKING_CREATURE_WITHOUT_FLYING_DAMAGE_PREVENTION_PREDICATE,
        ) => matches!(
            (captured.first(), recipient),
            (Some(TypedValue::Player(expected)), DamageRecipient::Player { player, .. })
                if expected == player
        ),
        Some(OBJECT_DAMAGE_PREVENTION_PREDICATE | COMBAT_DAMAGE_PREVENTION_PREDICATE) => true,
        Some(LOCKED_DAMAGE_PREVENTION_PREDICATE) | None => {
            matches!(
                (captured.first(), recipient),
                (Some(TypedValue::Player(expected)), DamageRecipient::Player { player, .. })
                    if expected == player
            ) || matches!(
                (captured.first(), recipient),
                (
                    Some(TypedValue::Object(ObjectReference::Live(expected))),
                    DamageRecipient::Object { object, .. }
                ) if expected == object
            )
        }
        Some(_) => false,
    }
}

pub(super) fn prevent_combat_damage(
    damage: &mut DamageEvent,
    budget: CheckedI64,
) -> Result<CheckedI64, EngineFault> {
    let mut shield = Shield::new(budget);
    for assignment in &mut damage.assignments {
        if !assignment.combat {
            continue;
        }
        shield
            .apply(&mut assignment.recipients)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        assignment
            .recipients
            .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
    }
    Ok(shield.prevented())
}

pub(super) fn prevent_object_combat_damage(
    damage: &mut DamageEvent,
    captured: &[TypedValue],
    budget: CheckedI64,
) -> Result<CheckedI64, EngineFault> {
    let [TypedValue::Object(target)] = captured else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let mut shield = Shield::new(budget);
    for assignment in &mut damage.assignments {
        if !assignment.combat || shield.remaining() == CheckedI64::ZERO {
            continue;
        }
        let source_matches = &assignment.source == target;
        shield
            .apply(assignment.recipients.iter_mut().filter(|recipient| {
                source_matches
                    || matches!(
                        (target, &**recipient),
                        (ObjectReference::Live(expected), DamageRecipient::Object { object, .. })
                            if expected == object
                    )
            }))
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        assignment
            .recipients
            .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
    }
    Ok(shield.prevented())
}

pub(super) fn prevent_source_combat_damage(
    damage: &mut DamageEvent,
    captured: &[TypedValue],
    budget: CheckedI64,
) -> Result<CheckedI64, EngineFault> {
    let [TypedValue::Object(target)] = captured else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let mut shield = Shield::new(budget);
    for assignment in &mut damage.assignments {
        if !assignment.combat
            || &assignment.source != target
            || shield.remaining() == CheckedI64::ZERO
        {
            continue;
        }
        shield
            .apply(&mut assignment.recipients)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        assignment
            .recipients
            .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
    }
    Ok(shield.prevented())
}

pub(super) fn prevent_object_damage(
    damage: &mut DamageEvent,
    captured: &[TypedValue],
    budget: CheckedI64,
) -> Result<CheckedI64, EngineFault> {
    let [TypedValue::Object(target)] = captured else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let mut shield = Shield::new(budget);
    for assignment in &mut damage.assignments {
        if &assignment.source != target || shield.remaining() == CheckedI64::ZERO {
            continue;
        }
        shield
            .apply(&mut assignment.recipients)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        assignment
            .recipients
            .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
    }
    Ok(shield.prevented())
}

pub(super) fn prevent_filtered_chosen_source(
    engine: &RulesQuery<'_>,
    damage: &mut DamageEvent,
    captured: &[TypedValue],
    budget: CheckedI64,
) -> Result<CheckedI64, EngineFault> {
    let [
        TypedValue::Player(_),
        TypedValue::Object(source),
        filter @ ..,
    ] = captured
    else {
        return Err(EngineFault::ProgramEvaluation);
    };
    if !engine.chosen_source_filter_matches(source, filter)? {
        return Ok(CheckedI64::ZERO);
    }
    prevent_chosen_source(damage, &captured[..2], budget)
}

pub(super) fn prevent_chosen_source(
    damage: &mut DamageEvent,
    captured: &[TypedValue],
    budget: CheckedI64,
) -> Result<CheckedI64, EngineFault> {
    let [TypedValue::Player(_), TypedValue::Object(source), rest @ ..] = captured else {
        return Ok(CheckedI64::ZERO);
    };
    let predicate = if rest.is_empty() {
        CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
    } else {
        CHOSEN_SOURCE_OBJECT_DAMAGE_PREVENTION_PREDICATE
    };
    let mut shield = Shield::new(budget);
    for assignment in &mut damage.assignments {
        if &assignment.source != source {
            continue;
        }
        if shield.remaining() != CheckedI64::ZERO {
            shield
                .apply(assignment.recipients.iter_mut().filter(|recipient| {
                    prevention_matches_recipient(Some(predicate), captured, recipient)
                }))
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
        assignment
            .recipients
            .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
    }
    Ok(shield.prevented())
}

pub(super) fn prevent_chosen_source_half(
    damage: &mut DamageEvent,
    captured: &[TypedValue],
) -> Result<CheckedI64, EngineFault> {
    let [TypedValue::Player(player), TypedValue::Object(source)] = captured else {
        return Ok(CheckedI64::ZERO);
    };
    let total = crate::state::partial_damage_prevention::chosen_source_amount(
        damage, *player, source, false,
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    prevent_chosen_source(damage, captured, CheckedI64::new(total.get() / 2))
}

pub(super) fn prevent_chosen_unblocked_combat(
    damage: &mut DamageEvent,
    captured: &[TypedValue],
) -> Result<CheckedI64, EngineFault> {
    let [
        TypedValue::Player(player),
        TypedValue::Object(source),
        TypedValue::Integer(unprevented),
    ] = captured
    else {
        return Ok(CheckedI64::ZERO);
    };
    if *unprevented < CheckedI64::ZERO {
        return Err(EngineFault::ProgramEvaluation);
    }
    let mut remaining_unprevented = *unprevented;
    let mut prevented = CheckedI64::ZERO;
    for assignment in &mut damage.assignments {
        if !assignment.combat || &assignment.source != source {
            continue;
        }
        for recipient in &mut assignment.recipients {
            if !matches!(recipient, DamageRecipient::Player { player: recipient, .. } if recipient == player)
            {
                continue;
            }
            let amount = recipient_amount(recipient);
            let kept = amount.min(remaining_unprevented);
            let applied = amount
                .checked_sub(kept)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            set_recipient_amount(recipient, kept);
            remaining_unprevented = remaining_unprevented
                .checked_sub(kept)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            prevented = prevented
                .checked_add(applied)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
        assignment
            .recipients
            .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
    }
    Ok(prevented)
}

pub(super) fn matches_damage_source_characteristics(
    engine: &RulesQuery<'_>,
    predicate: Option<PredicateId>,
    source: &ObjectReference,
) -> Result<bool, EngineFault> {
    match predicate {
        Some(FLYING_CREATURE_DAMAGE_PREVENTION_PREDICATE) => {
            engine.damage_source_is_flying_creature(source)
        }
        Some(ATTACKING_CREATURE_WITHOUT_FLYING_DAMAGE_PREVENTION_PREDICATE) => {
            engine.damage_source_is_attacking_creature_without_flying(source)
        }
        _ => Ok(true),
    }
}

pub(super) fn prevent_locked_recipient(
    damage: &mut DamageEvent,
    locked: &TypedValue,
    budget: CheckedI64,
    source_matches: impl Fn(&ObjectReference) -> Result<bool, EngineFault>,
) -> Result<CheckedI64, EngineFault> {
    let mut shield = Shield::new(budget);
    for assignment in &mut damage.assignments {
        if shield.remaining() != CheckedI64::ZERO && source_matches(&assignment.source)? {
            shield
                .apply(
                    assignment
                        .recipients
                        .iter_mut()
                        .filter(|recipient| matches_locked(recipient, locked)),
                )
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
        assignment
            .recipients
            .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
    }
    Ok(shield.prevented())
}

pub(super) fn matches_locked(recipient: &DamageRecipient, locked: &TypedValue) -> bool {
    match (recipient, locked) {
        (DamageRecipient::Player { player, .. }, TypedValue::Player(expected)) => {
            player == expected
        }
        (
            DamageRecipient::Object { object, .. },
            TypedValue::Object(ObjectReference::Live(expected)),
        ) => object == expected,
        _ => false,
    }
}

impl DamageAmount for DamageRecipient {
    fn amount(&self) -> CheckedI64 {
        recipient_amount(self)
    }
    fn set_amount(&mut self, amount: CheckedI64) {
        set_recipient_amount(self, amount);
    }
}

pub(super) const fn recipient_amount(recipient: &DamageRecipient) -> CheckedI64 {
    match recipient {
        DamageRecipient::Player { amount, .. } | DamageRecipient::Object { amount, .. } => *amount,
    }
}

pub(super) fn set_recipient_amount(recipient: &mut DamageRecipient, amount: CheckedI64) {
    match recipient {
        DamageRecipient::Player { amount: value, .. }
        | DamageRecipient::Object { amount: value, .. } => *value = amount,
    }
}

#[cfg(test)]
pub(in crate::game) fn assert_source_combat_prevention_matches_source_not_recipient() {
    let source = ObjectId::from_parts(1, 1);
    let other_source = ObjectId::from_parts(2, 1);
    let target = ObjectId::from_parts(3, 1);
    let mut damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![
            DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat: true,
                deathtouch: false,
                infect: None,
                recipients: vec![
                    DamageRecipient::Object {
                        object: target,
                        amount: 3_i64.into(),
                    },
                    DamageRecipient::Object {
                        object: other_source,
                        amount: 2_i64.into(),
                    },
                ],
                exceptions: crate::state::DamageExceptions::default(),
            },
            DamageSourceAssignment {
                source: ObjectReference::Live(other_source),
                combat: true,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Object {
                    object: target,
                    amount: 4_i64.into(),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            },
            DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Object {
                    object: target,
                    amount: 5_i64.into(),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            },
        ],
        prevention: Vec::new(),
    };
    let prevented = prevent_source_combat_damage(
        &mut damage,
        &[TypedValue::Object(ObjectReference::Live(source))],
        100_i64.into(),
    )
    .expect("target source prevention");
    assert_eq!(prevented.get(), 5);
    assert_eq!(damage.assignments[0].recipients.len(), 0);
    assert_eq!(
        recipient_amount(&damage.assignments[1].recipients[0]).get(),
        4
    );
    assert_eq!(
        recipient_amount(&damage.assignments[2].recipients[0]).get(),
        5
    );
}

#[test]
fn chosen_source_shields_keep_partial_budgets_on_exact_incarnations() {
    let source = ObjectId::from_parts(11, 1);
    let returned_source = ObjectId::from_parts(11, 2);
    let other_source = ObjectId::from_parts(12, 1);
    let player = PlayerId(1);
    let game = crate::state::GameInstanceId::from_index(0);
    let mut damage = DamageEvent {
        results: Vec::new(),
        assignments: [(source, 3), (returned_source, 5), (other_source, 7)]
            .into_iter()
            .map(|(source, amount)| DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Player {
                    game,
                    player,
                    amount: amount.into(),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            })
            .collect(),
        prevention: Vec::new(),
    };
    let chosen = [
        TypedValue::Player(player),
        TypedValue::Object(ObjectReference::Live(source)),
    ];
    assert_eq!(
        prevent_chosen_source(&mut damage, &chosen, 2_i64.into())
            .unwrap()
            .get(),
        2
    );
    assert_eq!(
        recipient_amount(&damage.assignments[0].recipients[0]).get(),
        1
    );
    assert_eq!(
        prevent_chosen_source(&mut damage, &chosen, 1_i64.into())
            .unwrap()
            .get(),
        1
    );
    assert!(damage.assignments[0].recipients.is_empty());
    assert_eq!(
        recipient_amount(&damage.assignments[1].recipients[0]).get(),
        5
    );
    let other = [
        TypedValue::Player(player),
        TypedValue::Object(ObjectReference::Live(other_source)),
    ];
    assert_eq!(
        prevent_chosen_source(&mut damage, &other, 4_i64.into())
            .unwrap()
            .get(),
        4
    );
    assert_eq!(
        recipient_amount(&damage.assignments[1].recipients[0]).get(),
        5
    );
    assert_eq!(
        recipient_amount(&damage.assignments[2].recipients[0]).get(),
        3
    );
}
