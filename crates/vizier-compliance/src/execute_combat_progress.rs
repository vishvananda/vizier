use super::{
    ActionStatus, ComplianceError, Driver, MAXIMUM_AUTOMATIC_COMMANDS, MagicCommand, MagicEngine,
    MagicOutcome, PlayerId, VisibleActionKind, committed,
};
use vizier_magic::state::{PhaseKind, StepKind};

impl Driver {
    pub(super) fn advance_to_attack_declaration(
        &mut self,
        engine: &mut MagicEngine,
    ) -> Result<(), ComplianceError> {
        for _ in 0..MAXIMUM_AUTOMATIC_COMMANDS {
            if self.resolve_unambiguous_trigger_order(engine)? {
                continue;
            }
            if self.capture_pending_rule_choice(engine) {
                return Ok(());
            }
            let view = crate::fixture_projection::rules_view(engine, engine.players()[0]);
            if view.turn.phase == PhaseKind::Combat
                && view.turn.step == Some(StepKind::DeclareAttackers)
                && view.priority.holder.is_none()
            {
                return Ok(());
            }
            let holder = view.priority.holder.ok_or_else(|| {
                ComplianceError::fault("turn advance reached unavailable non-attack priority")
            })?;
            let outcome = self.submit_new(engine, holder, MagicCommand::PassPriority)?;
            match outcome {
                MagicOutcome::Committed(_) if self.capture_pending_rule_choice(engine) => {
                    return Ok(());
                }
                MagicOutcome::Suspended(choice) => {
                    self.pending_target_choice = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedVenture(choice) => {
                    self.pending_venture = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedObjectChoice(choice) => {
                    self.pending_object_choice = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedObjectGroup(choice) => {
                    self.pending_object_group = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedDamageOrder(choice) => {
                    self.pending_damage_order = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedReplacement(choice) => {
                    self.pending_replacement = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedPayment(payment) => {
                    self.pending_payment = Some(payment);
                    self.settle_after_payment = true;
                    return Ok(());
                }
                outcome => committed(&outcome)?,
            }
        }
        Err(ComplianceError::fault(
            "turn advance exceeded the automatic command limit",
        ))
    }

    pub(super) fn combat_choice_status(&self, engine: &MagicEngine) -> ActionStatus {
        if self.has_pending_rule_choice() || engine.pending_trigger_order_decision().is_some() {
            ActionStatus::Suspended
        } else {
            ActionStatus::Committed
        }
    }

    fn has_pending_rule_choice(&self) -> bool {
        self.pending_venture.is_some()
            || self.pending_variables.is_some()
            || self.pending_modes.is_some()
            || self.pending_object_choice.is_some()
            || self.pending_target_choice.is_some()
            || self.pending_tap_state.is_some()
            || self.pending_basic_land_type.is_some()
            || self.pending_text_word.is_some()
            || self.pending_value.is_some()
            || self.pending_mana_ability.is_some()
            || self.pending_payment.is_some()
            || self.pending_replacement.is_some()
            || self.pending_object_group.is_some()
            || self.pending_component.is_some()
            || self.pending_discard_placement.is_some()
            || self.pending_damage_order.is_some()
    }

    pub(super) fn capture_pending_rule_choice(&mut self, engine: &MagicEngine) -> bool {
        if let Some(choice) = engine.pending_venture_decision() {
            self.pending_venture = Some(choice);
            return true;
        }
        // Ordering more than one simultaneous trigger belongs to the controller.
        // Pause automatic combat progress so the next fixture action can answer it.
        if engine.pending_trigger_order_decision().is_some() {
            return true;
        }
        if let Some(choice) = engine.pending_mode_decision() {
            self.pending_modes = Some(choice);
            return true;
        }
        if let Some(choice) = engine.pending_target_decision() {
            self.pending_target_choice = Some(choice);
            return true;
        }
        if let Some(choice) = engine.pending_object_choice_decision() {
            self.pending_object_choice = Some(choice);
            return true;
        }
        if let Some(choice) = engine.pending_value_decision() {
            self.pending_value = Some(choice);
            return true;
        }
        if let Some(choice) = engine.pending_payment() {
            self.pending_payment = Some(choice);
            self.settle_after_payment = true;
            return true;
        }
        if let Some(choice) = engine.pending_replacement_decision() {
            self.pending_replacement = Some(choice);
            return true;
        }
        if let Some(choice) = engine.pending_object_group_decision() {
            self.pending_object_group = Some(choice);
            return true;
        }
        if let Some(choice) = engine.pending_proliferate_decision() {
            self.pending_proliferate = Some(choice);
            return true;
        }
        if let Some(choice) = engine.pending_discard_placement_decision() {
            self.pending_discard_placement = Some(choice);
            return true;
        }
        false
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
            if self.capture_pending_rule_choice(engine) {
                return Ok(());
            }
            let view = crate::fixture_projection::rules_view(engine, attacker);
            // A state-based loss can end the game during combat, as when a dies
            // trigger draws from an empty library. Nobody receives priority after
            // that, and the finished game is the outcome.
            if view.combat.is_none() || view.terminal.is_some() {
                return Ok(());
            }
            if engine.pending_target_decision().is_some()
                || engine.pending_object_choice_decision().is_some()
            {
                return Ok(());
            }
            if view.turn.step == Some(StepKind::DeclareBlockers) && view.priority.holder.is_none() {
                committed(&self.submit_new(
                    engine,
                    defender,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                )?)?;
                continue;
            }
            if engine.players().iter().copied().any(|player| {
                crate::fixture_projection::rules_view(engine, player)
                    .actions
                    .iter()
                    .any(|offer| offer.kind == VisibleActionKind::AssignCombatDamage)
            }) {
                return Ok(());
            }
            let holder = view.priority.holder.ok_or_else(|| {
                ComplianceError::unsupported(
                    "combat needs an assignment choice absent from the case",
                )
            })?;
            let outcome = self.submit_new(engine, holder, MagicCommand::PassPriority)?;
            match outcome {
                MagicOutcome::Committed(_) if self.capture_pending_rule_choice(engine) => {
                    return Ok(());
                }
                MagicOutcome::Suspended(choice) => {
                    self.pending_target_choice = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedVenture(choice) => {
                    self.pending_venture = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedObjectChoice(choice) => {
                    self.pending_object_choice = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedObjectGroup(choice) => {
                    self.pending_object_group = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedDamageOrder(choice) => {
                    self.pending_damage_order = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedReplacement(choice) => {
                    self.pending_replacement = Some(choice);
                    return Ok(());
                }
                outcome => committed(&outcome)?,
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
            if self.resolve_unambiguous_trigger_order(engine)?
                || self.capture_pending_rule_choice(engine)
            {
                return Ok(());
            }
            let view = crate::fixture_projection::rules_view(engine, engine.players()[0]);
            if view.turn.step == Some(StepKind::DeclareBlockers) && view.priority.holder.is_none() {
                return Ok(());
            }
            let holder = view.priority.holder.ok_or_else(|| {
                ComplianceError::fault("turn advance reached unavailable non-block priority")
            })?;
            committed(&self.submit_new(engine, holder, MagicCommand::PassPriority)?)?;
        }
        Err(ComplianceError::fault(
            "blocker declaration advance exceeded the automatic command limit",
        ))
    }
}
