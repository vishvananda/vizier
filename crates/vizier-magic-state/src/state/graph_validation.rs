#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeSet;

use vizier_core::{ArenaSlotRef, EventSeq, PlayerId};

use super::{
    CardSubstrate, ComponentOwner, ExecutionState, FlowAddress, FlowStatus, GameInstanceId,
    GameInstanceState, GameInstanceStatus, MagicState, MatchStatus, ObjectReference, ObjectRole,
    PlayerParticipation, PriorityState, RecordStatus, RegionScope, RelationEndpoint, RelationKind,
    StateValidationError, StepKind, TeamParticipation, ZoneKind,
};

#[path = "graph_flow.rs"]
mod flow;
#[path = "graph_game_history.rs"]
mod history;
#[path = "graph_object.rs"]
pub(super) mod object;
#[path = "graph_relation.rs"]
pub(super) mod relation;

pub(super) use flow::*;
pub(super) use object::*;
pub(super) use relation::*;

pub const MAXIMUM_STATE_ITEMS: usize = 1_000_000;

pub(super) fn validate_graph(state: &MagicState) -> Result<(), StateValidationError> {
    validate_cursors_and_status(state)?;
    validate_game_tree(state)?;
    history::validate_history(state)?;
    for (game_id, game) in state.instances.iter() {
        validate_regions(game)?;
        validate_players_and_teams(state, game_id, game)?;
        validate_flows(state, game_id, game)?;
        validate_execution(state, game_id, game)?;
        validate_rules_history(state, game_id, game)?;
    }
    validate_objects(state)?;
    super::dungeon_progress::validate(state)?;
    validate_trigger_identities(state)?;
    validate_relation_contracts(state)?;
    validate_last_known_details(state)
}

fn validate_trigger_identities(state: &MagicState) -> Result<(), StateValidationError> {
    let pending = state.instances.iter().flat_map(|(_, game)| {
        game.flows
            .iter()
            .flat_map(|(_, flow)| flow.pending_triggers.iter().map(|trigger| trigger.id))
    });
    let stacked = state.objects().iter().filter_map(|(_, object)| {
        if let ObjectRole::InherentAbility(ability) = &object.role {
            return Some(ability.trigger);
        }
        let ObjectRole::StackAbility(ability) = &object.role else {
            return None;
        };
        match ability.kind {
            super::StackAbilityKind::Triggered { trigger }
            | super::StackAbilityKind::ReflexiveTriggered { trigger } => Some(trigger),
            super::StackAbilityKind::Activated => None,
        }
    });
    let mut seen = BTreeSet::new();
    for id in pending.chain(stacked) {
        if id.0 == 0 || id.0 >= state.next_trigger.0 || !seen.insert(id) {
            return Err(StateValidationError::InvalidTrigger);
        }
    }
    Ok(())
}

fn validate_cursors_and_status(state: &MagicState) -> Result<(), StateValidationError> {
    if state.next_event.0 == 0 || state.next_transaction.0 == 0 || state.next_timestamp.0 == 0 {
        return Err(StateValidationError::InvalidGameStatus);
    }
    if let MatchStatus::Ended {
        event, outcomes, ..
    } = &state.status
    {
        let root = state
            .instances
            .get(state.root_game)
            .ok_or(StateValidationError::MissingRoot)?;
        if event.0 > state.next_event.0 || !valid_outcomes(root, outcomes) {
            return Err(StateValidationError::InvalidGameStatus);
        }
    }
    Ok(())
}

