use super::{ActionStatus, ComplianceError, Driver, MagicCommand, MagicEngine, MagicOutcome};
use vizier_core::PlayerId;

impl Driver {
    pub(super) fn game_control(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        command: MagicCommand,
    ) -> Result<ActionStatus, ComplianceError> {
        let concession = matches!(command, MagicCommand::Concede);
        let outcome = self.submit_new(engine, actor, command)?;
        if concession
            && matches!(
                outcome,
                MagicOutcome::Committed(_)
                    | MagicOutcome::Suspended(_)
                    | MagicOutcome::SuspendedObjectGroup(_)
                    | MagicOutcome::SuspendedValueChoice(_)
            )
        {
            // Keep transport and fixture identities, discard obsolete choice state.
            let next_command = self.next_command;
            let player_views = std::mem::take(&mut self.player_views);
            *self = Self::new(
                std::mem::take(&mut self.players),
                std::mem::take(&mut self.lineages),
            );
            self.next_command = next_command;
            self.player_views = player_views;
            self.pending_payment = engine.pending_payment();
            self.pending_variables = engine.pending_variable_decision();
            self.pending_object_choice = engine.pending_object_choice_decision();
            self.pending_value = engine.pending_value_decision();
            self.pending_target_choice = engine.pending_target_decision();
            self.pending_replacement = engine.pending_replacement_decision();
            self.pending_discard_placement = engine.pending_discard_placement_decision();
        }
        if matches!(outcome, MagicOutcome::Committed(_)) {
            self.pending_object_group = engine.pending_object_group_decision();
        }
        self.primitive_outcome(outcome)
    }
}
