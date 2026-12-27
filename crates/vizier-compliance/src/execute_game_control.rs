use super::{
    ActionStatus, ComplianceError, Driver, MagicCommand, MagicEngine, MagicOutcome,
    primitive_outcome,
};
use vizier_core::PlayerId;

impl Driver {
    pub(super) fn game_control(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        command: MagicCommand,
    ) -> Result<ActionStatus, ComplianceError> {
        let concession = matches!(command, MagicCommand::Concede);
        // A controlled player still concedes by their own choice (CR 723.6).
        let command_id = self.take_command_id();
        let mut meta = Self::meta(engine, actor, command_id);
        if concession {
            meta.actor = vizier_core::ActorId(100 + u64::from(actor.0));
        }
        let outcome = self.submit(engine, meta, command)?;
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
        }
        primitive_outcome(&outcome)
    }
}
