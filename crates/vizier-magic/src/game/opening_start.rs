//! Starting-player election before either opening hand is dealt.

use vizier_core::PlayerId;

use super::command::{faulted, rejected};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    MagicEventKind, MatchStatus, OpeningHandStatus, RuleTag, RulesSource, TurnPlayer,
    ZoneChangeContext,
};

pub(super) fn chooser(engine: &MagicEngine) -> Option<PlayerId> {
    if !matches!(engine.state.status(), MatchStatus::InProgress)
        || !super::turn::in_opening_setup(&engine.state)
    {
        return None;
    }
    let mut candidates =
        engine.active_game().players.values().filter(|player| {
            player.opening_hand.status == OpeningHandStatus::ChoosingStartingPlayer
        });
    let candidate = candidates.next()?;
    candidates.next().is_none().then_some(candidate.id)
}

pub(super) fn choose(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    on_play: bool,
) -> MagicOutcome {
    if chooser(engine) != Some(meta.player) {
        return rejected(CommandRejection::OpeningHandClosed);
    }
    let players = &engine.active_game().player_ring;
    let [first, second] = players.as_slice() else {
        return faulted(EngineFault::DrawPlayer);
    };
    let other = if *first == meta.player {
        *second
    } else {
        *first
    };
    let starting = if on_play { meta.player } else { other };
    let before = engine.active_flow().turn.clone();
    let mut after = before.clone();
    after.player = TurnPlayer::Active(starting);
    after.normal_turn_player = starting;
    after.player_turn_starts =
        std::collections::BTreeMap::from([(starting, before.started_at)]).into();

    let opening = engine.active_game().players[&meta.player].opening_hand;
    let mut decided = opening;
    decided.status = OpeningHandStatus::Deciding;
    let game = engine.state.active_game_id();
    let mut events = vec![MagicEventKind::OpeningHandChanged {
        game,
        player: meta.player,
        before: opening,
        after: decided,
    }];
    if before != after {
        events.push(MagicEventKind::TurnChanged {
            game,
            flow: engine.active_flow_id(),
            before,
            after,
        });
    }

    let hands = players
        .iter()
        .map(|player| {
            (
                *player,
                engine.active_game().players[player]
                    .opening_hand
                    .starting_size as usize,
            )
        })
        .collect::<Vec<_>>();
    let context = ZoneChangeContext {
        catalog: engine.pack.catalog(),
        characteristic_rules: &engine.characteristic_rules,
    };
    match super::opening_hands::deal_events(&engine.state, &context, &hands) {
        Ok((deal, failures)) => {
            events.extend(deal);
            events.extend(failures);
        }
        Err(error) => return faulted(error),
    }
    engine.commit_opening_hand(meta, RulesSource::Rule(RuleTag(103_001)), events)
}
