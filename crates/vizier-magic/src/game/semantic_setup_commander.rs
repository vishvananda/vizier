//! Restore public component designations while authoring a fresh independent root.
use super::{SemanticSetup, SemanticSetupError};
use crate::state::commander::{COMMANDER_DESIGNATION, COMMANDER_RULE};
use crate::state::{DesignationOccurrenceId, DesignationState, Duration, RulesSource, TypedValue};
use std::sync::Arc;
use vizier_core::ObjectId;

impl SemanticSetup {
    pub(in crate::game) fn restore_commander_component(
        &mut self,
        object: ObjectId,
        row: &crate::SemanticCommanderComponent,
    ) -> Result<(), SemanticSetupError> {
        let player = row.player;
        if self.failed
            || self.engine.player(player).is_none()
            || row
                .command_casts
                .keys()
                .chain(row.combat_damage.keys())
                .any(|player| self.engine.player(*player).is_none())
        {
            return Err(SemanticSetupError::Content);
        }
        let component = self
            .engine
            .state
            .objects()
            .get(object)
            .and_then(|object| object.representation.card_like())
            .and_then(|card| card.components().get(row.component_index as usize))
            .copied()
            .ok_or(SemanticSetupError::Content)?;
        let created_at = self.engine.state.next_timestamp;
        let component = Arc::make_mut(&mut self.engine.state.components)
            .get_mut(component)
            .ok_or(SemanticSetupError::Content)?;
        let after = DesignationState {
            id: DesignationOccurrenceId(u64::from(component.id.index()) + 1),
            kind: COMMANDER_DESIGNATION,
            slot: 0,
            value: TypedValue::Player(player),
            source: RulesSource::Rule(COMMANDER_RULE),
            created_at,
            duration: Duration::Permanent,
        };
        if let Some(existing) = component
            .designations
            .iter()
            .find(|record| record.kind == COMMANDER_DESIGNATION)
        {
            if crate::state::commander::designating_player(existing) != Some(player) {
                return Err(SemanticSetupError::Content);
            }
        } else {
            component.designations.push(after);
        }
        let id = component.id;
        let game = self.engine.state.active_game_id();
        let history = &mut self
            .engine
            .state
            .instances
            .get_mut(game)
            .ok_or(SemanticSetupError::Content)?
            .commander_history;
        history.command_casts.extend(
            row.command_casts
                .iter()
                .map(|(&caster, &count)| ((id, caster), count)),
        );
        history.combat_damage.extend(
            row.combat_damage
                .iter()
                .map(|(&damaged, &amount)| ((id, damaged), amount)),
        );
        // A designation can change a guard without changing a live object's fields.
        self.engine.state.objects_mut();
        Ok(())
    }
}
