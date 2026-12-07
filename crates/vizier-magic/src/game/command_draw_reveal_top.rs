//! The draw replacement that reveals the library's top card, puts a creature
//! card into its owner's graveyard, and otherwise draws it.

use super::{draw_bookkeeping, stage_boundary_events, stage_reveal_to_all};
use crate::game::EngineFault;
use crate::game::command::{BoundaryContext, stage_zone_changes};
use crate::state::{
    CauseRef, CommittedEvent, EventTransaction, MagicEventKind, MagicState, ObjectRole,
    RegionPlacement, ZoneChangeRequest, ZoneKind,
};
use vizier_core::{EventSeq, ObjectId, PlayerId};
use vizier_engine::draw::{Step, Stop, advance as advance_draws};

/// Whether a live static rule replaces this player's draws.
pub(super) fn replaces_draw(
    state: &MagicState,
    context: &BoundaryContext<'_>,
    player: PlayerId,
) -> Result<bool, EngineFault> {
    use crate::game::draw_replacement_rules::{DrawRuleKind, live};
    Ok(live(context.queries.query(state), player)?
        .iter()
        .any(|rule| rule.kind == DrawRuleKind::RevealCreature))
}

pub(super) fn stage(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    mut cause: CauseRef,
    mut parent: Option<EventSeq>,
    instruction: crate::game::draw::DrawInstruction,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let mut events = Vec::new();
    let count = u64::try_from(instruction.count).map_err(|_| EngineFault::DrawCountOverflow)?;
    let progress = advance_draws(
        &mut || {
            let Some(top) = crate::game::draw::top_card(transaction.state(), instruction.player)?
            else {
                // No creature was revealed, so the replacement's draw is attempted.
                return Ok(Step::Exhausted);
            };
            let mut revealed = stage_reveal_to_all(transaction, context, cause, parent, top)?;
            advance(&mut cause, &mut parent, &revealed);
            events.append(&mut revealed);
            let is_creature = crate::game::draw::card_types_allowed(
                transaction.state(),
                context.pack,
                context.rules,
                top,
                vizier_content_magic::PermanentType::Creature.runtime_bit(),
            )?;
            let mut staged = if is_creature {
                stage_put_into_graveyard(transaction, context, cause, parent, top)?
            } else {
                stage_draw_revealed(transaction, context, cause, parent, instruction.player)?
            };
            advance(&mut cause, &mut parent, &staged);
            events.append(&mut staged);
            Ok::<_, EngineFault>(Step::Applied)
        },
        count,
    )?;
    let bookkeeping = draw_bookkeeping(
        transaction.state(),
        instruction,
        progress.stop == Stop::Exhausted,
    )?;
    if !bookkeeping.is_empty() {
        events.extend(stage_boundary_events(
            transaction,
            context,
            cause,
            parent,
            bookkeeping,
        )?);
    }
    Ok(events)
}

fn advance(cause: &mut CauseRef, parent: &mut Option<EventSeq>, staged: &[CommittedEvent]) {
    if let Some(last) = staged.last() {
        *cause = CauseRef::Event(last.sequence);
        *parent = Some(last.sequence);
    }
}

fn stage_put_into_graveyard(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    object: ObjectId,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let owner =
        crate::game::query::owner(transaction.state(), object).ok_or(EngineFault::DrawPlayer)?;
    let request = ZoneChangeRequest::move_to(
        object,
        transaction.state().active_game_id(),
        crate::game::query::location(transaction.state(), ZoneKind::Graveyard, Some(owner)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    stage_zone_changes(
        transaction,
        context,
        cause,
        parent,
        std::slice::from_ref(&request),
    )
}

fn stage_draw_revealed(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    player: PlayerId,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let event = crate::game::draw::next_card_event(
        transaction.state(),
        context.pack,
        context.rules,
        player,
    )?
    .ok_or(EngineFault::DrawPlayer)?;
    debug_assert!(matches!(event, MagicEventKind::CardsDrawn { .. }));
    super::occurrence::stage(transaction, context, cause, parent, event)
}
