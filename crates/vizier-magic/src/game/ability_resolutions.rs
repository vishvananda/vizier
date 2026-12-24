//! How often an ability of one object has resolved this turn (rule 608.2h).
//! The record is a designation of the controller that names the ability and
//! the source object, so a new object of the same card starts again and the
//! record stays with a source that left the battlefield.
//!
//! Recorded as a resolution starts, for an ability with a program that reads
//! it. Any other record would only tell apart positions that play the same.
//! An ability that does nothing because every target is illegal does not
//! resolve (608.2b). Work: the programs of the ability and the records of the
//! players, one for each such ability and source that resolved this turn.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::AbilityDefId;

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, FlowAddress,
    MagicEventKind, MagicState, ObjectReference, ObjectRole, RulesSource, StackAbilityKind,
    StackAbilityState, TurnIdRef, TypedValue,
};

/// The slot of the record holds the number of resolutions.
pub(crate) const MARKER: DesignationKindId = DesignationKindId(608_002);

/// A record of one ability of one object, which the independent roots bind
/// like an activation use.
pub(in crate::game) fn per_ability_use(kind: DesignationKindId) -> bool {
    kind == MARKER || kind == super::activation::ACTIVATION_MARKER
}

/// Whether the event only records that a resolution started. It changes no
/// object, so a reader of what an instruction did passes over it.
pub(super) fn is_record(event: &MagicEventKind) -> bool {
    let MagicEventKind::PlayerDesignationsChanged { before, after, .. } = event else {
        return false;
    };
    let mut added = after
        .iter()
        .filter(|value| !before.contains(value))
        .peekable();
    added.peek().is_some() && added.all(|value| value.kind == MARKER)
}

/// The record that a starting resolution makes.
pub(super) fn record(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &MagicEventKind,
) -> Result<Option<MagicEventKind>, EngineFault> {
    if !pack.tracks_ability_resolutions() {
        return Ok(None);
    }
    let MagicEventKind::StackResolvingChanged {
        game,
        flow,
        before: None,
        after: Some(object),
        // A restored start is no new resolution.
        observed_start: None,
        ..
    } = event
    else {
        return Ok(None);
    };
    let Some(stack) = state.objects().get(*object) else {
        return Ok(None);
    };
    let ObjectRole::StackAbility(ability) = &stack.role else {
        return Ok(None);
    };
    let definition = pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    if !vizier_content_magic::counts_own_resolutions(pack.catalog(), definition) {
        return Ok(None);
    }
    let address = FlowAddress {
        game: *game,
        flow: *flow,
    };
    let query = RulesQuery::for_flow(state, address, pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    // An event body is no resolution of a triggered ability.
    if super::event_body::is_body(pack.catalog(), ability.definition, ability.program)
        || does_nothing(query, *object, ability)?
    {
        return Ok(None);
    }
    let player = query
        .player(ability.controller)
        .ok_or(EngineFault::TriggerPlayer)?;
    let before = player.designations.clone();
    let mut after = before.clone();
    let index = after
        .iter()
        .position(|value| names(value, &ability.source, ability.definition));
    let count = index
        .map(|index| &after[index])
        .filter(|value| query.duration_active(&value.duration))
        .map_or(0, |value| value.slot);
    let next = before
        .iter()
        .map(|value| value.id.0)
        .max()
        .unwrap_or(0)
        .max(query.next_transaction().0)
        .checked_add(1)
        .ok_or(EngineFault::EffectIdentity)?;
    let record = DesignationState {
        id: DesignationOccurrenceId(next),
        kind: MARKER,
        slot: count.checked_add(1).ok_or(EngineFault::EffectIdentity)?,
        value: TypedValue::AbilityDefinition(ability.definition),
        source: RulesSource::Object(ability.source.clone()),
        created_at: query.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: *game,
            flow: *flow,
            turn: query.active_flow().turn.turn,
        }),
    };
    match index {
        Some(index) => after[index] = record,
        None => after.push(record),
    }
    Ok(Some(MagicEventKind::PlayerDesignationsChanged {
        game: *game,
        player: ability.controller,
        before,
        after,
    }))
}

/// A program reads the state from before its resolution starts, so its change
/// of the controller's designations does not hold what the start recorded.
/// Carries the change over the records of the kinds that it leaves alone. A
/// change to a kind that moved in between stays, and its precondition fails.
/// Work: the records of one player.
pub(super) fn keep_concurrent_records(state: &MagicState, event: &mut MagicEventKind) {
    let MagicEventKind::PlayerDesignationsChanged {
        game,
        player,
        before,
        after,
    } = event
    else {
        return;
    };
    let Some(current) = state
        .instances
        .get(*game)
        .and_then(|instance| instance.players.get(player))
        .map(|record| &record.designations)
        .filter(|current| *current != before)
    else {
        return;
    };
    let touched: Vec<_> = before
        .iter()
        .filter(|value| !after.contains(value))
        .chain(after.iter().filter(|value| !before.contains(value)))
        .map(|value| value.kind)
        .collect();
    let moved = |value: &&DesignationState| touched.contains(&value.kind);
    if current.iter().filter(moved).ne(before.iter().filter(moved)) {
        return;
    }
    let merged = current
        .iter()
        .filter(|value| !moved(value))
        .chain(after.iter().filter(moved))
        .cloned()
        .collect();
    before.clone_from(current);
    *after = merged;
}

/// Whether the ability leaves the stack without its effects (608.2b, 603.4).
fn does_nothing(
    query: RulesQuery<'_>,
    object: vizier_core::ObjectId,
    ability: &StackAbilityState,
) -> Result<bool, EngineFault> {
    let definition = query
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    if super::resolution_evaluation::all_modal_targets_illegal(query, object).unwrap_or_else(|| {
        super::triggers::all_selected_targets_illegal(query, ability, definition)
    }) {
        return Ok(true);
    }
    let triggered = match ability.kind {
        StackAbilityKind::Triggered { .. } | StackAbilityKind::ReflexiveTriggered { .. } => true,
        StackAbilityKind::Activated => false,
    };
    Ok(triggered
        && definition.trigger.as_ref().is_some_and(|trigger| {
            !super::trigger_condition::resolution_holds(query, ability, trigger)
        }))
}

fn names(value: &DesignationState, source: &ObjectReference, ability: AbilityDefId) -> bool {
    value.kind == MARKER
        && value.value == TypedValue::AbilityDefinition(ability)
        && matches!(&value.source, RulesSource::Object(object) if object == source)
}

/// The resolutions of the ability of `source` this turn, counting the one in
/// progress. A program can run before the start of its resolution commits,
/// and then the record does not hold it yet.
pub(in crate::game) fn count(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    ability: AbilityDefId,
) -> i64 {
    let recorded: i64 = query
        .active_game()
        .players
        .values()
        .flat_map(|player| &player.designations)
        .filter(|value| names(value, source, ability) && query.duration_active(&value.duration))
        .map(|value| i64::from(value.slot))
        .sum();
    recorded + i64::from(query.active_flow().stack.resolving.is_none())
}
