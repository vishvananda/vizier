//! Initiative's unique player designation and repeated take consequences.
use super::{
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, MagicEventKind,
    MagicState, PlayerParticipation, RuleTag, RulesSource, TypedValue,
};
use vizier_core::PlayerId;
use vizier_engine::exclusive_designation::{ExclusiveDesignationHooks, take};

pub const DESIGNATION: DesignationKindId = DesignationKindId(23);
pub const RULE: RuleTag = RuleTag(726);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitiativeError {
    Player,
    Designation,
    Identity,
}

/// The caller stages these holder changes and the inherent venture trigger in
/// one transaction. Retaking has no holder changes but still creates a trigger.
#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeInitiativePlan {
    pub holder_changes: Vec<MagicEventKind>,
    pub taken_by: PlayerId,
}

/// Read the one holder, including a departing holder awaiting rules transfer.
///
/// # Errors
/// Refuses duplicate or malformed initiative records instead of choosing one.
pub fn holder(state: &MagicState) -> Result<Option<PlayerId>, InitiativeError> {
    holder_in_game(state.active_instance())
}

pub fn holder_in_game(
    game: &super::GameInstanceState,
) -> Result<Option<PlayerId>, InitiativeError> {
    let mut holder = None;
    for (player, value) in &game.players {
        for designation in &value.designations {
            if designation.kind != DESIGNATION {
                continue;
            }
            if holder.is_some()
                || designation.slot != 0
                || designation.value != TypedValue::Bool(true)
                || designation.duration != Duration::Permanent
                || designation.source != RulesSource::Rule(RULE)
            {
                return Err(InitiativeError::Designation);
            }
            holder = Some(*player);
        }
    }
    Ok(holder)
}

/// Plan taking the initiative through the shared unique-holder procedure.
/// This never mutates authoritative state, including on a later planning error.
///
/// # Errors
/// Refuses a nonparticipating recipient, invalid holder records or exhausted IDs.
pub fn plan_take(
    state: &MagicState,
    recipient: PlayerId,
) -> Result<TakeInitiativePlan, InitiativeError> {
    let mut hooks = Hooks {
        state,
        holder_changes: Vec::new(),
        taken_by: None,
    };
    take(&mut hooks, recipient)?;
    Ok(TakeInitiativePlan {
        holder_changes: hooks.holder_changes,
        taken_by: hooks.taken_by.ok_or(InitiativeError::Player)?,
    })
}

struct Hooks<'a> {
    state: &'a MagicState,
    holder_changes: Vec<MagicEventKind>,
    taken_by: Option<PlayerId>,
}

impl ExclusiveDesignationHooks for Hooks<'_> {
    type Participant = PlayerId;
    type Error = InitiativeError;

    fn validate_recipient(&self, recipient: PlayerId) -> Result<(), InitiativeError> {
        if self
            .state
            .active_instance()
            .players
            .get(&recipient)
            .is_some_and(|p| p.participation == PlayerParticipation::Playing)
        {
            Ok(())
        } else {
            Err(InitiativeError::Player)
        }
    }

    fn holder(&self) -> Result<Option<PlayerId>, InitiativeError> {
        holder(self.state)
    }

    fn propose_holder(
        &mut self,
        before: Option<PlayerId>,
        after: PlayerId,
    ) -> Result<(), InitiativeError> {
        if let Some(player) = before {
            let before = self.state.active_instance().players[&player]
                .designations
                .clone();
            let mut after = before.clone();
            after.retain(|d| d.kind != DESIGNATION);
            self.holder_changes
                .push(MagicEventKind::PlayerDesignationsChanged {
                    game: self.state.active_game_id(),
                    player,
                    before,
                    after,
                });
        }
        let before = self.state.active_instance().players[&after]
            .designations
            .clone();
        let mut designations = before.clone();
        let mut id = self.state.next_transaction.0;
        while designations.iter().any(|d| d.id.0 == id) {
            id = id.checked_add(1).ok_or(InitiativeError::Identity)?;
        }
        designations.push(DesignationState {
            id: DesignationOccurrenceId(id),
            kind: DESIGNATION,
            slot: 0,
            value: TypedValue::Bool(true),
            source: RulesSource::Rule(RULE),
            created_at: self.state.next_timestamp,
            duration: Duration::Permanent,
        });
        self.holder_changes
            .push(MagicEventKind::PlayerDesignationsChanged {
                game: self.state.active_game_id(),
                player: after,
                before,
                after: designations,
            });
        Ok(())
    }

    fn propose_taken(&mut self, recipient: PlayerId) -> Result<(), InitiativeError> {
        self.taken_by = Some(recipient);
        Ok(())
    }
}

#[cfg(any(test, feature = "test-support"))]
#[path = "initiative_tests.rs"]
pub mod tests;