fn validate_game_tree(state: &MagicState) -> Result<(), StateValidationError> {
    for (game_id, game) in state.instances.iter() {
        if game_id == state.root_game {
            if game.parent.is_some() {
                return Err(StateValidationError::InvalidGameTree);
            }
        } else {
            let parent = game
                .parent
                .as_ref()
                .ok_or(StateValidationError::InvalidGameTree)?;
            let parent_game = state
                .instances
                .get(parent.game)
                .ok_or(StateValidationError::InvalidGameTree)?;
            let parent_flow = parent_game
                .flows
                .get(parent.flow)
                .ok_or(StateValidationError::InvalidGameTree)?;
            if parent.game == game_id
                || (!matches!(game.status, GameInstanceStatus::Retired { .. })
                    && !matches!(
                        parent_flow.status,
                        FlowStatus::SuspendedBySubgame { child } if child == game_id
                    ))
            {
                return Err(StateValidationError::InvalidGameTree);
            }
            validate_parent_chain(state, game_id)?;
        }
        if matches!(game.status, GameInstanceStatus::Retired { .. }) {
            return Err(StateValidationError::InvalidGameStatus);
        }
        if let GameInstanceStatus::Complete {
            event, outcomes, ..
        } = &game.status
            && (event.0 > state.next_event.0 || !valid_outcomes(game, outcomes))
        {
            return Err(StateValidationError::InvalidGameStatus);
        }
        for (flow_id, flow) in game.flows.iter() {
            if let FlowStatus::SuspendedBySubgame { child } = flow.status {
                let child_parent = state
                    .instances
                    .get(child)
                    .filter(|child| !matches!(child.status, GameInstanceStatus::Retired { .. }))
                    .and_then(|child| child.parent.as_ref());
                if child_parent
                    .is_none_or(|parent| parent.game != game_id || parent.flow != flow_id)
                {
                    return Err(StateValidationError::InvalidGameTree);
                }
            }
        }
    }
    Ok(())
}

fn validate_parent_chain(
    state: &MagicState,
    mut game_id: GameInstanceId,
) -> Result<(), StateValidationError> {
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(game_id) || seen.len() > state.instances.len() {
            return Err(StateValidationError::InvalidGameTree);
        }
        let game = state
            .instances
            .record(game_id)
            .ok_or(StateValidationError::InvalidGameTree)?;
        match game.parent() {
            Some(parent) => game_id = parent.game,
            None if game_id == state.root_game => return Ok(()),
            None => return Err(StateValidationError::InvalidGameTree),
        }
    }
}

fn valid_outcomes(game: &super::GameInstanceState, outcomes: &[super::PlayerOutcome]) -> bool {
    let players = outcomes
        .iter()
        .map(|outcome| outcome.player)
        .collect::<BTreeSet<_>>();
    outcomes.len() == game.players.len()
        && players.len() == outcomes.len()
        && players == game.players.keys().copied().collect()
}

fn validate_regions(game: &super::GameInstanceState) -> Result<(), StateValidationError> {
    for (_, region) in game.regions.iter() {
        validate_region_configuration(game, &region.configuration())?;
        if region.loose_objects.len() > MAXIMUM_STATE_ITEMS
            || region.containers.len() > MAXIMUM_STATE_ITEMS
        {
            return Err(StateValidationError::InvalidRegion);
        }
        for (_, container) in region.containers.iter() {
            if container.objects.len() > MAXIMUM_STATE_ITEMS
                || !region_allows_containers(region.kind)
            {
                return Err(StateValidationError::InvalidRegion);
            }
        }
    }
    Ok(())
}

pub fn validate_region_configuration(
    game: &super::GameInstanceState,
    configuration: &super::RegionConfiguration,
) -> Result<(), StateValidationError> {
    let scope_exists = match configuration.scope {
        RegionScope::Shared => true,
        RegionScope::Player(player) => game.players.contains_key(&player),
        RegionScope::Team(team) => game.teams.contains_key(&team),
        RegionScope::Flow(flow) => game.flows.get(flow).is_some(),
    };
    if !scope_exists || !region_scope_matches_kind(configuration.kind, configuration.scope) {
        return Err(StateValidationError::InvalidRegion);
    }
    Ok(())
}

pub const fn region_allows_containers(kind: ZoneKind) -> bool {
    !matches!(kind, ZoneKind::Stack)
}

fn region_scope_matches_kind(kind: ZoneKind, scope: RegionScope) -> bool {
    match kind {
        ZoneKind::Library | ZoneKind::Hand | ZoneKind::Graveyard => {
            matches!(scope, RegionScope::Player(_))
        }
        ZoneKind::Stack => matches!(scope, RegionScope::Flow(_)),
        ZoneKind::Battlefield | ZoneKind::Exile | ZoneKind::Command | ZoneKind::Ante => {
            !matches!(scope, RegionScope::Flow(_))
        }
    }
}

