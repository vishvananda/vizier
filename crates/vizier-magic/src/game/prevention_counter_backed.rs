//! Counter-backed prevention pays its additional effect on unpreventable damage.

use super::{
    CounterChanges, DamageEvent, DamageRecipient, EngineFault, RulesQuery, recipient_amount,
};
use vizier_core::{CheckedI64, ObjectId};

impl RulesQuery<'_> {
    pub(super) fn apply_counter_prevention(
        &self,
        damage: &mut DamageEvent,
        object: ObjectId,
        counter: crate::state::CounterKindId,
        changes: &mut CounterChanges,
    ) -> Result<(), EngineFault> {
        let object_state = self.object(object).ok_or(EngineFault::ProgramEvaluation)?;
        let entry = changes.entry((object, counter)).or_insert_with(|| {
            let before = object_state
                .counters
                .get(&counter)
                .copied()
                .unwrap_or(CheckedI64::ZERO);
            (before, before)
        });
        for assignment in &mut damage.assignments {
            let restricted = super::super::damage_prevention_prohibition::holds_for(
                self,
                &assignment.source,
                assignment.combat,
            )
                || super::super::damage_interception_policy::forbids_creature_interception(
                    self,
                    &assignment.source,
                ) && super::super::damage_interception_policy::is_creature(self, object)?;
            for recipient in &mut assignment.recipients {
                let DamageRecipient::Object {
                    object: recipient,
                    amount,
                } = recipient
                else {
                    continue;
                };
                if *recipient != object || *amount == CheckedI64::ZERO {
                    continue;
                }
                let prevented = (*amount).min(entry.1);
                if !restricted {
                    *amount = amount
                        .checked_sub(prevented)
                        .map_err(|_| EngineFault::ProgramEvaluation)?;
                }
                entry.1 = entry
                    .1
                    .checked_sub(prevented)
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
            }
            assignment
                .recipients
                .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
        }
        Ok(())
    }
}
