use super::{
    ActionStatus, ComplianceError, Driver, MAXIMUM_AUTOMATIC_COMMANDS, MagicCommand, MagicEngine,
    OpenDecision, PlayerId, VisibleActionKind, committed, primitive_outcome,
};
use vizier_magic::state::{PhaseKind, StepKind};

/// Whether the player can take an action of this kind now.
fn offers(engine: &MagicEngine, player: PlayerId, kind: VisibleActionKind) -> bool {
    crate::fixture_projection::rules_view(engine, player)
        .actions
        .iter()
        .any(|offer| offer.kind == kind)
}

impl Driver {
    /// Pass to the next declaration of attackers. `false` when the turn of the
    /// attacking player ends without the combat phase that was still to come:
    /// the turn skips it (CR 506.1, 614.10). An attack after the combat phase
    /// is one of the next turn.
    pub(super) fn advance_to_attack_declaration(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
    ) -> Result<bool, ComplianceError> {
        let start = crate::fixture_projection::rules_view(engine, engine.players()[0]).turn;
        for _ in 0..MAXIMUM_AUTOMATIC_COMMANDS {
            if self.resolve_unambiguous_trigger_order(engine)? {
                continue;
            }
            if self.rule_choice_waits(engine) {
                return Ok(true);
            }
            let view = crate::fixture_projection::rules_view(engine, engine.players()[0]);
            if start.active_player == Some(actor)
                && matches!(start.phase, PhaseKind::Beginning | PhaseKind::PrecombatMain)
                && view.turn.id != start.id
            {
                return Ok(false);
            }
            if view.turn.phase == PhaseKind::Combat
                && view.turn.step == Some(StepKind::DeclareAttackers)
                && view.priority.holder.is_none()
            {
                return Ok(true);
            }
            let holder = view.priority.holder.ok_or_else(|| {
                ComplianceError::fault("turn advance reached unavailable non-attack priority")
            })?;
            if self.pass_for_combat(engine, holder)? {
                return Ok(true);
            }
        }
        Err(ComplianceError::fault(
            "turn advance exceeded the automatic command limit",
        ))
    }

    pub(super) fn combat_choice_status(engine: &MagicEngine) -> ActionStatus {
        if engine.open_decision().is_some() {
            ActionStatus::Suspended
        } else {
            ActionStatus::Committed
        }
    }

    /// Whether the engine waits for a choice, which stops the automatic
    /// advance so that the next action can answer it. A payment that waits
    /// here settles the stack after it is paid.
    pub(super) fn rule_choice_waits(&mut self, engine: &MagicEngine) -> bool {
        let open = engine.open_decision();
        if matches!(open, Some(OpenDecision::Payment(_))) {
            self.settle_after_payment = true;
        }
        open.is_some()
    }

    /// Pass priority once on the way through combat. Returns whether the
    /// advance stops at a choice.
    fn pass_for_combat(
        &mut self,
        engine: &mut MagicEngine,
        holder: PlayerId,
    ) -> Result<bool, ComplianceError> {
        let outcome = self.submit_new(engine, holder, MagicCommand::PassPriority)?;
        if matches!(primitive_outcome(&outcome)?, ActionStatus::Suspended) {
            self.rule_choice_waits(engine);
            return Ok(true);
        }
        committed(&outcome)?;
        Ok(self.rule_choice_waits(engine))
    }

    /// A single pending trigger has only one legal stack order, so it does not
    /// need a fixture action merely to repeat the engine's sole candidate.
    fn resolve_unambiguous_trigger_order(
        &mut self,
        engine: &mut MagicEngine,
    ) -> Result<bool, ComplianceError> {
        let Some(pending) = engine.pending_trigger_order_decision() else {
            return Ok(false);
        };
        if pending.candidates.len() != 1 {
            return Ok(false);
        }
        let command = pending
            .choose(pending.candidates.clone())
            .ok_or_else(|| ComplianceError::fault("single trigger order is not selectable"))?;
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("trigger order lost its suspended command"))?;
        committed(&self.submit(
            engine,
            Self::decision_meta(engine, pending.authority, pending.player, command_id),
            command,
        )?)?;
        Ok(true)
    }

    pub(super) fn finish_unblocked_combat(
        &mut self,
        engine: &mut MagicEngine,
        attacker: PlayerId,
        defender: PlayerId,
    ) -> Result<(), ComplianceError> {
        for _ in 0..MAXIMUM_AUTOMATIC_COMMANDS {
            if self.resolve_unambiguous_trigger_order(engine)? {
                continue;
            }
            if self.rule_choice_waits(engine) {
                return Ok(());
            }
            let view = crate::fixture_projection::rules_view(engine, attacker);
            // A state-based loss can end the game during combat, as when a dies
            // trigger draws from an empty library. Nobody receives priority after
            // that, and the finished game is the outcome.
            if view.combat.is_none() || view.terminal.is_some() {
                return Ok(());
            }
            // The next combat phase of this turn starts with its own attack
            // declaration (rule 500.8), which a later action makes.
            if view.turn.step == Some(StepKind::DeclareAttackers) && view.priority.holder.is_none()
            {
                return Ok(());
            }
            if view.turn.step == Some(StepKind::DeclareBlockers) && view.priority.holder.is_none() {
                // Each defending player declares, in turn order (rule 509.1).
                let declares = engine
                    .players()
                    .iter()
                    .copied()
                    .find(|player| offers(engine, *player, VisibleActionKind::DeclareBlockers))
                    .unwrap_or(defender);
                let none = MagicCommand::DeclareBlockers { blocks: Vec::new() };
                committed(&self.submit_new(engine, declares, none)?).map_err(|error| {
                    ComplianceError::invalid(format!(
                        "attack: the defending player cannot declare no blockers, so the \
                         attack needs `hold` and a `block` action ({error})"
                    ))
                })?;
                continue;
            }
            if engine
                .players()
                .iter()
                .any(|player| offers(engine, *player, VisibleActionKind::AssignCombatDamage))
            {
                return Ok(());
            }
            let holder = view.priority.holder.ok_or_else(|| {
                ComplianceError::unsupported(
                    "combat needs an assignment choice absent from the case",
                )
            })?;
            if self.pass_for_combat(engine, holder)? {
                return Ok(());
            }
        }
        Err(ComplianceError::fault(
            "combat settlement exceeded the automatic command limit",
        ))
    }

    pub(super) fn advance_to_blocker_declaration(
        &mut self,
        engine: &mut MagicEngine,
    ) -> Result<(), ComplianceError> {
        for _ in 0..MAXIMUM_AUTOMATIC_COMMANDS {
            if self.resolve_unambiguous_trigger_order(engine)? || self.rule_choice_waits(engine) {
                return Ok(());
            }
            let view = crate::fixture_projection::rules_view(engine, engine.players()[0]);
            if view.turn.step == Some(StepKind::DeclareBlockers) && view.priority.holder.is_none() {
                return Ok(());
            }
            let holder = view.priority.holder.ok_or_else(|| {
                ComplianceError::fault("turn advance reached unavailable non-block priority")
            })?;
            if self.pass_for_combat(engine, holder)? {
                return Ok(());
            }
        }
        Err(ComplianceError::fault(
            "blocker declaration advance exceeded the automatic command limit",
        ))
    }
}
