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
        let shield_after = prevention
            .shield
            .checked_sub(prevented)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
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
        if consume_after_match || shield_after == CheckedI64::ZERO {
            mutations.push(MagicEventKind::EffectRemoved {
                effect: id,
                before: Box::new(before),
            });
        } else {
            let mut after = before.clone();
            let EffectKind::Prevention(after_prevention) = &mut after.kind else {
                unreachable!("cloned prevention effect")
            };
            after_prevention.shield = shield_after;
            mutations.push(MagicEventKind::EffectChanged {
                effect: id,
                before: Box::new(before),
                after: Box::new(after),
            });
        }
        Ok(())
    }
}