fn validate_players_and_teams(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::GameInstanceState,
) -> Result<(), StateValidationError> {
    for player in game.players.values() {
        validate_counter_bag(&player.counters)?;
        validate_designations(state, game_id, &player.designations)?;
        if !player.speed.is_valid()
            || player.speed.triggered_turn.is_some_and(|turn| {
                turn.0 == 0 || !game.flows.iter().any(|(_, flow)| flow.turn.turn >= turn)
            })
            || !valid_participation(state, &player.participation)
            || player.turn_usage.lands_played.get() < 0
            || player.turn_usage.cards_drawn.get() < 0
            || player.turn_usage.spells_cast.get() < 0
            || player.turn_usage.nonhand_spells_cast.get() < 0
            || player.turn_usage.nonhand_spells_cast > player.turn_usage.spells_cast
            || player.turn_usage.qualified_spells_cast.iter().any(|count| {
                *count < super::GameInt::ZERO || *count > player.turn_usage.spells_cast
            })
            || player.turn_usage.previous_turn_spells_cast.get() < 0
            || player.turn_usage.attacks_declared.get() < 0
            || player.outside_game.len() > MAXIMUM_STATE_ITEMS
        {
            return Err(StateValidationError::InvalidPlayerState);
        }
        let mut outside = BTreeSet::new();
        for component_id in &player.outside_game {
            let component = state
                .components
                .get(*component_id)
                .ok_or(StateValidationError::InvalidPlayerState)?;
            if !outside.insert(*component_id)
                || component.current_object.is_some()
                || !component_owned_by(state, game_id, game, component, player.id)
            {
                return Err(StateValidationError::InvalidPlayerState);
            }
        }
        validate_mana(state, game_id, &player.mana)?;
    }
    for team in game.teams.values() {
        validate_counter_bag(&team.counters)?;
        validate_designations(state, game_id, &team.designations)?;
        if !valid_team_participation(state, &team.participation) {
            return Err(StateValidationError::InvalidGameStatus);
        }
    }
    Ok(())
}

fn valid_participation(state: &MagicState, value: &PlayerParticipation) -> bool {
    match value {
        PlayerParticipation::Playing => true,
        PlayerParticipation::Lost { event, .. }
        | PlayerParticipation::Conceded { event }
        | PlayerParticipation::Left { event } => event.0 <= state.next_event.0,
    }
}

fn valid_team_participation(state: &MagicState, value: &TeamParticipation) -> bool {
    match value {
        TeamParticipation::Playing => true,
        TeamParticipation::Lost { event, .. } | TeamParticipation::Left { event } => {
            event.0 <= state.next_event.0
        }
    }
}

fn component_owned_by(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::GameInstanceState,
    component: &super::CardComponentState,
    player: PlayerId,
) -> bool {
    match component.owner {
        ComponentOwner::Player(owner) => owner == player && game.players.contains_key(&owner),
        ComponentOwner::Binding(binding) => {
            state.owner_bindings.get(binding).is_some_and(|value| {
                value.game == game_id
                    && value.effective_owner == player
                    && value.retired_at.is_none()
            })
        }
    }
}

pub fn validate_counter_bag(bag: &super::CounterBag) -> Result<(), StateValidationError> {
    vizier_engine::counter::validate_counter_bag(bag, MAXIMUM_STATE_ITEMS)
        .map_err(|_| StateValidationError::InvalidCounterBag)
}

fn validate_mana(
    state: &MagicState,
    game_id: GameInstanceId,
    mana: &[super::ManaUnit],
) -> Result<(), StateValidationError> {
    if mana.len() > MAXIMUM_STATE_ITEMS {
        return Err(StateValidationError::InvalidMana);
    }
    for unit in mana {
        if unit.amount.get() <= 0
            || unit.produced_by.0 > state.next_event.0
            || !strictly_unique(&unit.restrictions)
            || !strictly_unique(&unit.riders)
            || unit
                .restrictions
                .iter()
                .any(|value| value.definition().is_none())
            || unit.riders.iter().any(|value| value.definition().is_none())
            || super::validate::validate_object_reference(state, game_id, &unit.source).is_err()
            || unit
                .cast_only
                .as_ref()
                .and_then(|restriction| restriction.spell.as_ref())
                .is_some_and(|spell| {
                    super::validate::validate_object_reference(state, game_id, spell).is_err()
                })
        {
            return Err(StateValidationError::InvalidMana);
        }
    }
    Ok(())
}

