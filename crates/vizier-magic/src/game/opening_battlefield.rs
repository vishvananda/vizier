//! Actions in a kept opening hand, after every player has kept (CR 103.6):
//! begin the game with a card on the battlefield, or reveal it for its
//! delayed trigger (103.6b and 603.7g). One choice holds both, in the order
//! that the player states.
use super::in_flight::ObjectGroupChoiceSpec;
use super::query::RulesQuery;
use super::{CardPack, EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    MagicEventKind, MagicState, ObjectReference, ObjectRole, OpeningHandStatus, PermanentState,
    RegionPlacement, TypedValue, ZoneChangeRequest, ZoneKind,
};
use vizier_content_magic::{AbilityDefId, AbilityDefinition, AbilityZone};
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
                pack.abilities(definition)
                    .into_iter()
                    .any(|ability| action(pack, ability).is_some())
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

#[derive(Clone, Copy)]
enum OpeningAction {
    Battlefield,
    /// The reveal ability, and whether each opponent gets a trigger.
    Reveal(AbilityDefId, bool),
}

fn action(pack: &CardPack, ability: &AbilityDefinition) -> Option<OpeningAction> {
    if !ability.active_zones.zones.contains(&AbilityZone::Hand) {
        return None;
    }
    let program = ability
        .primary_program()
        .and_then(|id| pack.catalog().program(id))?;
    if vizier_content_magic::is_opening_battlefield_program(program) {
        Some(OpeningAction::Battlefield)
    } else {
        vizier_content_magic::opening_reveal(program)
            .map(|each_opponent| OpeningAction::Reveal(ability.id, each_opponent))
    }
}

/// The reveal of a chosen card, or `None` for a card that begins the game on
/// the battlefield.
fn reveal_of(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<Option<(AbilityDefId, bool)>, EngineFault> {
    let definition = engine
        .state
        .objects()
        .get(object)
        .and_then(super::trigger_reference::card_definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    Ok(engine
        .pack
        .abilities(definition)
        .into_iter()
        .find_map(|ability| match action(&engine.pack, ability) {
            Some(OpeningAction::Reveal(id, each_opponent)) => Some((id, each_opponent)),
            Some(OpeningAction::Battlefield) | None => None,
        }))
}

/// The delayed triggers that the reveal of `card` creates (rule 603.7g): the
/// source is the card, and the controller is the player who revealed it.
fn arm(
    engine: &MagicEngine,
    transaction: &mut crate::state::EventTransaction<'_>,
    events: &mut Vec<MagicEventKind>,
    (player, card): (PlayerId, ObjectId),
    (ability, each_opponent): (AbilityDefId, bool),
) -> Result<(), EngineFault> {
    let catalog = engine.pack.catalog();
    let linked = catalog
        .linked_ability_with_role(ability, vizier_content_magic::CREATED_NEXT_LINK_ROLE)
        .and_then(|id| catalog.ability(id))
        .ok_or(EngineFault::AbilityDefinition)?;
    // The effect names the program of the ability that creates it.
    let program = catalog
        .ability(ability)
        .and_then(AbilityDefinition::primary_program)
        .ok_or(EngineFault::AbilityDefinition)?;
    let watched = if each_opponent {
        super::mulligan::players(&engine.state)
            .into_iter()
            .filter(|other| engine.rules_query().players_are_opponents(player, *other))
            .map(|other| vec![TypedValue::Player(other)])
            .collect()
    } else {
        vec![Vec::new()]
    };
    let source = ObjectReference::Live(card);
    for captured in watched {
        let query = RulesQuery::new(
            transaction.state(),
            &engine.pack,
            &engine.characteristic_rules,
        );
        let id = *query
            .next_effect_ids(1)?
            .first()
            .ok_or(EngineFault::EffectIdentity)?;
        let duration = super::effect_creation::effect_duration(
            query,
            vizier_rules::DurationKind::Permanent,
            &source,
            player,
        );
        let event = super::schedule::effect_event(
            query,
            id,
            super::schedule::DelayedTriggerSpec {
                source: source.clone(),
                controller: player,
                program,
                ability: linked.id,
                event_kind: super::schedule::CREATED_NEXT_SCHEDULE,
                captured,
                cancellation_cost: None,
                duration,
            },
        );
        super::opening_hands::stage(transaction, events, event, super::mulligan::RULE)?;
    }
    Ok(())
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
    let mut reveals = Vec::new();
    for object in objects {
        if reveal_of(engine, *object)?.is_some() {
            reveals.push((player, *object));
        }
    }
    // One batch gives the grants of all revealed cards their identities. A
    // grant is seen by its viewer only and changes no fact that a later
    // event of this batch reads, so the staged state does not need it.
    if let Some((_, first)) = reveals.first() {
        events.extend(super::entry_payment::reveal_events(
            engine, *first, &reveals,
        )?);
    }
    for object in objects {
        if let Some(reveal) = reveal_of(engine, *object)? {
            arm(
                engine,
                &mut transaction,
                &mut events,
                (player, *object),
                reveal,
            )?;
            continue;
        }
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
