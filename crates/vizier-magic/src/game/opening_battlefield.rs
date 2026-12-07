//! Optional pregame placement after every player has kept (CR 103.6).
use super::in_flight::ObjectGroupChoiceSpec;
use super::{CardPack, EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    MagicEventKind, MagicState, ObjectRole, OpeningHandStatus, PermanentState, RegionPlacement,
    ZoneChangeRequest, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn current_choice(
    state: &MagicState,
    pack: &CardPack,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    if !super::turn::in_opening_setup(state) {
        return None;
    }
    let order = super::mulligan::players(state);
    if order.iter().any(|player| {
        !matches!(
            state.active_instance().players[player].opening_hand.status,
            OpeningHandStatus::Kept | OpeningHandStatus::PregameFinished
        )
    }) {
        return None;
    }
    for player in order {
        if state.active_instance().players[&player].opening_hand.status != OpeningHandStatus::Kept {
            continue;
        }
        let hand = super::query::location(state, ZoneKind::Hand, Some(player));
        let mut candidates = super::query::objects_in(state, hand)
            .iter()
            .copied()
            .filter(|object| {
                let Some(definition) = state
                    .objects()
                    .get(*object)
                    .and_then(super::trigger_reference::card_definition)
                else {
                    return false;
                };
                pack.abilities(definition).into_iter().any(|ability| {
                    ability
                        .active_zones
                        .zones
                        .contains(&vizier_content_magic::AbilityZone::Hand)
                        && ability
                            .primary_program()
                            .and_then(|id| pack.catalog().program(id))
                            .is_some_and(vizier_content_magic::is_opening_battlefield_program)
                })
            })
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            continue;
        }
        candidates.sort_unstable();
        return Some((
            player,
            ObjectGroupChoiceSpec {
                source: None,
                kind: ObjectGroupChoiceKind::PutPermanentFromHand,
                minimum: 0,
                maximum: u32::try_from(candidates.len()).ok()?,
                ordered: true,
                candidates,
            },
        ));
    }
    None
}

pub(super) fn events(
    engine: &MagicEngine,
    player: PlayerId,
    objects: &[ObjectId],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let mut state = engine.state.clone();
    let mut transaction = crate::state::EventTransaction::new(
        &mut state,
        super::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    );
    let mut events = Vec::new();
    let context = crate::state::ZoneChangeContext {
        catalog: engine.pack.catalog(),
        characteristic_rules: &engine.characteristic_rules,
    };
    for object in objects {
        let timestamp = transaction.state().next_timestamp;
        let request = ZoneChangeRequest::move_to(
            *object,
            engine.state.active_game_id(),
            battlefield,
            RegionPlacement::Top,
            ObjectRole::Permanent(PermanentState {
                base_controller: player,
                controlled_since: timestamp,
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: crate::state::DamageState {
                    marked: 0.into(),
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
        );
        let event = super::opening_hands::zone_event_with_context(
            transaction.state(),
            &context,
            &[request],
        )?;
        super::opening_hands::stage(&mut transaction, &mut events, event, super::mulligan::RULE)?;
    }
    let before = engine.active_game().players[&player].opening_hand;
    let mut after = before;
    after.status = OpeningHandStatus::PregameFinished;
    events.push(MagicEventKind::OpeningHandChanged {
        game: engine.state.active_game_id(),
        player,
        before,
        after,
    });
    Ok(events)
}

pub(super) fn valid_opening_stage(cursor: &super::in_flight::InFlightAction) -> bool {
    matches!(
        cursor.stage,
        super::in_flight::InFlightStage::ObjectGroupChoice {
            kind: ObjectGroupChoiceKind::OpeningHandBottom
                | ObjectGroupChoiceKind::PutPermanentFromHand,
            ..
        }
    )
}