pub fn validate_designations(
    state: &MagicState,
    game_id: GameInstanceId,
    values: &[super::DesignationState],
) -> Result<(), StateValidationError> {
    validate_designations_at(state, game_id, values, None)
}

pub(super) fn validate_snapshot_designations(
    state: &MagicState,
    snapshot: &super::LastKnownState,
) -> Result<(), StateValidationError> {
    validate_designations_at(
        state,
        snapshot.game,
        &snapshot.object.designations,
        Some(snapshot.observed_at),
    )
}

fn validate_designations_at(
    state: &MagicState,
    game_id: GameInstanceId,
    values: &[super::DesignationState],
    observed_at: Option<EventSeq>,
) -> Result<(), StateValidationError> {
    if values.len() > MAXIMUM_STATE_ITEMS {
        return Err(StateValidationError::InvalidPlayerState);
    }
    let mut ids = BTreeSet::new();
    for value in values {
        let source = if let super::RulesSource::Object(reference) = &value.source {
            Some(reference)
        } else {
            None
        };
        let lasts_with = if let super::Duration::WhileSource(reference)
        | super::Duration::WhileSourceControlled(reference)
        | super::Duration::WhileSourceRemainsTapped {
            source: reference,
            ..
        } = &value.duration
        {
            Some(reference)
        } else {
            None
        };
        if !ids.insert(value.id)
            || value.created_at.0 > state.next_timestamp.0
            || (super::validate::validate_rules_source(state, game_id, &value.source).is_err()
                && !source.is_some_and(|named| left_since(state, game_id, observed_at, named)))
            || (super::validate::validate_duration(state, game_id, &value.duration).is_err()
                && !lasts_with.is_some_and(|named| left_since(state, game_id, observed_at, named)))
            || (super::validate::validate_typed_values(
                state,
                game_id,
                std::slice::from_ref(&value.value),
            )
            .is_err()
                && !was_live_when_observed(state, game_id, observed_at, value))
        {
            return Err(StateValidationError::InvalidPlayerState);
        }
    }
    Ok(())
}

/// Whether an immutable snapshot, taken at `observed_at`, names an object
/// that left after that or in the same event. A snapshot keeps the reference
/// that the object held then.
fn left_since(
    state: &MagicState,
    game: GameInstanceId,
    observed_at: Option<EventSeq>,
    named: &super::ObjectReference,
) -> bool {
    let (Some(observed_at), super::ObjectReference::Live(named)) = (observed_at, named) else {
        return false;
    };
    state
        .last_known
        .latest_for(*named)
        .and_then(|id| state.last_known.get(id))
        .is_some_and(|known| known.game == game && known.observed_at >= observed_at)
}

/// Whether the value of a designation of a snapshot names an object that left
/// since: the permanent that the host attacked, a source of the mana that
/// paid for it (rule 106.3), the object that it chose. A card that the host
/// had in exile must have left from there.
fn was_live_when_observed(
    state: &MagicState,
    game: GameInstanceId,
    observed_at: Option<EventSeq>,
    designation: &super::DesignationState,
) -> bool {
    let super::TypedValue::Object(reference) = &designation.value else {
        return false;
    };
    if !left_since(state, game, observed_at, reference) {
        return false;
    }
    if super::exile_record::entry_rule(designation.kind).is_none() {
        return true;
    }
    let super::ObjectReference::Live(named) = reference else {
        return false;
    };
    state
        .last_known
        .latest_for(*named)
        .and_then(|id| state.last_known.get(id))
        .is_some_and(|known| {
            !known.object.is_token()
                && state
                    .instances
                    .region_kind(game, known.object.location.region)
                    == Some(super::ZoneKind::Exile)
        })
}

