use super::{DamageAffected, EngineFault};
use crate::state::{
    ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE, DamageEvent, DamageRecipient,
    EffectKind, EffectState, GameInstanceId, MagicEventKind, ObjectReference, TypedValue,
};
use vizier_core::CheckedI64;
use vizier_engine::prevention::{DamageAmount, Shield};

pub(super) fn affected(
    query: &crate::game::query::RulesQuery<'_>,
    damage: &DamageEvent,
    effect: &EffectState,
) -> Option<DamageAffected> {
    let [
        TypedValue::Player(_),
        TypedValue::Object(ObjectReference::Live(attached)),
        TypedValue::Player(_) | TypedValue::Object(ObjectReference::Live(_)),
    ] = effect.captured.as_slice()
    else {
        return None;
    };
    if !can_receive_redirected_damage(query, *attached) {
        return None;
    }
    if let Some(TypedValue::Object(ObjectReference::Live(destination))) = effect.captured.get(2)
        && !can_receive_redirected_damage(query, *destination)
    {
        return None;
    }
    if let Some(TypedValue::Player(player)) = effect.captured.get(2)
        && !query.player_is_playing(*player)
    {
        return None;
    }
    damage
        .assignments
        .iter()
        .any(|assignment| {
            assignment.recipients.iter().any(|recipient| {
                matches!(recipient, DamageRecipient::Object { object, amount }
                    if object == attached && *amount > CheckedI64::ZERO)
            })
        })
        .then_some(DamageAffected::Object(*attached))
}

pub(super) fn can_receive_redirected_damage(
    query: &crate::game::query::RulesQuery<'_>,
    object: vizier_core::ObjectId,
) -> bool {
    if query.object(object).is_none_or(|state| {
        state.location != query.location(crate::state::ZoneKind::Battlefield, None)
            || !matches!(&state.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.phased_out)
    }) {
        return false;
    }
    let Ok(current) = query.current_characteristics(object) else {
        return false;
    };
    [
        vizier_content_magic::PermanentType::Creature,
        vizier_content_magic::PermanentType::Planeswalker,
    ]
    .into_iter()
    .any(|kind| {
        query
            .pack
            .permanent_type_id(kind)
            .is_some_and(|id| current.type_line.card_types.contains(&id))
    })
}

pub(super) fn candidates(
    query: &crate::game::query::RulesQuery<'_>,
    damage: &DamageEvent,
    effect: &EffectState,
    affected: DamageAffected,
    candidates: &mut Vec<super::PreventionCandidate>,
) -> Result<(), EngineFault> {
    let EffectKind::Replacement(replacement) = &effect.kind else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let DamageAffected::Object(attached) = affected else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let mut sources = std::collections::BTreeSet::new();
    for assignment in &damage.assignments {
        if assignment.recipients.iter().any(|recipient| matches!(recipient,
            DamageRecipient::Object { object, amount } if *object == attached && *amount > CheckedI64::ZERO
        )) {
            sources.insert(query.reference_object(&assignment.source).ok_or(EngineFault::ProgramEvaluation)?.id);
        }
    }
    for object in sources {
        candidates.push(super::PreventionCandidate {
            interception: super::DamageInterception::EffectForObject {
                effect: effect.id,
                object,
            },
            affected,
            priority: replacement.priority,
            kind: super::DamageInterceptionKind::Redirection,
            source: super::live_rules_source(&effect.source),
        });
    }
    Ok(())
}

pub(super) fn apply_selected(
    query: &crate::game::query::RulesQuery<'_>,
    damage: &mut DamageEvent,
    effect: crate::state::EffectId,
    source: vizier_core::ObjectId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let reference = damage
        .assignments
        .iter()
        .find_map(|assignment| {
            (query.reference_object(&assignment.source)?.id == source)
                .then(|| assignment.source.clone())
        })
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let before = query
        .effect(effect)
        .cloned()
        .ok_or(EngineFault::ProgramEvaluation)?;
    apply(query.address().game, damage, before, &reference, mutations)
}

