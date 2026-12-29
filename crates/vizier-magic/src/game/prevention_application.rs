//! Apply a selected prevention shield and retain its consumption and life-gain consequences.
#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

impl RulesQuery<'_> {
    pub(super) fn apply_persisted_prevention(
        &self,
        damage: &mut DamageEvent,
        id: EffectId,
        shares: Option<super::described::split::Shares>,
        mutations: &mut Vec<MagicEventKind>,
        life_gains: &mut BTreeMap<PlayerId, CheckedI64>,
    ) -> Result<(), EngineFault> {
        let before = self
            .effect(id)
            .cloned()
            .ok_or(EngineFault::ProgramEvaluation)?;
        let EffectKind::Prevention(prevention) = &before.kind else {
            return self.apply_persisted_redirection(damage, before, mutations);
        };
        let general = super::described::is_general(&before);
        if general
            && super::described::kind(self, &before)? != super::DamageInterceptionKind::Prevention
        {
            return super::described::alter(self, damage, before, mutations, shares);
        }
        let ends_general = general && super::described::ends_after_match(self, &before)?;
        let consume_after_match = ends_general
            || matches!(
                prevention.predicate,
                Some(
                    FILTERED_CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
                        | CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
                        | CHOSEN_SOURCE_OBJECT_DAMAGE_PREVENTION_PREDICATE
                        | CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE
                        | CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE
                        | CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE
                        | CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE
                )
            );
        let prevented = match prevention.predicate {
            Some(
                CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
                | CHOSEN_SOURCE_OBJECT_DAMAGE_PREVENTION_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE,
            ) => prevent_chosen_source(damage, &before.captured, prevention.shield)?,
            Some(CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE) => {
                super::target_chosen_source::prevent_chosen_source_to_target(
                    damage,
                    &before.captured,
                    prevention.shield,
                )?
            }
            Some(FILTERED_CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE) => {
                prevent_filtered_chosen_source(self, damage, &before.captured, prevention.shield)?
            }
            Some(CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE) => {
                prevent_chosen_source_half(damage, &before.captured)?
            }
            Some(COMBAT_DAMAGE_PREVENTION_PREDICATE) => {
                prevent_combat_damage(damage, prevention.shield)?
            }
            Some(OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE) => {
                prevent_object_combat_damage(damage, &before.captured, prevention.shield)?
            }
            Some(SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE) => {
                prevent_source_combat_damage(damage, &before.captured, prevention.shield)?
            }
            Some(OBJECT_DAMAGE_PREVENTION_PREDICATE) => {
                prevent_object_damage(damage, &before.captured, prevention.shield)?
            }
            Some(CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE) => {
                prevent_chosen_unblocked_combat(damage, &before.captured)?
            }
            Some(crate::state::CREATED_DAMAGE_EFFECT_PREDICATE) => {
                super::described::prevent(self, damage, &before, prevention.shield, shares)?
            }
            _ => {
                let recipient = before
                    .captured
                    .first()
                    .ok_or(EngineFault::ProgramEvaluation)?;
                prevent_locked_recipient(damage, recipient, prevention.shield, |source| {
                    matches_damage_source_characteristics(self, prevention.predicate, source)
                })?
            }
        };
        // An effect that also counts what it can't prevent can prevent nothing
        // (rule 615.12).
        if prevented < CheckedI64::ZERO
            || prevented == CheckedI64::ZERO
                && !(general && super::described::counts_unpreventable(self, &before)?)
        {
            return Err(EngineFault::ProgramEvaluation);
        }
        let (shield_after, retained_shield) = shield_remainder(prevention, prevented)?;
        if prevented > CheckedI64::ZERO {
            damage
                .prevention
                .push(crate::state::DamagePrevention::Shield(
                    DamagePreventionResult {
                        effect: id,
                        prevented,
                        shield_before: prevention.shield,
                        shield_after,
                    },
                ));
        }
        let gains = if general {
            super::described::life_rider(self, &before)?
        } else if prevention.predicate == Some(CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE)
            && let Some(TypedValue::Player(player)) = before.captured.first()
        {
            Some(*player)
        } else {
            None
        };
        if let Some(player) = gains {
            let total = life_gains.entry(player).or_insert(CheckedI64::ZERO);
            *total = total
                .checked_add(prevented)
                .map_err(|_| EngineFault::LifeOverflow)?;
        }
        if consume_after_match || retained_shield == CheckedI64::ZERO {
            mutations.push(MagicEventKind::EffectRemoved {
                effect: id,
                before: Box::new(before),
            });
        } else {
            let mut after = before.clone();
            let EffectKind::Prevention(after_prevention) = &mut after.kind else {
                unreachable!("cloned prevention effect")
            };
            after_prevention.shield = retained_shield;
            mutations.push(MagicEventKind::EffectChanged {
                effect: id,
                before: Box::new(before),
                after: Box::new(after),
            });
        }
        Ok(())
    }
}

