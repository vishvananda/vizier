//! Reconstruct the simultaneous legend batch from a fenced battlefield and
//! its retained survivor answers. No answer applies a state-based action.
use super::{EngineFault, LegendGroup};
use crate::CardPack;
use crate::game::query::RulesQuery;
use crate::state::{CharacteristicRules, MagicState};
use vizier_core::{ObjectId, PlayerId};
use vizier_engine::decision_batch::DecisionBatch;

pub(in crate::game) struct Decisions {
    batch: DecisionBatch<LegendGroup, ObjectId>,
    order: Vec<PlayerId>,
}

impl Decisions {
    pub(in crate::game) fn empty() -> Self {
        Self {
            batch: DecisionBatch::new(Vec::new()),
            order: Vec::new(),
        }
    }

    pub(in crate::game) fn derive(
        state: &MagicState,
        pack: &CardPack,
        rules: &CharacteristicRules,
        checked: bool,
        answers: &[ObjectId],
    ) -> Result<Self, EngineFault> {
        let order = RulesQuery::new(state, pack, rules).players_in_apnap_order_iter();
        let mut groups = super::groups(state, pack, rules, checked)?;
        let order: Vec<_> = if groups.is_empty() {
            Vec::new()
        } else {
            order.collect()
        };
        if groups
            .iter()
            .any(|group| !order.contains(&group.controller))
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        groups.sort_by_key(|group| {
            (
                order.iter().position(|player| *player == group.controller),
                group.name,
            )
        });
        let mut decisions = Self {
            batch: DecisionBatch::new(groups),
            order,
        };
        for answer in answers {
            decisions.answer(*answer)?;
        }
        Ok(decisions)
    }

    pub(in crate::game) fn pending(&self) -> Option<&LegendGroup> {
        self.batch.pending().next()
    }

    /// A player may answer their name groups in either order (CR 101.4c).
    pub(in crate::game) fn candidates(&self) -> Vec<ObjectId> {
        let Some(first) = self.pending() else {
            return Vec::new();
        };
        self.batch
            .pending()
            .take_while(|group| group.controller == first.controller)
            .flat_map(|group| group.permanents.iter().copied())
            .collect()
    }

    pub(in crate::game) fn answer(&mut self, survivor: ObjectId) -> Result<(), EngineFault> {
        let index = self
            .batch
            .choices()
            .iter()
            .position(|group| group.permanents.contains(&survivor))
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        self.batch
            .answer(
                index,
                survivor,
                |group| {
                    self.order
                        .iter()
                        .position(|player| *player == group.controller)
                },
                |group, answer| group.permanents.contains(answer),
            )
            .map_err(|_| EngineFault::InvalidInFlightChoices)
    }

    pub(in crate::game) fn deferred_objects(&self) -> std::collections::BTreeSet<ObjectId> {
        self.batch
            .pending()
            .flat_map(|group| group.permanents.iter().copied())
            .collect()
    }

    pub(in crate::game) fn chosen_victims(&self) -> Result<Vec<ObjectId>, EngineFault> {
        let mut victims = Vec::new();
        for (group, survivor) in self.batch.iter() {
            if let Some(survivor) = survivor {
                victims.extend(
                    vizier_engine::uniqueness::excluded(&group.permanents, survivor)
                        .ok_or(EngineFault::InvalidInFlightChoices)?
                        .copied(),
                );
            }
        }
        Ok(victims)
    }

    pub(in crate::game) fn victims(&self) -> Result<Vec<ObjectId>, EngineFault> {
        if !self.batch.is_complete() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let mut victims = Vec::new();
        for (group, survivor) in self.batch.iter() {
            let survivor = survivor
                .as_ref()
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            victims.extend(
                vizier_engine::uniqueness::excluded(&group.permanents, survivor)
                    .ok_or(EngineFault::InvalidInFlightChoices)?
                    .copied(),
            );
        }
        Ok(victims)
    }
}
