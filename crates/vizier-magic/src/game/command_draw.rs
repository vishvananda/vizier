//! Staging a draw instruction, its reveal observation, and its bookkeeping.

use super::{BoundaryContext, stage_boundary_events, stage_zone_changes};
use crate::game::EngineFault;
use crate::state::{
    CauseRef, CommittedEvent, DiscardCause, EventTransaction, MagicEventKind, MagicState,
    ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};
use vizier_core::EventSeq;
use vizier_engine::draw::{Step, Stop, advance};

#[path = "command_draw_occurrence.rs"]
mod occurrence;

#[path = "command_draw_reveal_top.rs"]
mod reveal_top;

pub(super) fn stage_draw(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    mut cause: CauseRef,
    mut parent: Option<EventSeq>,
    instruction: crate::game::draw::DrawInstruction,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    if instruction.count <= 0 {
        return Err(EngineFault::DrawCountOverflow);
    }
    if crate::game::prohibition::player_prohibited(
        context.queries.query(transaction.state()),
        instruction.player,
        crate::game::prohibition::PlayerAct::Draw,
    )? {
        return Ok(Vec::new());
    }
    context.queries.require_complete_region(
        transaction.state(),
        crate::game::query::location(
            transaction.state(),
            ZoneKind::Library,
            Some(instruction.player),
        ),
    )?;
    if reveal_top::replaces_draw(transaction.state(), context, instruction.player)? {
        return reveal_top::stage(transaction, context, cause, parent, instruction);
    }
    let mut events = Vec::new();
    let retain = instruction.observation == Some(crate::game::draw::DrawObservation::RetainCard);
    let reason = if retain {
        ZoneMoveReason::RetainedDraw
    } else {
        ZoneMoveReason::Ordinary
    };
    let mut drawn_objects = Vec::new();
    let count = u64::try_from(instruction.count).map_err(|_| EngineFault::DrawCountOverflow)?;
    let progress = advance(
        &mut || {
            let Some(event) = crate::game::draw::next_draw_event(
                transaction.state(),
                context.pack,
                context.rules,
                instruction.player,
                reason,
            )?
            else {
                return Ok(Step::Exhausted);
            };
            let mut staged = occurrence::stage(transaction, context, cause, parent, event)?;
            drawn_objects.extend(staged.iter().flat_map(|event| {
                match &event.kind {
                    MagicEventKind::CardsDrawn { cards, .. } => cards
                        .transitions
                        .iter()
                        .flat_map(|transition| {
                            transition.successors.iter().map(|value| value.object.id)
                        })
                        .collect::<Vec<_>>(),
                    _ => Vec::new(),
                }
            }));
            let last = staged
                .last()
                .map(|event| event.sequence)
                .ok_or(EngineFault::EmptyEventTransaction)?;
            cause = CauseRef::Event(last);
            parent = Some(last);
            events.append(&mut staged);
            Ok::<_, EngineFault>(Step::Applied)
        },
        count,
    )?;
    if let Some(observation) = instruction.observation.filter(|_| !retain) {
        match drawn_objects.as_slice() {
            [] => {}
            [object] => {
                let mut staged = stage_draw_observation(
                    transaction,
                    context,
                    cause,
                    parent,
                    *object,
                    observation,
                )?;
                if let Some(last) = staged.last() {
                    cause = CauseRef::Event(last.sequence);
                    parent = Some(last.sequence);
                }
                events.append(&mut staged);
            }
            objects if observation == crate::game::draw::DrawObservation::RevealOnly => {
                for object in objects {
                    let mut staged =
                        stage_reveal_to_all(transaction, context, cause, parent, *object)?;
                    if let Some(last) = staged.last() {
                        cause = CauseRef::Event(last.sequence);
                        parent = Some(last.sequence);
                    }
                    events.append(&mut staged);
                }
            }
            _ => return Err(EngineFault::InvalidResolutionEffect),
        }
    }
    let bookkeeping = draw_bookkeeping(
        transaction.state(),
        instruction,
        progress.stop == Stop::Exhausted,
    )?;
    if !bookkeeping.is_empty() {
        let mut staged = stage_boundary_events(transaction, context, cause, parent, bookkeeping)?;
        events.append(&mut staged);
    }
    Ok(events)
}

fn stage_draw_observation(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    mut cause: CauseRef,
    mut parent: Option<EventSeq>,
    object: vizier_core::ObjectId,
    observation: crate::game::draw::DrawObservation,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    if observation == crate::game::draw::DrawObservation::RevealOnly {
        return stage_reveal_to_all(transaction, context, cause, parent, object);
    }
    let crate::game::draw::DrawObservation::RevealAndDiscardUnlessCardTypes {
        allowed_type_mask,
        discard_nonmatching,
    } = observation
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let mut events = stage_reveal_to_all(transaction, context, cause, parent, object)?;
    if let Some(last) = events.last() {
        cause = CauseRef::Event(last.sequence);
        parent = Some(last.sequence);
    }
    let allowed = crate::game::draw::card_types_allowed(
        transaction.state(),
        context.pack,
        context.rules,
        object,
        allowed_type_mask,
    )?;
    if !allowed && discard_nonmatching {
        let owner = crate::game::query::owner(transaction.state(), object)
            .ok_or(EngineFault::SpellOwner)?;
        let request = ZoneChangeRequest::move_to(
            object,
            transaction.state().active_game_id(),
            crate::game::query::location(transaction.state(), ZoneKind::Graveyard, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
        .with_reason(ZoneMoveReason::Discard(DiscardCause::Effect));
        let mut discarded = stage_zone_changes(
            transaction,
            context,
            cause,
            parent,
            std::slice::from_ref(&request),
        )?;
        events.append(&mut discarded);
    }
    Ok(events)
}

/// Discloses one object to every player in the active game.
pub(super) fn stage_reveal_to_all(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    object: vizier_core::ObjectId,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let viewers = crate::game::query::active_game(transaction.state())
        .players
        .keys()
        .copied()
        .collect::<Vec<_>>();
    let query = context.queries.query(transaction.state());
    let player = query.owner(object).ok_or(EngineFault::SpellOwner)?;
    let mut reveals =
        crate::game::knowledge::objects_mutations(query, &context.source, &viewers, &[object])?;
    for event in &mut reveals {
        crate::game::knowledge::record_observation(
            event,
            player,
            crate::state::CardObservation::Revealed,
        );
    }
    if reveals.is_empty() {
        return Ok(Vec::new());
    }
    stage_boundary_events(transaction, context, cause, parent, reveals)
}

fn draw_bookkeeping(
    state: &MagicState,
    instruction: crate::game::draw::DrawInstruction,
    failed_attempt: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let player = crate::game::query::active_game(state)
        .players
        .get(&instruction.player)
        .ok_or(EngineFault::DrawPlayer)?;
    let mut events = Vec::new();
    if failed_attempt {
        let after = player
            .failed_draw_attempts
            .checked_add(1)
            .ok_or(EngineFault::DrawCountOverflow)?;
        events.push(MagicEventKind::FailedDrawAttemptsChanged {
            game: state.active_game_id(),
            player: instruction.player,
            before: player.failed_draw_attempts,
            after,
        });
    }
    Ok(events)
}