/// Each fact of a game's rules history names a flow of the game and objects
/// or snapshots that exist, and a fact of the game is recorded once.
fn validate_rules_history(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &crate::state::GameInstanceState,
) -> Result<(), StateValidationError> {
    use crate::state::{HistoryFactKind, HistoryRecipient, HistorySpan};
    let history = &game.rules_history;
    for (index, fact) in history.facts.iter().enumerate() {
        let Some(flow) = game.flows.get(fact.flow) else {
            return Err(StateValidationError::InvalidRulesHistory);
        };
        let expected_span = fact.kind.family().span();
        if fact.span != expected_span
            || fact.turn.0 == 0
            || fact.turn > flow.turn.turn
            || (fact.span == HistorySpan::Turn && fact.turn != flow.turn.turn)
            || matches!(&fact.kind, HistoryFactKind::TurnEnded { .. } if fact.turn == flow.turn.turn)
            || matches!(&fact.kind, HistoryFactKind::Damage { amount, .. } if amount.get() <= 0)
            || matches!(&fact.kind, HistoryFactKind::Drew { ordinal, .. } if *ordinal == 0)
        {
            return Err(StateValidationError::InvalidRulesHistory);
        }
        let mut references = Vec::new();
        let mut recipient = |value: &HistoryRecipient| {
            if let HistoryRecipient::Object(object) = value {
                references.push(object.clone());
            }
        };
        match &fact.kind {
            HistoryFactKind::Damage {
                source,
                recipient: damaged,
                ..
            } => {
                recipient(damaged);
                references.extend(source.iter().cloned());
            }
            HistoryFactKind::DamagedThisGame {
                source,
                recipient: damaged,
            } => {
                recipient(damaged);
                references.push(source.clone());
            }
            HistoryFactKind::FriendlyTargeted { object } => references.push(object.clone()),
            HistoryFactKind::Happened { object, happening } => {
                if *happening == crate::state::Happening::RetainedDraw
                    && !index
                        .checked_sub(1)
                        .and_then(|i| history.facts.get(i))
                        .is_some_and(|previous| {
                            previous.flow == fact.flow
                                && previous.turn == fact.turn
                                && matches!(
                                    &previous.kind,
                                    HistoryFactKind::Drew {
                                        player,
                                        card: Some(ObjectReference::Live(card)),
                                        ..
                                    } if object == &ObjectReference::Live(*card)
                                        && game.players.get(player).is_some_and(|seat| {
                                            state.objects().get(*card).is_some_and(|row| {
                                                row.location.region == seat.regions.hand
                                                    && row.location.container.is_none()
                                            })
                                        })
                                )
                        })
                {
                    return Err(StateValidationError::InvalidRulesHistory);
                }
                if matches!(
                    happening,
                    crate::state::Happening::TurnedFaceUp
                        | crate::state::Happening::NoncombatDamaged
                ) && !valid_permanent_history(state, game, object)
                {
                    return Err(StateValidationError::InvalidRulesHistory);
                }
                references.push(object.clone());
            }
            HistoryFactKind::PermanentAcquired {
                permanent,
                controller,
            } => {
                if !valid_control_acquisition(state, game, permanent, *controller) {
                    return Err(StateValidationError::InvalidRulesHistory);
                }
            }
            HistoryFactKind::Died { creature, arrivals } => {
                if !valid_death_receipt(state, game, creature, arrivals) {
                    return Err(StateValidationError::InvalidRulesHistory);
                }
            }
            HistoryFactKind::Drew { card, .. } => references.extend(card.iter().cloned()),
            HistoryFactKind::TappedForAbility { permanent, source } => {
                references.extend(permanent.iter().cloned());
                references.push(source.clone());
            }
            HistoryFactKind::LifeGained { player, amount }
            | HistoryFactKind::Tallied { player, amount, .. } => {
                if *amount <= super::GameInt::ZERO || !state.instances.has_player(game_id, *player)
                {
                    return Err(StateValidationError::InvalidRulesHistory);
                }
            }
            HistoryFactKind::PermanentLeft { controller }
            | HistoryFactKind::NonlandPermanentEntered { controller } => {
                if !state.instances.has_player(game_id, *controller) {
                    return Err(StateValidationError::InvalidRulesHistory);
                }
            }
            HistoryFactKind::Discarded { card, .. } => references.push(card.clone()),
            HistoryFactKind::Moved { object, change } => {
                if !valid_move(state, game_id, object.as_ref(), change) {
                    return Err(StateValidationError::InvalidRulesHistory);
                }
                references.extend(object.iter().cloned());
            }
            HistoryFactKind::Paired {
                actor,
                object,
                actor_face,
                object_face,
                ..
            } => {
                if !actor_face.valid_pair_face()
                    || !object_face.valid_pair_face()
                    || !valid_move(state, game_id, Some(actor), actor_face)
                    || !valid_move(state, game_id, Some(object), object_face)
                {
                    return Err(StateValidationError::InvalidRulesHistory);
                }
                references.push(actor.clone());
                references.push(object.clone());
            }
            HistoryFactKind::NonlandPermanentLeft
            | HistoryFactKind::SpellWarped
            | HistoryFactKind::TurnEnded { .. } => {}
        }
        for reference in &references {
            super::validate::validate_object_reference(state, game_id, reference)
                .map_err(|_| StateValidationError::InvalidRulesHistory)?;
        }
        if let HistoryFactKind::Tallied { player, tally, .. } = fact.kind
            && tally.is_game_total()
            && history.facts.iter().take(index).any(|kept| {
                kept.flow == fact.flow && kept.kind.tally_amount(player, tally).is_some()
            })
        {
            return Err(StateValidationError::InvalidRulesHistory);
        }
        if (fact.span == HistorySpan::Game
            || matches!(
                fact.kind,
                HistoryFactKind::PermanentAcquired { .. }
                    | HistoryFactKind::Happened {
                        happening: crate::state::Happening::TurnedFaceUp
                            | crate::state::Happening::NoncombatDamaged,
                        ..
                    }
            ))
            && history.facts.iter().take(index).any(|kept| {
                kept.span == fact.span
                    && kept.flow == fact.flow
                    && kept.kind == fact.kind
                    && (fact.span == HistorySpan::Game || kept.turn == fact.turn)
            })
        {
            return Err(StateValidationError::InvalidRulesHistory);
        }
    }
    Ok(())
}