/// Source combat shields created by the typed prevention owner represent
/// "all damage until end of turn" using the maximum shield value. Each
/// receipt still records the finite amount prevented in that occurrence;
/// the persisted effect must remain available for later occurrences.
fn shield_remainder(
    prevention: &PreventionEffect,
    prevented: CheckedI64,
) -> Result<(CheckedI64, CheckedI64), EngineFault> {
    let receipt_after = prevention
        .shield
        .checked_sub(prevented)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let retained = if prevention.predicate == Some(SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE)
        && prevention.shield == CheckedI64::new(i64::MAX)
    {
        prevention.shield
    } else {
        receipt_after
    };
    Ok((receipt_after, retained))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_core::ObjectId;

    fn shield(predicate: Option<PredicateId>, amount: i64) -> PreventionEffect {
        PreventionEffect {
            proposal_kind: ProposalKind::Damage,
            predicate,
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            shield: CheckedI64::new(amount),
        }
    }

    #[test]
    fn source_combat_shield_remains_for_later_occurrences() {
        let source = ObjectId::from_parts(11, 1);
        let other = ObjectId::from_parts(12, 1);
        let recipient = ObjectId::from_parts(13, 1);
        let captured = [TypedValue::Object(ObjectReference::Live(source))];
        let mut effect = shield(Some(SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE), i64::MAX);
        for amount in [i64::MAX, 4] {
            let assignment = |source, combat, amount| DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Object {
                    object: recipient,
                    amount: CheckedI64::new(amount),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            };
            let mut damage = DamageEvent {
                results: Vec::new(),
                prevention: Vec::new(),
                assignments: vec![
                    assignment(source, true, amount),
                    assignment(source, false, 2),
                    assignment(other, true, 3),
                ],
            };
            let prevented =
                prevent_source_combat_damage(&mut damage, &captured, effect.shield).unwrap();
            assert_eq!(prevented.get(), amount);
            assert!(damage.assignments[0].recipients.is_empty());
            assert_eq!(
                recipient_amount(&damage.assignments[1].recipients[0]).get(),
                2
            );
            assert_eq!(
                recipient_amount(&damage.assignments[2].recipients[0]).get(),
                3
            );
            let (receipt_after, retained) = shield_remainder(&effect, prevented).unwrap();
            let receipt = DamagePreventionResult {
                effect: crate::state::EffectId::from_parts(1, 1),
                prevented,
                shield_before: effect.shield,
                shield_after: receipt_after,
            };
            assert!(receipt.is_valid());
            effect.shield = retained;
            assert_eq!(effect.shield.get(), i64::MAX);
        }
    }

    #[test]
    fn finite_and_other_shields_keep_normal_consumption() {
        for (predicate, before, prevented, expected) in [
            (Some(SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE), 5, 5, 0),
            (
                Some(OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE),
                i64::MAX,
                1,
                i64::MAX - 1,
            ),
        ] {
            let (receipt, retained) =
                shield_remainder(&shield(predicate, before), CheckedI64::new(prevented)).unwrap();
            assert_eq!(receipt.get(), expected);
            assert_eq!(retained.get(), expected);
        }
    }
}
