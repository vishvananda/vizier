//! Commit the shared usage count before observing each actual draw.
//! Replaced occurrences that move a card elsewhere do not reach this hook.
use super::{BoundaryContext, stage_boundary_events};
use crate::game::EngineFault;
use crate::state::{
    CauseRef, CommittedEvent, EventTransaction, MagicEventKind, StepKind, TurnUsageKind,
};
use vizier_core::{CheckedI64, EventSeq};

pub(super) fn stage(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    event: MagicEventKind,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let MagicEventKind::CardsDrawn {
        game,
        player,
        ref cards,
    } = event
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let before = transaction
        .state()
        .instances
        .get(game)
        .and_then(|instance| instance.players.get(&player))
        .ok_or(EngineFault::DrawPlayer)?
        .turn_usage
        .clone();
    let mut after = before.clone();
    let count =
        i64::try_from(cards.transitions.len()).map_err(|_| EngineFault::DrawCountOverflow)?;
    after
        .record(TurnUsageKind::Draw, CheckedI64::new(count))
        .map_err(|_| EngineFault::DrawCountOverflow)?;
    // Only a pack with a rule that reads the fact keeps it.
    if context.pack.has_first_draw_exceptions() && !after.drew_in_draw_step {
        let turn = context
            .queries
            .query(transaction.state())
            .active_flow()
            .turn
            .clone();
        after.drew_in_draw_step =
            turn.step == Some(StepKind::Draw) && turn.player.active() == Some(player);
    }
    stage_boundary_events(
        transaction,
        context,
        cause,
        parent,
        vec![
            MagicEventKind::TurnUsageChanged {
                game,
                player,
                before,
                after,
            },
            event,
        ],
    )
}
