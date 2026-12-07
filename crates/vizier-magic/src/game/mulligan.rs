//! Ordered declarations and simultaneous redraws for every game instance.

use vizier_core::PlayerId;

use super::command::rejected;
use super::opening_hands::{append_hands, stage, zone_event_with_context};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    EventTransaction, GameInstanceStatus, MagicEventKind, MagicState, MatchStatus, ObjectRole,
    OpeningHandStatus, PlayerParticipation, RegionPlacement, RuleTag, RulesSource,
    ZoneChangeContext, ZoneChangeRequest, ZoneKind,
};

pub(super) const RULE: RuleTag = RuleTag(103);

pub(super) fn players(state: &MagicState) -> Vec<PlayerId> {
    let game = state.active_instance();
    let first = state
        .active_flow_context()
        .expect("active flow")
        .flow()
        .turn
        .player
        .id();
    let ring = &game.player_ring;
    let offset = ring.iter().position(|player| *player == first).unwrap_or(0);
    ring.iter()
        .cycle()
        .skip(offset)
        .take(ring.len())
        .copied()
        .filter(|player| {
            game.players
                .get(player)
                .is_some_and(|player| matches!(player.participation, PlayerParticipation::Playing))
        })
        .collect()
}

pub(super) fn next_player(engine: &MagicEngine) -> Option<PlayerId> {
    if !super::turn::opening_hands_pending(&engine.state)
        || super::opening_start::chooser(engine).is_some()
    {
        return None;
    }
    let players = players(&engine.state);
    if players.iter().any(|player| {
        engine.active_game().players[player].opening_hand.status == OpeningHandStatus::Bottoming
    }) {
        return None;
    }
    players.into_iter().find(|player| {
        engine.active_game().players[player].opening_hand.status == OpeningHandStatus::Deciding
    })
}

pub(super) fn declare(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    mulligan: bool,
) -> MagicOutcome {
    let opening = engine
        .player(meta.player)
        .expect("validated player")
        .opening_hand;
    if matches!(
        opening.status,
        OpeningHandStatus::Kept | OpeningHandStatus::PregameFinished
    ) {
        return rejected(CommandRejection::OpeningHandAlreadyKept);
    }
    if next_player(engine) != Some(meta.player) || (mulligan && !opening.can_mulligan()) {
        return rejected(CommandRejection::OpeningHandClosed);
    }
    let mut after = opening;
    after.status = if mulligan {
        OpeningHandStatus::MulliganDeclared
    } else {
        OpeningHandStatus::Kept
    };
    engine.commit_opening_hand(
        meta,
        RulesSource::Rule(RuleTag(10)),
        vec![MagicEventKind::OpeningHandChanged {
            game: engine.state.active_game_id(),
            player: meta.player,
            before: opening,
            after,
        }],
    )
}

pub(super) struct RoundCompletion {
    pub events: Vec<MagicEventKind>,
    pub priority_holder: Option<PlayerId>,
}

/// Run after declarations or departures have reached the canonical reducer.
pub(super) fn complete_round(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
) -> Result<RoundCompletion, EngineFault> {
    let mut result = RoundCompletion {
        events: Vec::new(),
        priority_holder: None,
    };
    if !super::turn::in_opening_setup(state)
        || !matches!(state.status(), MatchStatus::InProgress)
        || !matches!(state.active_instance().status, GameInstanceStatus::Running)
    {
        return Ok(result);
    }
    let order = players(state);
    if order.iter().any(|player| {
        matches!(
            state.active_instance().players[player].opening_hand.status,
            OpeningHandStatus::ChoosingStartingPlayer
                | OpeningHandStatus::Deciding
                | OpeningHandStatus::Bottoming
        )
    }) {
        return Ok(result);
    }
    let redraw = order
        .iter()
        .copied()
        .filter(|player| {
            state.active_instance().players[player].opening_hand.status
                == OpeningHandStatus::MulliganDeclared
        })
        .collect::<Vec<_>>();
    if redraw.is_empty() {
        if super::opening_battlefield::current_choice(state, pack).is_some() {
            return Ok(result);
        }
        let first = order.first().copied().ok_or(EngineFault::DecisionRouting)?;
        result.events = super::turn::opening_complete_mutations(state, pack, rules, first)?;
        result.priority_holder = Some(first);
        return Ok(result);
    }
    let mut state = state.clone();
    let mut transaction = EventTransaction::new(
        &mut state,
        super::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    );
    redraw_hands(
        &mut transaction,
        &mut result.events,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: rules,
        },
        &redraw,
    )?;
    Ok(result)
}

fn redraw_hands(
    transaction: &mut EventTransaction<'_>,
    events: &mut Vec<MagicEventKind>,
    zone_context: &ZoneChangeContext<'_>,
    players: &[PlayerId],
) -> Result<(), EngineFault> {
    let context = transaction
        .state()
        .active_flow_context()
        .map_err(|_| EngineFault::EventApply)?;
    let mut requests = Vec::new();
    let mut hands = Vec::new();
    for player in players {
        let library = context
            .location(ZoneKind::Library, Some(*player))
            .ok_or(EngineFault::DrawPlayer)?;
        let hand = context
            .location(ZoneKind::Hand, Some(*player))
            .ok_or(EngineFault::DrawPlayer)?;
        requests.extend(
            context
                .objects_in(hand)
                .ok_or(EngineFault::DrawPlayer)?
                .iter()
                .map(|object| {
                    ZoneChangeRequest::move_to(
                        *object,
                        context.instance().id,
                        library,
                        RegionPlacement::Top,
                        ObjectRole::ZoneCard,
                    )
                }),
        );
        let size = transaction.state().active_instance().players[player]
            .opening_hand
            .starting_size;
        hands.push((
            *player,
            usize::try_from(size).map_err(|_| EngineFault::DrawCountOverflow)?,
        ));
    }
    if !requests.is_empty() {
        let event = zone_event_with_context(transaction.state(), zone_context, &requests)?;
        stage(transaction, events, event, RULE)?;
    }
    append_hands(transaction, events, zone_context, &hands, false)?;
    for player in players {
        let before = transaction.state().active_instance().players[player].opening_hand;
        let mut after = before;
        after.mulligans_taken = before
            .mulligans_taken
            .checked_add(1)
            .ok_or(EngineFault::RevisionOverflow)?;
        let context = transaction
            .state()
            .active_flow_context()
            .map_err(|_| EngineFault::EventApply)?;
        let hand = context
            .location(ZoneKind::Hand, Some(*player))
            .ok_or(EngineFault::DrawPlayer)?;
        after.status = if after.bottom_count() > 0
            && context
                .objects_in(hand)
                .is_some_and(|hand| !hand.is_empty())
        {
            OpeningHandStatus::Bottoming
        } else {
            OpeningHandStatus::Deciding
        };
        let event = MagicEventKind::OpeningHandChanged {
            game: transaction.state().active_game_id(),
            player: *player,
            before,
            after,
        };
        stage(transaction, events, event, RULE)?;
    }
    Ok(())
}
