//! Borrow Magic's existing prevention continuation for the shared driver.

use super::{DamageAffected, DamageInterception, EngineFault, PreventionCandidate, RulesQuery};
use crate::state::{DamagePreventionProgress, ReplacementClassId};
use std::collections::BTreeSet;
use vizier_core::PlayerId;

fn occurrence_topology_unchanged(
    before: &crate::state::DamageEvent,
    after: &crate::state::DamageEvent,
) -> bool {
    before.assignments.len() == after.assignments.len()
        && before
            .assignments
            .iter()
            .zip(&after.assignments)
            .all(|(left, right)| {
                left.source == right.source && left.recipients.len() == right.recipients.len()
            })
}

fn proposal_without_receipts(damage: &crate::state::DamageEvent) -> crate::state::DamageEvent {
    let mut proposal = damage.clone();
    proposal.prevention.clear();
    proposal
}

pub(super) struct Rules<'a, 'state> {
    pub query: &'a RulesQuery<'state>,
    pub progress: &'a mut DamagePreventionProgress,
}

impl vizier_engine::damage_interception::Rules for Rules<'_, '_> {
    type Candidate = PreventionCandidate;
    type Key = DamageInterception;
    type Affected = DamageAffected;
    type Priority = ReplacementClassId;
    type Player = PlayerId;
    type Error = EngineFault;

