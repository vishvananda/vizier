//! The events of a turn that are counted for a player and not for their
//! objects: "for the first time each turn" of "one or more" (rule 603.2c),
//! and "your third die each turn". The event that a trigger observes is
//! counted before the trigger looks. Only a pack that asks keeps them.
//!
//! Work: one pass over the transitions of a zone change, with one read of
//! the types of each card that is discarded or put into a graveyard.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_core::PlayerId;

use super::EngineFault;
use super::query::RulesQuery;
use super::turn_history::GameObservations;
use crate::state::{
    MagicEventKind, MagicState, ObjectRole, PerformedKeywordAction, PlayerTally, ZoneChangeBatch,
    ZoneKind, ZoneMoveReason,
};

/// One die for each roll.
pub(super) fn die_rolls(state: &MagicState, event: &MagicEventKind, facts: &mut GameObservations) {
    if let MagicEventKind::KeywordActionPerformed {
        game,
        player,
        action: PerformedKeywordAction::RollDie,
        ..
    } = event
    {
        let die = (
            *player,
            PlayerTally::DieRolled,
            crate::state::GameInt::new(1),
        );
        super::player_facts::push(state, *game, die, facts);
    }
}

/// One fact for each player and kind of event, however many cards moved.
pub(super) fn zone_changes(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    changes: &ZoneChangeBatch,
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let game = changes.game;
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return Ok(());
    };
    let query = RulesQuery::for_flow(state, context.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let mut events: BTreeSet<(PlayerId, u8)> = BTreeSet::new();
    for transition in &changes.transitions {
        let owner = transition.last_known.effective_owner;
        let discard = matches!(transition.reason, ZoneMoveReason::Discard(_));
        let from_graveyard = query
            .active_game()
            .regions
            .get(transition.from.location.region)
            .is_some_and(|region| region.kind == ZoneKind::Graveyard);
        if discard {
            events.insert((owner, PlayerTally::DiscardEvent.tag()));
        }
        for successor in &transition.successors {
            let graveyard = query
                .active_game()
                .regions
                .get(successor.to.location.region)
                .is_some_and(|region| region.kind == ZoneKind::Graveyard);
            let arrives = graveyard && !from_graveyard && !successor.object.is_token();
            let copy = matches!(
                &successor.object.role,
                ObjectRole::Spell(spell) if spell.cast_via == crate::state::CastMethod::Copy
            );
            if !(discard || arrives) || copy || successor.object.game != game {
                continue;
            }
            let characteristics = query
                .current_characteristics_shared(successor.object.id)
                .map_err(|_| EngineFault::Characteristics)?;
            let types = &characteristics.type_line.card_types;
            let land = pack
                .permanent_type_id(vizier_content_magic::PermanentType::Land)
                .is_some_and(|land| types.contains(&land));
            if discard && !land {
                events.insert((owner, PlayerTally::NonlandDiscardEvent.tag()));
            }
            if arrives && land {
                events.insert((owner, PlayerTally::LandArrivalEvent.tag()));
            }
        }
    }
    for (player, tag) in events {
        if let Some(tally) = PlayerTally::from_tag(u32::from(tag)) {
            let one = (player, tally, crate::state::GameInt::new(1));
            super::player_facts::push(state, game, one, facts);
        }
    }
    Ok(())
}
