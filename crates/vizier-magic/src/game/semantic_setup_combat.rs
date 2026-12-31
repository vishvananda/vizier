//! Install retained combat as an initial fact, not as a new declaration event.
use super::{MAX_SEMANTIC_SETUP_EVENTS, SemanticSetup, SemanticSetupError};
use crate::state::{CombatState, EventApplyError, GameFlowState, PriorityState, TurnMachineState};
use vizier_core::ValidateDomain;

impl crate::MagicEngine {
    /// Complete a fresh, independently owned root with already-bound combat facts.
    /// All referenced objects, effects and historical anchors must be installed
    /// in the supplied engine. This is not a recipient decoder or a live-game edit.
    /// # Errors
    /// Rejects nonfresh engines, invalid facts or failed initial settlement.
    pub fn with_initial_combat(
        self,
        turn: TurnMachineState,
        priority: PriorityState,
        combat: CombatState,
    ) -> Result<Self, crate::SimulationError> {
        let mut setup =
            SemanticSetup::new(self).map_err(|_| crate::SimulationError::Construction)?;
        setup
            .initialize_combat(turn, priority, combat)
            .map_err(|_| crate::SimulationError::Construction)?;
        setup
            .finish()
            .map_err(|_| crate::SimulationError::Construction)
    }
}

impl SemanticSetup {
    /// Dependencies and local time/event bindings must already be installed.
    /// Full structural validation runs before accepting the baseline. No rules
    /// settlement or declaration events run here; finish settles the whole root.
    pub(in crate::game) fn initialize_combat(
        &mut self,
        turn: TurnMachineState,
        priority: PriorityState,
        combat: CombatState,
    ) -> Result<(), SemanticSetupError> {
        if self.failed {
            return Err(SemanticSetupError::Poisoned);
        }
        let result = self.initialize_combat_checked(turn, priority, combat);
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    fn initialize_combat_checked(
        &mut self,
        turn: TurnMachineState,
        priority: PriorityState,
        combat: CombatState,
    ) -> Result<(), SemanticSetupError> {
        let count = self
            .staged
            .checked_add(1)
            .filter(|count| *count <= MAX_SEMANTIC_SETUP_EVENTS)
            .ok_or(SemanticSetupError::Limit)?;
        let previous = {
            let flow = self.combat_flow_mut()?;
            if flow.combat.is_some() {
                return Err(SemanticSetupError::InvalidState(
                    EventApplyError::Precondition,
                ));
            }
            (
                std::mem::replace(&mut flow.turn, turn),
                std::mem::replace(&mut flow.priority, priority),
                flow.combat.replace(vizier_core::Shared::new(combat)),
            )
        };
        if let Err(error) = self.engine.state.validate() {
            let flow = self.combat_flow_mut()?;
            (flow.turn, flow.priority, flow.combat) = previous;
            return Err(SemanticSetupError::InvalidState(EventApplyError::State(
                error,
            )));
        }
        self.staged = count;
        Ok(())
    }

    fn combat_flow_mut(&mut self) -> Result<&mut GameFlowState, SemanticSetupError> {
        let game = self.engine.state.active_game_id();
        let flow = self.engine.active_flow_id();
        self.engine
            .state
            .instances
            .get_mut(game)
            .and_then(|game| game.flows.get_mut(flow))
            .ok_or(SemanticSetupError::InvalidState(
                EventApplyError::Precondition,
            ))
    }
}