/// A move names players of its game, and a departure names its snapshot.
fn valid_move(
    state: &MagicState,
    game_id: GameInstanceId,
    object: Option<&ObjectReference>,
    change: &crate::state::HistoryMove,
) -> bool {
    state.instances.has_player(game_id, change.owner)
        && change.consistent()
        && change
            .damage
            .and_then(|damage| damage.player)
            .is_none_or(|player| state.instances.has_player(game_id, player))
        && change
            .controller
            .is_none_or(|controller| state.instances.has_player(game_id, controller))
        && !(change.departed && matches!(object, Some(ObjectReference::Live(_))))
        && change.subtypes.windows(2).all(|pair| pair[0] < pair[1])
}

pub fn valid_control_acquisition(
    state: &MagicState,
    game: &crate::state::GameInstanceState,
    permanent: &ObjectReference,
    player: PlayerId,
) -> bool {
    game.players.contains_key(&player) && valid_permanent_history(state, game, permanent)
}

/// A permanent of this game, still present or retained as it last existed.
pub fn valid_permanent_history(
    state: &MagicState,
    game: &GameInstanceState,
    permanent: &ObjectReference,
) -> bool {
    let permanent = match permanent {
        ObjectReference::Live(id) => state.objects().get(*id),
        ObjectReference::LastKnown(id) => state.last_known.get(*id).map(|row| &row.object),
    };
    permanent.is_some_and(|object| {
        object.game == game.id
            && matches!(object.role, crate::state::ObjectRole::Permanent(_))
            && game
                .regions
                .get(object.location.region)
                .is_some_and(|region| region.kind == ZoneKind::Battlefield)
    })
}

pub fn valid_death_receipt(
    state: &MagicState,
    game: &GameInstanceState,
    creature: &ObjectReference,
    arrivals: &[ObjectReference],
) -> bool {
    let ObjectReference::LastKnown(id) = creature else {
        return false;
    };
    if !state.last_known.get(*id).is_some_and(|snapshot| {
        snapshot.game == game.id
            && game
                .regions
                .get(snapshot.object.location.region)
                .is_some_and(|region| region.kind == ZoneKind::Battlefield)
    }) {
        return false;
    }
    let mut unique = BTreeSet::new();
    arrivals.iter().all(|arrival| {
        let ObjectReference::Live(id) = arrival else {
            return false;
        };
        unique.insert(*id)
            && state.objects().get(*id).is_some_and(|object| {
                object.game == game.id
                    && !object.is_token()
                    && game
                        .regions
                        .get(object.location.region)
                        .is_some_and(|region| region.kind == ZoneKind::Graveyard)
            })
    })
}
