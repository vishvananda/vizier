use super::{
    EventApplyError, MagicEventKind, MagicState, apply_object_designations, mutate_player,
    replace_checked,
};
use crate::state::{DesignationOccurrenceId, DesignationState};

impl MagicState {
    /// The identity of a new designation beside these records: the number of
    /// the next transaction, or the first number after it that no record has.
    /// Several records of one transaction take the numbers of later ones.
    pub(crate) fn free_designation(&self, records: &[DesignationState]) -> DesignationOccurrenceId {
        let mut id = DesignationOccurrenceId(self.next_transaction.0);
        while records.iter().any(|record| record.id == id) {
            id.0 = id.0.wrapping_add(1);
        }
        id
    }
}

pub(super) fn apply(
    state: &mut MagicState,
    kind: &MagicEventKind,
) -> Result<bool, EventApplyError> {
    match kind {
        MagicEventKind::PlayerDesignationsChanged {
            game,
            player,
            before,
            after,
        } => mutate_player(state, *game, *player, |value| {
            replace_checked(&mut value.designations, before, after)
        })
        .map(|()| true),
        MagicEventKind::ObjectDesignationsChanged {
            object,
            before,
            after,
        } => apply_object_designations(state, *object, before, after).map(|()| true),
        _ => Ok(false),
    }
}
