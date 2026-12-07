//! Prospective counted activation legality between sources in one payment.

use std::collections::BTreeMap;
use vizier_content_magic::ActivationConditionValue;

use vizier_core::{ObjectId, PlayerId};

use super::super::super::activation_timing::counted_condition;
use super::super::super::{CommandRejection, MagicEngine, ManaAbilityActivation, command};
use crate::state::{EventTransaction, LastKnownId, MagicState};

pub(in crate::game) fn needs_count(engine: &MagicEngine, source: ManaAbilityActivation) -> bool {
    engine.pack.has_counted_mana_conditions()
        && engine
            .effective_mana_ability_definition(source.source, source.ability_ordinal)
            .and_then(|ability| ability.activation.as_deref())
            .is_some_and(|activation| {
                activation.conditions.iter().any(|condition| {
                    matches!(
                        condition.value,
                        ActivationConditionValue::ActivatorObjectCount(_)
                    )
                })
            })
}

pub(super) struct Prefix<'a> {
    transaction: EventTransaction<'a>,
}

impl<'a> Prefix<'a> {
    pub(super) fn new(state: &'a mut MagicState) -> Self {
        Self {
            transaction: EventTransaction::new_production(
                state,
                command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            ),
        }
    }

    pub(super) fn allows(
        &self,
        engine: &MagicEngine,
        player: PlayerId,
        source: ManaAbilityActivation,
    ) -> bool {
        let Some(definition) =
            engine.effective_mana_ability_definition(source.source, source.ability_ordinal)
        else {
            return true;
        };
        let activation = definition
            .activation
            .as_deref()
            .expect("effective mana ability has activation metadata");
        let counted = activation.conditions.iter().filter_map(|condition| {
            if let ActivationConditionValue::ActivatorObjectCount(selector) = condition.value {
                Some((condition, selector))
            } else {
                None
            }
        });
        let mut counted = counted.peekable();
        if counted.peek().is_none() {
            return true;
        }
        let query = engine.query_environment().query(self.transaction.state());
        if !query.source_mana_ability_still_usable(source, definition, player) {
            return false;
        }
        counted.all(|(condition, selector)| {
            counted_condition::bounded(query, player, selector, condition.operand.max(1))
                .is_ok_and(|count| condition.comparison.holds(count, condition.operand))
        })
    }

    pub(super) fn advance(
        &mut self,
        engine: &MagicEngine,
        plan: command::BoundaryPlan,
        departures: Option<&mut BTreeMap<ObjectId, LastKnownId>>,
    ) -> Result<(), CommandRejection> {
        let first = self.transaction.state().last_known.len();
        engine
            .stage_payment_quote(&mut self.transaction, plan)
            .map_err(|_| CommandRejection::ManaSourceUnavailable)?;
        if let Some(departures) = departures {
            let state = self.transaction.state();
            let retained = &state.last_known;
            for index in first..retained.len() {
                let index =
                    u32::try_from(index).map_err(|_| CommandRejection::ManaSourceUnavailable)?;
                let id = LastKnownId::from_index(index);
                let capture = retained
                    .get(id)
                    .ok_or(CommandRejection::ManaSourceUnavailable)?;
                if state.active_object(capture.object.id).is_none() {
                    departures.insert(capture.object.id, id);
                }
            }
        }
        Ok(())
    }

    pub(super) fn persist(self) {
        self.transaction.persist_slice();
    }
}
