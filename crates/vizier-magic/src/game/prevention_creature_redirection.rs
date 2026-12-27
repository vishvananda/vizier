#[allow(
    clippy::wildcard_imports,
    reason = "this private prevention shard shares its parent's local candidate types"
)]
use super::*;

impl RulesQuery<'_> {
    pub(super) fn add_creature_damage_redirection_candidates(
        &self,
        candidates: &mut Vec<PreventionCandidate>,
        damage: &DamageEvent,
        consumed: &BTreeSet<DamageInterception>,
        effect_id: EffectId,
        effect: &EffectState,
        replacement: &crate::state::ReplacementEffect,
    ) -> Result<(), EngineFault> {
        for object in self.creature_damage_targets(damage)? {
            if self.damage_interception_restricted(DamageAffected::Object(object))
                || consumed_effect_for_object(consumed, effect_id, object)
            {
                continue;
            }
            candidates.push(PreventionCandidate {
                interception: DamageInterception::EffectForObject {
                    effect: effect_id,
                    object,
                },
                affected: DamageAffected::Object(object),
                priority: replacement.priority,
                kind: DamageInterceptionKind::Redirection,
                source: live_rules_source(&effect.source),
            });
            candidates.push(PreventionCandidate {
                interception: DamageInterception::DeclineForObject {
                    effect: effect_id,
                    object,
                },
                affected: DamageAffected::Object(object),
                priority: replacement.priority,
                kind: DamageInterceptionKind::Decline,
                source: live_rules_source(&effect.source),
            });
        }
        Ok(())
    }

    fn creature_damage_targets(&self, damage: &DamageEvent) -> Result<Vec<ObjectId>, EngineFault> {
        let Some(creature) = self.pack.creature_type() else {
            return Ok(Vec::new());
        };
        let mut targets = BTreeSet::new();
        for object in damage.assignments.iter().flat_map(|assignment| {
            assignment
                .recipients
                .iter()
                .filter_map(|recipient| match recipient {
                    DamageRecipient::Object { object, amount } if *amount > CheckedI64::ZERO => {
                        Some(*object)
                    }
                    DamageRecipient::Player { .. } | DamageRecipient::Object { .. } => None,
                })
        }) {
            if self
                .current_characteristics(object)
                .map_err(|_| EngineFault::Characteristics)?
                .type_line
                .card_types
                .contains(&creature)
            {
                targets.insert(object);
            }
        }
        Ok(targets.into_iter().collect())
    }

    pub(super) fn damage_choice_player_for_candidates(
        &self,
        affected: DamageAffected,
        candidates: &[&PreventionCandidate],
    ) -> Result<PlayerId, EngineFault> {
        self.creature_redirection_controller(candidates)
            .map_or_else(|| self.damage_choice_player(affected), Ok)
    }

    pub(super) fn creature_redirection_controller(
        &self,
        candidates: &[&PreventionCandidate],
    ) -> Option<PlayerId> {
        let id = optional_creature_redirection_effect(candidates.first()?.interception)?;
        let effect = self.effect(id)?;
        let EffectKind::Replacement(replacement) = &effect.kind else {
            return None;
        };
        if replacement.predicate == Some(CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE)
            && candidates.iter().all(|candidate| {
                optional_creature_redirection_effect(candidate.interception) == Some(id)
            })
        {
            return effect.controller;
        }
        None
    }

    pub(super) fn apply_creature_damage_redirection(
        &self,
        damage: &mut DamageEvent,
        effect: EffectId,
        target: ObjectId,
    ) -> Result<(), EngineFault> {
        let before = self.effect(effect).ok_or(EngineFault::ProgramEvaluation)?;
        let EffectKind::Replacement(replacement) = &before.kind else {
            return Err(EngineFault::ProgramEvaluation);
        };
        if replacement.predicate != Some(CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE) {
            return Err(EngineFault::ProgramEvaluation);
        }
        let [TypedValue::Player(player)] = before.captured.as_slice() else {
            return Err(EngineFault::ProgramEvaluation);
        };
        let mut redirected = CheckedI64::ZERO;
        for assignment in &mut damage.assignments {
            for recipient in &mut assignment.recipients {
                let DamageRecipient::Object { object, amount } = recipient else {
                    continue;
                };
                if *object != target || *amount <= CheckedI64::ZERO {
                    continue;
                }
                redirected = redirected
                    .checked_add(*amount)
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
                *recipient = DamageRecipient::Player {
                    game: self.address().game,
                    player: *player,
                    amount: *amount,
                };
            }
        }
        (redirected > CheckedI64::ZERO)
            .then_some(())
            .ok_or(EngineFault::ProgramEvaluation)
    }
}

pub(super) fn consumed_effect_for_object(
    consumed: &BTreeSet<DamageInterception>,
    effect: EffectId,
    object: ObjectId,
) -> bool {
    consumed.iter().any(|interception| match interception {
        DamageInterception::Effect(candidate) => *candidate == effect,
        DamageInterception::EffectForObject {
            effect: candidate,
            object: candidate_object,
        }
        | DamageInterception::DeclineForObject {
            effect: candidate,
            object: candidate_object,
        } => *candidate == effect && *candidate_object == object,
        DamageInterception::StaticAbility { .. }
        | DamageInterception::StaticAbilityForOccurrence { .. }
        | DamageInterception::StaticAbilityForAffected { .. }
        | DamageInterception::CounterBacked { .. }
        | DamageInterception::ShieldCounter { .. }
        | DamageInterception::EffectPart { .. } => false,
    })
}

pub(super) fn optional_creature_redirection_effect(
    interception: DamageInterception,
) -> Option<EffectId> {
    match interception {
        DamageInterception::EffectForObject { effect, .. }
        | DamageInterception::DeclineForObject { effect, .. } => Some(effect),
        DamageInterception::Effect(_)
        | DamageInterception::StaticAbility { .. }
        | DamageInterception::StaticAbilityForOccurrence { .. }
        | DamageInterception::StaticAbilityForAffected { .. }
        | DamageInterception::CounterBacked { .. }
        | DamageInterception::ShieldCounter { .. }
        | DamageInterception::EffectPart { .. } => None,
    }
}
