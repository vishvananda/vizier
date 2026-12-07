use super::{
    ComplianceError, Driver, MAXIMUM_AUTOMATIC_COMMANDS, MagicCommand, MagicEngine, MagicOutcome,
    committed, proto,
};

impl Driver {
    pub(super) fn requires_trigger_order_action(
        engine: &MagicEngine,
        next: Option<&proto::action::Kind>,
    ) -> Result<bool, ComplianceError> {
        if engine.pending_trigger_order_decision().is_some() {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "cast settlement suspended for trigger ordering with no following choice action",
                ));
            }
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn settle_stack(&mut self, engine: &mut MagicEngine) -> Result<(), ComplianceError> {
        for _ in 0..MAXIMUM_AUTOMATIC_COMMANDS {
            // A cast can already have suspended while ordering simultaneous triggers.
            // Its following explicit choice resumes settlement.
            if engine.pending_trigger_order_decision().is_some() {
                return Ok(());
            }
            let view = crate::fixture_projection::rules_view(engine, engine.players()[0]);
            if view.stack.is_empty() {
                return Ok(());
            }
            let holder = view
                .priority
                .holder
                .ok_or_else(|| ComplianceError::fault("stack settlement has no priority holder"))?;
            match self.submit_new(engine, holder, MagicCommand::PassPriority)? {
                MagicOutcome::Committed(_) => {
                    if engine.pending_trigger_order_decision().is_some() {
                        return Ok(());
                    }
                    if let Some(choice) = engine.pending_value_decision() {
                        self.pending_value = Some(choice);
                        return Ok(());
                    }
                    if let Some(choice) = engine.pending_object_choice_decision() {
                        self.pending_object_choice = Some(choice);
                        return Ok(());
                    }
                    if let Some(choice) = engine.pending_target_decision() {
                        self.pending_target_choice = Some(choice);
                        return Ok(());
                    }
                    if let Some(choice) = engine.pending_replacement_decision() {
                        self.pending_replacement = Some(choice);
                        return Ok(());
                    }
                    if let Some(choice) = engine.pending_object_group_decision() {
                        self.pending_object_group = Some(choice);
                        return Ok(());
                    }
                    if let Some(choice) = engine.pending_proliferate_decision() {
                        self.pending_proliferate = Some(choice);
                        return Ok(());
                    }
                    if let Some(choice) = engine.pending_discard_placement_decision() {
                        self.pending_discard_placement = Some(choice);
                        return Ok(());
                    }
                }
                MagicOutcome::SuspendedModes(choice) => {
                    self.pending_modes = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedTapState(choice) => {
                    self.pending_tap_state = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedBasicLandType(choice) => {
                    self.pending_basic_land_type = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedTextWord(choice) => {
                    self.pending_text_word = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedManaAbility(choice) => {
                    self.pending_mana_ability = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedValueChoice(choice) => {
                    self.pending_value = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedObjectChoice(choice) => {
                    self.pending_object_choice = Some(choice);
                    return Ok(());
                }
                MagicOutcome::Suspended(choice) => {
                    self.pending_target_choice = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedVariables(choice) => {
                    self.pending_variables = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedPayment(choice) => {
                    self.pending_payment = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedReplacement(choice) => {
                    self.pending_replacement = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedDamageOrder(choice) => {
                    self.pending_damage_order = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedObjectGroup(choice) => {
                    self.pending_object_group = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedProliferate(choice) => {
                    self.pending_proliferate = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedComponent(choice) => {
                    self.pending_component = Some(choice);
                    return Ok(());
                }
                MagicOutcome::SuspendedDiscardPlacement(choice) => {
                    self.pending_discard_placement = Some(choice);
                    return Ok(());
                }
                outcome => committed(&outcome)?,
            }
        }
        Err(ComplianceError::fault(
            "stack settlement exceeded the automatic command limit",
        ))
    }
}
