//! Retained command identity and continuation ownership.
use super::{
    ActorId, ClientCommandId, CommandRejection, MagicCommand, MagicCommandMeta, MagicEngine,
    MagicOutcome, StoredOutcome, command, in_flight::InFlightSubject,
};

impl MagicEngine {
    /// Find the stored command a decision answer resumes. Returns the stored
    /// outcome when this exact answer was already applied, and a rejection
    /// when no command is pending under the answer's key.
    pub(super) fn stored_resume(
        &self,
        meta: MagicCommandMeta,
        command: &MagicCommand,
    ) -> Result<((ActorId, ClientCommandId), &StoredOutcome), Box<MagicOutcome>> {
        let key = self.resume_key(meta, command);
        let Some(stored) = self.idempotency.get(&key) else {
            return Err(Box::new(command::rejected(
                CommandRejection::NoPendingCommand,
            )));
        };
        if stored.has_resume(meta, command) {
            return Err(Box::new(stored.outcome.clone()));
        }
        Ok((key, stored))
    }

    /// Record a decision answer and its outcome on the stored command it
    /// resumed, then hand the outcome back.
    pub(super) fn record_resumed_outcome(
        &mut self,
        key: (ActorId, ClientCommandId),
        meta: MagicCommandMeta,
        command: MagicCommand,
        outcome: MagicOutcome,
    ) -> MagicOutcome {
        if let Some(stored) = self.idempotency.get_mut(&key) {
            stored.record_resume(meta, command);
            stored.outcome = outcome.clone();
        }
        self.adopt_opened_decision(key);
        outcome
    }

    /// Files a decision the answer opened under the command it resumed.
    ///
    /// A boundary the answer commits can open a decision of its own, and it
    /// is opened under the answering player's identity. That identity names
    /// no stored command when the answer was made inside another player's
    /// transaction, so the decision could never be answered: triggers raised
    /// by an upkeep payment made during the opponent's priority pass asked to
    /// be ordered and then refused every order as `NoPendingCommand`. A
    /// decision belongs to the transaction it continues, and the one just
    /// resumed is the only stored command it can be.
    pub(super) fn adopt_opened_decision(&mut self, key: (ActorId, ClientCommandId)) {
        let Some(root) = self.idempotency.get(&key).map(|stored| stored.meta) else {
            return;
        };
        let Some(next) = self.in_flight.as_mut() else {
            return;
        };
        let opened = (next.meta.actor, next.meta.command_id);
        if self.idempotency.contains_key(&opened) {
            // An instructed cast runs under its caster, who can differ from
            // the player of the command that began the resolution. The
            // resolution that continues belongs to that command again.
            if opened == key
                && matches!(
                    next.subject,
                    InFlightSubject::ResolutionAbility(_) | InFlightSubject::ResolutionSpell(_)
                )
                && next.meta.player != root.player
            {
                next.meta.player = root.player;
                next.refresh_hash();
            }
            return;
        }
        next.meta.actor = root.actor;
        next.meta.command_id = root.command_id;
        next.meta.player = root.player;
        next.meta.origin = root.origin;
        next.refresh_hash();
    }
}