    fn candidates(&mut self) -> Result<Vec<Self::Candidate>, Self::Error> {
        let mut candidates = self.query.prevention_candidates(
            &self.progress.damage,
            &self.progress.consumed,
            &self.progress.counter_changes,
        )?;
        if !self.query.live_static_restrictions()?.iter().any(|rule| {
            rule.restriction == vizier_content_magic::StaticRestriction::DoubleDamageFromControlledOddManaSources
        }) {
            return Ok(candidates);
        }
        let ledger = crate::state::damage_occurrence_ledger::DamageOccurrenceLedger::from_event(
            &proposal_without_receipts(&self.progress.damage),
        )
        .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        let mut odd = Vec::new();
        for offer in super::super::damage::odd_replacement::offers(*self.query, &ledger)? {
            let interception = DamageInterception::StaticAbilityForOccurrence {
                source: offer.effect.source,
                program: offer.effect.program,
                occurrence: offer.occurrence.0,
            };
            if !self.progress.consumed.contains(&interception) {
                odd.push(PreventionCandidate {
                    interception,
                    affected: offer.affected,
                    priority: crate::state::DAMAGE_PREVENTION_REPLACEMENT_CLASS,
                    kind: crate::DamageInterceptionKind::Replacement,
                    source: Some(offer.effect.source),
                });
            }
        }
        candidates.extend(odd);
        Ok(candidates)
    }
    fn key(candidate: &Self::Candidate) -> Self::Key {
        candidate.interception
    }
    fn affected(candidate: &Self::Candidate) -> Self::Affected {
        candidate.affected
    }
    fn priority(candidate: &Self::Candidate) -> Self::Priority {
        candidate.priority
    }
    fn players(&self) -> Vec<Self::Player> {
        self.query.players_in_apnap_order()
    }
    fn chooser(
        &self,
        affected: Self::Affected,
        candidates: &[&PreventionCandidate],
    ) -> Option<Self::Player> {
        self.query
            .damage_choice_player_for_candidates(affected, candidates)
            .ok()
    }
    fn choice_order(&self, affected: Self::Affected, candidates: &[&PreventionCandidate]) -> u64 {
        if let DamageAffected::Object(object) = affected
            && self
                .query
                .creature_redirection_controller(candidates)
                .is_some()
            && let Some(crate::state::ObjectRole::Permanent(permanent)) =
                self.query.object(object).map(|row| &row.role)
        {
            return permanent.battlefield_timestamp.0;
        }
        0
    }
    fn equivalent(&self, left: &Self::Candidate, right: &Self::Candidate) -> bool {
        self.query.interceptions_equivalent(left, right)
    }
    fn consumed(&self) -> &BTreeSet<Self::Key> {
        &self.progress.consumed
    }
    fn consumed_mut(&mut self) -> &mut BTreeSet<Self::Key> {
        &mut self.progress.consumed
    }
    fn apply(&mut self, candidate: &Self::Candidate) -> Result<(), Self::Error> {
        if let DamageInterception::StaticAbilityForOccurrence {
            source,
            program,
            occurrence,
        } = candidate.interception
        {
            let original = proposal_without_receipts(&self.progress.damage);
            let mut ledger =
                crate::state::damage_occurrence_ledger::DamageOccurrenceLedger::from_event(
                    &original,
                )
                .map_err(|_| EngineFault::InvalidInFlightCursor)?;
            let offer = super::super::damage::odd_replacement::offers(*self.query, &ledger)?
                .into_iter()
                .find(|offer| {
                    offer.occurrence.0 == occurrence
                        && offer.effect.source == source
                        && offer.effect.program == program
                        && offer.affected == candidate.affected
                })
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            if !super::super::damage::odd_replacement::apply(
                *self.query,
                &mut ledger,
                offer.chooser,
                offer,
            )? {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            let mut projected = ledger
                .materialize_unredirected(&original)
                .map_err(|_| EngineFault::InvalidInFlightCursor)?;
            projected
                .prevention
                .clone_from(&self.progress.damage.prevention);
            self.progress.damage = projected;
            return Ok(());
        }
        let prior_damage = self.progress.damage.clone();
        let odd_active = self.query.live_static_restrictions()?.iter().any(|rule| {
            rule.restriction == vizier_content_magic::StaticRestriction::DoubleDamageFromControlledOddManaSources
        });
        // Effect-backed redirects can remove one recipient and append another,
        // preserving the count while changing ordinal ancestry. Only the audited
        // static redirection mutates each recipient in place.
        if odd_active
            && candidate.kind == crate::DamageInterceptionKind::Redirection
            && !matches!(
                candidate.interception,
                DamageInterception::StaticAbility { .. }
            )
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let observing = if candidate.kind == crate::DamageInterceptionKind::Prevention {
            Some(super::receipts::capture(&self.progress.damage)?)
        } else {
            None
        };
        // Damage that cannot be prevented is still changed by a rule that
        // only changes its amount (rule 615.12).
        let replaces_amount = candidate.kind == crate::DamageInterceptionKind::Replacement
            && matches!(
                candidate.interception,
                DamageInterception::StaticAbilityForAffected { .. } | DamageInterception::Effect(_)
            );
        let counts = self.query.changes_counters(candidate.interception)?;
        let mut mutations = Vec::new();
        let mut apply = |damage: &mut crate::state::DamageEvent| {
            self.query.apply_prevention_candidate(
                damage,
                candidate,
                &mut mutations,
                &mut self.progress.life_gains,
                &mut self.progress.counter_changes,
                &mut self.progress.consumed,
            )
        };
        if replaces_amount
            || counts
            || matches!(
                candidate.interception,
                DamageInterception::CounterBacked { .. } | DamageInterception::ShieldCounter { .. }
            )
        {
            apply(&mut self.progress.damage)?;
        } else {
            super::super::damage_interception_policy::apply(
                self.query,
                &mut self.progress.damage,
                apply,
            )?;
        }
        super::damage_rule::note_replaced(
            self.query,
            self.progress,
            &prior_damage,
            candidate.interception,
        )?;
        if candidate.kind == crate::DamageInterceptionKind::Redirection {
            super::damage_rule::follow_redirection(
                &mut self.progress.consumed,
                &prior_damage,
                &self.progress.damage,
            );
            super::damage_rule::follow_added(
                &mut self.progress.consumed,
                &prior_damage,
                &self.progress.damage,
                candidate.affected,
            );
        }
        if odd_active && !occurrence_topology_unchanged(&prior_damage, &self.progress.damage) {
            // Split/merge applications do not yet expose stable ancestry.
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if let Some(before) = observing {
            super::receipts::append(
                self.query,
                &mut self.progress.damage,
                candidate.interception,
                before,
            )?;
        }
        super::progress::retain_effects(self.progress, &mut mutations, candidate.interception)
    }
    fn invalid_choice(&self) -> Self::Error {
        EngineFault::InvalidInFlightCursor
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{
        DamageEvent, DamageRecipient, DamageSourceAssignment, GameInstanceId, GameInt,
        ObjectReference,
    };
    use vizier_core::{ObjectId, PlayerId};

    #[test]
    fn in_place_redirection_and_prevention_keep_occurrences_but_split_refuses() {
        let object = ObjectId::from_parts(1, 1);
        let player = DamageRecipient::Player {
            game: GameInstanceId::from_index(1),
            player: PlayerId(2),
            amount: GameInt::new(3),
        };
        let original = DamageEvent {
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(object),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![player, player],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: vec![],
            results: vec![],
        };
        let mut redirected = original.clone();
        redirected.assignments[0].recipients[0] = DamageRecipient::Object {
            object,
            amount: GameInt::new(3),
        };
        assert!(occurrence_topology_unchanged(&original, &redirected));
        redirected.assignments[0].recipients[1] = DamageRecipient::Player {
            game: GameInstanceId::from_index(1),
            player: PlayerId(2),
            amount: GameInt::new(1),
        };
        assert!(occurrence_topology_unchanged(&original, &redirected));
        redirected.assignments[0].recipients.push(player);
        assert!(!occurrence_topology_unchanged(&original, &redirected));
        let mut shifted = original.clone();
        shifted
            .assignments
            .insert(0, shifted.assignments[0].clone());
        assert!(
            !occurrence_topology_unchanged(&original, &shifted),
            "an inserted identical hit cannot keep the old occurrence ordinals"
        );
    }
}
