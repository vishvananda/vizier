#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

impl InFlightAction {
    pub(crate) fn for_targets(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        groups: Vec<PendingTargetGroup>,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::for_targets_for_player(state, meta, subject, meta.player, groups, choices)
    }

    pub(crate) fn for_targets_for_player(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        decision_player: vizier_core::PlayerId,
        groups: Vec<PendingTargetGroup>,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            subject,
            InFlightStage::Targets { groups, choices },
        )
    }

    pub(crate) fn for_target_opponent_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<vizier_core::PlayerId>,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::for_player_choice(
            state,
            meta,
            subject,
            decision_player,
            candidates,
            super::PlayerChoicePurpose::TargetChooser(choices),
        )
    }

    pub(crate) fn for_player_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<vizier_core::PlayerId>,
        purpose: super::PlayerChoicePurpose,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            subject,
            InFlightStage::PlayerChoice {
                candidates,
                purpose,
            },
        )
    }

    /// Ask for a player inside this transaction, which keeps what its cursor
    /// holds.
    pub(crate) fn begin_player_choice(
        &mut self,
        candidates: Vec<vizier_core::PlayerId>,
        purpose: super::PlayerChoicePurpose,
    ) -> Result<(), EngineFault> {
        self.stage = InFlightStage::PlayerChoice {
            candidates,
            purpose,
        };
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn begin_targets(
        &mut self,
        groups: Vec<PendingTargetGroup>,
        choices: StackChoices,
    ) -> Result<(), EngineFault> {
        self.stage = InFlightStage::Targets { groups, choices };
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn begin_targets_for_player(
        &mut self,
        decision_player: vizier_core::PlayerId,
        groups: Vec<PendingTargetGroup>,
        choices: StackChoices,
    ) -> Result<(), EngineFault> {
        self.decision_player = decision_player;
        self.begin_targets(groups, choices)
    }

    pub(crate) fn begin_target_opponent_choice(
        &mut self,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<vizier_core::PlayerId>,
        choices: StackChoices,
    ) -> Result<(), EngineFault> {
        self.decision_player = decision_player;
        self.stage = InFlightStage::PlayerChoice {
            candidates,
            purpose: super::PlayerChoicePurpose::TargetChooser(choices),
        };
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }
}
