//! One-object sacrifices use the kernel's validated object-payment procedure.
use super::super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::{LastKnownId, ObjectReference, StackChoices, ZoneChangeRequest, ZoneMoveReason};
use vizier_content_magic::AdditionalCostDefinition;
use vizier_core::{ObjectId, PlayerId};

struct Rules<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &'a AdditionalCostDefinition,
    choices: &'a StackChoices,
    preceding_zone_changes: usize,
}

impl vizier_engine::object_cost::ObjectCostRules for Rules<'_> {
    type Choice = ObjectReference;
    type Object = ObjectId;
    type Paid = (ZoneChangeRequest, LastKnownId);
    type Error = ();
    fn resolve(&self, choice: &Self::Choice) -> Result<ObjectId, ()> {
        match choice {
            ObjectReference::Live(object) => Ok(*object),
            ObjectReference::LastKnown(_) => Err(()),
        }
    }
    fn repeated(&self) {}
    fn eligible(&self, object: &ObjectId) -> Result<(), ()> {
        self.engine
            .additional_cost_object_matches(
                self.player,
                self.subject,
                self.cost,
                *object,
                self.choices,
            )
            .then_some(())
            .ok_or(())
    }
    fn pay(&mut self, object: &ObjectId) -> Result<Self::Paid, ()> {
        let owner = self.engine.owner(*object).ok_or(())?;
        let index = self
            .engine
            .state
            .last_known
            .len()
            .checked_add(self.preceding_zone_changes)
            .ok_or(())?;
        Ok((
            self.engine
                .additional_cost_move(*object, owner)
                .with_reason(ZoneMoveReason::Sacrifice),
            LastKnownId::from_index(u32::try_from(index).map_err(|_| ())?),
        ))
    }
}

impl MagicEngine {
    pub(in crate::game) fn plan_single_sacrifice_cost(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        choices: &StackChoices,
        objects: &[ObjectReference],
        cost: &AdditionalCostDefinition,
        preceding_zone_changes: usize,
    ) -> Option<(ZoneChangeRequest, LastKnownId)> {
        if objects.len() != 1 {
            return None;
        }
        vizier_engine::object_cost::execute(
            &mut Rules {
                engine: self,
                player,
                subject,
                cost,
                choices,
                preceding_zone_changes,
            },
            objects,
        )
        .ok()?
        .pop()
    }
}

pub(super) fn is_cost(cost: &AdditionalCostDefinition) -> bool {
    matches!(
        cost,
        AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken
            | AdditionalCostDefinition::SacrificeAttachedCreature
            | AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
            | AdditionalCostDefinition::SacrificePermanent(_)
            | AdditionalCostDefinition::SacrificePermanentOrPay { .. }
            | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
            | AdditionalCostDefinition::Alternatives { .. }
            | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
            | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
            | AdditionalCostDefinition::SacrificeTokenSubtype(_)
    )
}
