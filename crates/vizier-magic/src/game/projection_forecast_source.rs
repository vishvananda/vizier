//! A revealed forecast announcement retains only its printed source capture.
use super::MagicEngine;
use crate::state::{LastKnownId, ObjectReference, ObjectRole, StackAbilityKind, VisibilityScope};

impl MagicEngine {
    pub(in crate::game) fn public_forecast_source_snapshot(&self, id: LastKnownId) -> bool {
        let Some(snapshot) = self.printed_hand_snapshot(id) else {
            return false;
        };
        let announced = |state: &crate::state::ObjectState| {
            let ObjectRole::StackAbility(ability) = &state.role else {
                return false;
            };
            ability.kind == StackAbilityKind::Activated
                && ability.source == ObjectReference::LastKnown(id)
                && ability.controller == snapshot.effective_owner
                && snapshot
                    .characteristics
                    .abilities
                    .contains(&ability.definition)
                && self
                    .pack
                    .catalog()
                    .ability(ability.definition)
                    .is_some_and(crate::game::forecast::is_ability)
                && ability.activation_cost.is_some()
        };
        let query = self.rules_query();
        self.stack_objects()
            .iter()
            .copied()
            .chain(self.active_flow().stack.live_resolving())
            .any(|object| {
                query
                    .resolution_object(object)
                    .or_else(|| query.object(object))
                    .is_some_and(announced)
            })
            || query.effects().any(|(_, effect)| {
                effect.source == crate::state::RulesSource::Object(ObjectReference::LastKnown(id))
                    && effect.controller == Some(snapshot.effective_owner)
                    && snapshot
                        .characteristics
                        .abilities
                        .iter()
                        .filter_map(|id| self.pack.catalog().ability(*id))
                        .any(|ability| {
                            crate::game::forecast::is_ability(ability)
                                && ability.programs.resolution == Some(effect.program)
                        })
            })
            || self.state.last_known.iter().any(|(_, record)| {
                record.game == snapshot.game
                    && record.visibility == VisibilityScope::Public
                    && announced(&record.object)
            })
    }
}