pub(super) fn apply(
    game: GameInstanceId,
    damage: &mut DamageEvent,
    before: EffectState,
    selected_source: &ObjectReference,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let EffectKind::Replacement(replacement) = &before.kind else {
        return Err(EngineFault::ProgramEvaluation);
    };
    if replacement.predicate != Some(ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE) {
        return Err(EngineFault::ProgramEvaluation);
    }
    let [
        TypedValue::Player(_),
        TypedValue::Object(ObjectReference::Live(attached)),
        destination,
    ] = before.captured.as_slice()
    else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let remaining = replacement
        .remaining
        .filter(|amount| *amount > CheckedI64::ZERO)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let mut shield = Shield::new(remaining);
    let mut redirected = false;
    for assignment in &mut damage.assignments {
        if selected_source != &assignment.source {
            continue;
        }
        let mut additions = Vec::new();
        for recipient in &mut assignment.recipients {
            let DamageRecipient::Object { object, amount } = recipient else {
                continue;
            };
            if *object != *attached
                || *amount <= CheckedI64::ZERO
                || shield.remaining() == CheckedI64::ZERO
            {
                continue;
            }
            let original = *amount;
            shield
                .apply(std::iter::once(&mut *amount))
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            let applied = original
                .checked_sub(*amount)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            let redirected_to = match destination {
                TypedValue::Player(player) => DamageRecipient::Player {
                    game,
                    player: *player,
                    amount: applied,
                },
                TypedValue::Object(ObjectReference::Live(object)) => DamageRecipient::Object {
                    object: *object,
                    amount: applied,
                },
                _ => return Err(EngineFault::ProgramEvaluation),
            };
            additions.push(redirected_to);
            redirected = true;
        }
        assignment
            .recipients
            .retain(|recipient| recipient.amount() > CheckedI64::ZERO);
        assignment.recipients.extend(additions);
    }
    if !redirected {
        return Err(EngineFault::ProgramEvaluation);
    }
    mutations.push(MagicEventKind::EffectRemoved {
        effect: before.id,
        before: Box::new(before),
    });
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::state::{
        DAMAGE_PREVENTION_REPLACEMENT_CLASS, DamageSourceAssignment, Duration, EffectId,
        GameInstanceId, ObjectReference, ReplacementEffect, RulesSource, Timestamp,
    };
    use vizier_content_magic::ProgramId;
    use vizier_core::{ObjectId, PlayerId};
    use vizier_rules::ProposalKind;

    pub(in crate::game) fn redirects_only_one_point_from_damage_to_the_attached_object() {
        let (mut engine, _, _, departed, _) =
            crate::game::test_support::setup_two_bears(vizier_core::MatchId([64; 16]));
        assert!(can_receive_redirected_damage(
            &engine.rules_query(),
            departed
        ));
        crate::game::test_support::move_to_zone(
            &mut engine,
            departed,
            crate::state::ZoneKind::Graveyard,
            Some(PlayerId(1)),
            crate::state::ObjectRole::ZoneCard,
            901,
        );
        assert!(!can_receive_redirected_damage(
            &engine.rules_query(),
            departed
        ));
        let attached = ObjectId::from_parts(1, 1);
        let source = ObjectId::from_parts(2, 1);
        let destination = ObjectId::from_parts(3, 1);
        let effect = EffectState {
            id: EffectId::from_parts(1, 1),
            game: GameInstanceId::from_index(0),
            flow: None,
            source: RulesSource::Object(ObjectReference::Live(source)),
            controller: Some(PlayerId(1)),
            created_at: Timestamp(1),
            duration: Duration::Permanent,
            program: ProgramId::from_index(0),
            kind: EffectKind::Replacement(ReplacementEffect {
                proposal_kind: ProposalKind::Damage,
                predicate: Some(ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE),
                priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                remaining: Some(1_i64.into()),
            }),
            captured: vec![
                TypedValue::Player(PlayerId(1)),
                TypedValue::Object(ObjectReference::Live(attached)),
                TypedValue::Object(ObjectReference::Live(destination)),
            ],
        };
        let mut damage = DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Object {
                    object: attached,
                    amount: 3_i64.into(),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: Vec::new(),
        };
        let mut mutations = Vec::new();
        apply(
            GameInstanceId::from_index(0),
            &mut damage,
            effect.clone(),
            &ObjectReference::Live(source),
            &mut mutations,
        )
        .expect("matching damage is redirected");
        assert_eq!(damage.assignments[0].recipients.len(), 2);
        assert_eq!(damage.assignments[0].recipients[0].amount().get(), 2);
        assert_eq!(damage.assignments[0].recipients[1].amount().get(), 1);
        assert!(matches!(
            &damage.assignments[0].recipients[1],
            DamageRecipient::Object { object, .. } if *object == destination
        ));
        assert_eq!(mutations.len(), 1);
        // Each source is a distinct eligible object operand. Selecting either
        // source leaves the simultaneous damage from the other source intact.
        for selected in [source, destination] {
            let mut batch = DamageEvent {
                results: Vec::new(),
                assignments: [source, destination]
                    .into_iter()
                    .map(|source| DamageSourceAssignment {
                        source: ObjectReference::Live(source),
                        combat: true,
                        deathtouch: source == destination,
                        infect: None,
                        recipients: vec![DamageRecipient::Object {
                            object: attached,
                            amount: 3_i64.into(),
                        }],
                        exceptions: crate::state::DamageExceptions::default(),
                    })
                    .collect(),
                prevention: Vec::new(),
            };
            let mut changes = Vec::new();
            apply(
                GameInstanceId::from_index(0),
                &mut batch,
                effect.clone(),
                &ObjectReference::Live(selected),
                &mut changes,
            )
            .expect("selected source");
            for assignment in &batch.assignments {
                assert!(assignment.combat);
                assert_eq!(
                    assignment.recipients[0].amount().get(),
                    if assignment.source == ObjectReference::Live(selected) {
                        2
                    } else {
                        3
                    }
                );
                assert_eq!(
                    assignment.recipients.len(),
                    if assignment.source == ObjectReference::Live(selected) {
                        2
                    } else {
                        1
                    }
                );
            }
            assert_eq!(changes.len(), 1);
        }
    }
}
