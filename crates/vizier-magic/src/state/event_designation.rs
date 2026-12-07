use super::{
    EventApplyError, MagicEventKind, MagicState, apply_object_designations, mutate_player,
    replace_checked,
};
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
