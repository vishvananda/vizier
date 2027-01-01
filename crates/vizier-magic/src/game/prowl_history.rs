//! CR 702.76: combat damage captures its controller and creature types once.
use super::{EngineFault, MagicEngine};
use crate::state::{
    CharacteristicQuery, CharacteristicRules, DamageRecipient, DesignationKindId,
    DesignationOccurrenceId, DesignationState, Duration, MagicEventKind, MagicState,
    ObjectReference, RulesSource, TurnIdRef, TypedValue,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) const ENTITLEMENT: DesignationKindId = DesignationKindId(29);

fn duration(state: &MagicState) -> Option<Duration> {
    Some(Duration::UntilEndOfTurn(TurnIdRef {
        game: state.active_game_id(),
        flow: state.active_flow_address().flow,
        turn: state.active_flow_context().ok()?.flow().turn.turn,
    }))
}

pub(super) fn eligible(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    let mut query = CharacteristicQuery::cached(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        false,
    );
    let Ok(subject) = query.derive(object) else {
        return false;
    };
    eligible_types(engine, player, &subject.type_line)
}

pub(super) fn eligible_types(
    engine: &MagicEngine,
    player: PlayerId,
    types: &vizier_content_magic::TypeLine,
) -> bool {
    let Some(duration) = duration(&engine.state) else {
        return false;
    };
    engine.state.active_instance().players.get(&player).is_some_and(|state| {
        state.designations.iter().any(|record| {
            record.kind == ENTITLEMENT && record.duration == duration
                && matches!(record.value, TypedValue::CreatureType(kind) if types.subtypes.contains(&kind))
        })
    })
}

/// No source identity is retained: departure or a later type/control change
/// cannot erase the entitlement. Damage to any player qualifies, including self.
pub(super) struct DamageTypes {
    duration: Duration,
    types: std::collections::BTreeMap<
        PlayerId,
        std::collections::BTreeSet<vizier_content_magic::SubtypeId>,
    >,
}

pub(super) fn snapshot(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    damage: &crate::state::DamageEvent,
    checked: bool,
) -> Result<Option<DamageTypes>, EngineFault> {
    if !pack.has_prowl() {
        return Ok(None);
    }
    let Some(duration) = duration(state) else {
        return Ok(None);
    };
    let mut query = CharacteristicQuery::cached(state, pack.catalog(), rules, checked);
    let mut types = std::collections::BTreeMap::<PlayerId, std::collections::BTreeSet<_>>::new();
    for assignment in &damage.assignments {
        if !assignment.combat
            || !assignment.recipients.iter().any(|recipient| {
                matches!(recipient, DamageRecipient::Player { game, amount, .. }
                if *game == state.active_game_id() && *amount > crate::state::GameInt::ZERO)
            })
        {
            continue;
        }
        let ObjectReference::Live(source) = assignment.source else {
            continue;
        };
        let source = query
            .derive(source)
            .map_err(|_| EngineFault::Characteristics)?;
        if let Some(controller) = source.controller {
            types.entry(controller).or_default().extend(
                source
                    .type_line
                    .subtypes
                    .iter()
                    .copied()
                    .filter(|kind| pack.creature_types.contains(kind)),
            );
        }
    }
    Ok(Some(DamageTypes { duration, types }))
}

/// Construct the designation delta from the state after other damage entitlements
/// commit. Their records and identities must be preserved in this update.
pub(super) fn record(
    state: &MagicState,
    DamageTypes { duration, types }: DamageTypes,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut events = Vec::new();
    for (player, types) in types {
        let Some(player_state) = state.active_instance().players.get(&player) else {
            continue;
        };
        let before = player_state.designations.clone();
        let mut after = before.clone();
        for kind in types {
            if after.iter().any(|d| {
                d.kind == ENTITLEMENT
                    && d.duration == duration
                    && d.value == TypedValue::CreatureType(kind)
            }) {
                continue;
            }
            let id = after
                .iter()
                .map(|d| d.id.0)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or(EngineFault::ProgramEvaluation)?;
            after.push(DesignationState {
                id: DesignationOccurrenceId(id),
                kind: ENTITLEMENT,
                slot: 0,
                value: TypedValue::CreatureType(kind),
                source: RulesSource::Rule(super::prowl::RULE),
                created_at: state.next_timestamp,
                duration: duration.clone(),
            });
        }
        if before != after {
            events.push(MagicEventKind::PlayerDesignationsChanged {
                game: state.active_game_id(),
                player,
                before,
                after,
            });
        }
    }
    Ok(events)
}

#[cfg(test)]
#[path = "prowl_history_tests.rs"]
pub(super) mod tests;
