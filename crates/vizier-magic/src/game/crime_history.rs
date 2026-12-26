//! Crimes (rule 700.13): a player commits one as a spell or ability of theirs
//! is announced with a target that is an opponent, something an opponent
//! controls, or a card in an opponent's graveyard. A copy is not announced,
//! and a changed target commits none. Recorded once, at the announcement, for
//! a pack with a program that reads player facts. Work: the targets of the one
//! stack object of the event.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;

use super::EngineFault;
use super::query::RulesQuery;
use super::turn_history::GameObservations;
use crate::state::{
    CastMethod, GameInt, HistoryObservation, HistoryObservationKind, MagicEventKind, MagicState,
    ObjectRole, ObjectState, PlayerTally, StackChoices, TargetRef, ZoneKind,
};

pub(super) fn observe(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &MagicEventKind,
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    if let MagicEventKind::ZoneChanged(batch) = event {
        for successor in batch
            .transitions
            .iter()
            .flat_map(|transition| &transition.successors)
        {
            announced(state, pack, rules, &successor.object, None, facts)?;
        }
    } else if let MagicEventKind::ObjectCreated { object, .. } = event {
        announced(state, pack, rules, object, None, facts)?;
    } else if let MagicEventKind::StackChoicesChanged { object, before, .. } = event
        && let Some(stack) = state.objects().get(*object)
    {
        announced(state, pack, rules, stack, Some(before), facts)?;
    }
    Ok(())
}

/// The controller and choices of a stack object that was announced, which a
/// copy never was.
fn announcement(object: &ObjectState) -> Option<(PlayerId, &StackChoices)> {
    if let ObjectRole::Spell(spell) = &object.role {
        return (spell.cast_via != CastMethod::Copy).then_some((spell.controller, &spell.choices));
    }
    if let ObjectRole::StackAbility(ability) = &object.role {
        return (!ability.is_copy).then_some((ability.controller, &ability.choices));
    }
    None
}

fn announced(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    object: &ObjectState,
    before: Option<&StackChoices>,
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let Some((controller, choices)) = announcement(object) else {
        return Ok(());
    };
    // A player faces a dilemma as they choose one or more modes. A copy
    // chooses none.
    let mut chosen = before.is_none_or(|before| before.modes.is_empty());
    if before.is_some()
        && let ObjectRole::StackAbility(ability) = &object.role
    {
        chosen &= super::trigger_placement::controller_chooses_modes(pack, ability);
    }
    if !choices.modes.is_empty() && chosen {
        dilemma(state, object.game, controller, facts);
    }
    // An announcement adds targets. A change of targets keeps their number.
    let earlier = before.map_or(0, |before| before.targets().count());
    if choices.targets().count() <= earlier {
        return Ok(());
    }
    let Some(context) = state.active_or_enclosing_flow(object.game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let opposing =
        |player: PlayerId| player != controller && query.players_are_opponents(controller, player);
    let crime = choices.targets().any(|target| match target {
        TargetRef::Player(player) => opposing(*player),
        TargetRef::Object(target) => query.object(*target).is_some_and(|object| {
            if matches!(object.role, ObjectRole::ZoneCard) {
                query.participating_players_iter().any(|player| {
                    opposing(player)
                        && object.location == query.location(ZoneKind::Graveyard, Some(player))
                })
            } else {
                query.controller(*target).is_some_and(opposing)
            }
        }),
        TargetRef::Team(_) => false,
    });
    if crime {
        facts.push(
            object.game,
            HistoryObservation {
                flow: context.address().flow,
                turn: context.flow().turn.turn,
                kind: HistoryObservationKind::Tallied {
                    player: controller,
                    tally: PlayerTally::CrimeCommitted,
                    amount: GameInt::new(1),
                },
            },
        );
    }
    Ok(())
}

fn dilemma(
    state: &MagicState,
    game: crate::state::GameInstanceId,
    player: PlayerId,
    facts: &mut GameObservations,
) {
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return;
    };
    let kind = HistoryObservationKind::Tallied {
        player,
        tally: PlayerTally::DilemmaFaced,
        amount: GameInt::new(1),
    };
    let turn = context.flow().turn.turn;
    facts.push(
        game,
        super::turn_history::observation(context.address().flow, turn, kind),
    );
}
