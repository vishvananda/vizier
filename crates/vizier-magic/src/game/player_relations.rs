//! The player that a relation of one object or of the attack declarations
//! names: the defending player of an attacker (rules 506.2, 508.5), the
//! enchanted player, the player a permanent chose, and who attacks whom.
//!
//! A declaration keeps one record on each attacker and one on the attacking
//! player, so a read after the creature left combat or the battlefield uses
//! its last known information (rule 508.5a).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::QueryKind;

use super::evaluator::RuntimeLookup;
use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::state::{
    ATTACKED_PLAYER, CombatState, DECLARED_DEFENDER, DefenderRef, DesignationOccurrenceId,
    DesignationState, Duration, MagicEventKind, ObjectReference, RelationEndpoint, RelationKind,
    RulesSource, TargetRef, TurnIdRef, TypedValue,
};

/// The slots of the declared defender records of one attacker.
const PLAYER_ATTACKED: u16 = 0;
pub(super) const PLANESWALKER_ATTACKED: u16 = 1;
pub(super) const BATTLE_ATTACKED: u16 = 2;

/// Add the records of one declaration to its events. An event that already
/// changes the designations of the same object or player is extended, so that
/// each change still starts from the state that the change before it left.
///
/// Work: one pass over the declared attackers and the events.
pub(super) fn record(
    engine: &MagicEngine,
    player: PlayerId,
    combat: &CombatState,
    declared: &[ObjectId],
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if !engine.pack.tracks_attack_eligibility() {
        return Ok(());
    }
    let game = engine.state.active_game_id();
    let duration = Duration::UntilEndOfTurn(TurnIdRef {
        game,
        flow: engine.active_flow_id(),
        turn: engine.active_flow().turn.turn,
    });
    let entry = |id: u64, kind, defender| DesignationState {
        id: DesignationOccurrenceId(id),
        kind,
        slot: 0,
        value: TypedValue::Player(defender),
        source: RulesSource::Rule(super::attack_eligibility::DECLARE_ATTACKERS),
        duration: duration.clone(),
        created_at: engine.state.next_timestamp,
    };
    let mut attacked = std::collections::BTreeSet::new();
    for assignment in &combat.attackers {
        if !declared.contains(&assignment.attacker) {
            continue;
        }
        if let DefenderRef::Player(defender) = assignment.declared_defender {
            attacked.insert(defender);
        }
        let object = assignment.attacker;
        let extended = mutations.iter_mut().find_map(|event| {
            if let MagicEventKind::ObjectDesignationsChanged {
                object: changed,
                after,
                ..
            } = event
                && *changed == object
            {
                Some(after)
            } else {
                None
            }
        });
        if let Some(after) = extended {
            let id = unused(engine.state.next_transaction.0, after)?;
            after.push(entry(id, DECLARED_DEFENDER, assignment.defending_player));
            if let Some((slot, value)) = attacked_permanent(&assignment.declared_defender) {
                let id = unused(engine.state.next_transaction.0, after)?;
                let mut record = entry(id, DECLARED_DEFENDER, assignment.defending_player);
                record.slot = slot;
                record.value = value;
                after.push(record);
            }
        } else {
            let before = engine
                .state
                .objects()
                .get(object)
                .ok_or(EngineFault::ProgramEvaluation)?
                .designations
                .clone();
            let mut after = before.clone();
            let id = unused(engine.state.next_transaction.0, &after)?;
            after.push(entry(id, DECLARED_DEFENDER, assignment.defending_player));
            if let Some((slot, value)) = attacked_permanent(&assignment.declared_defender) {
                let id = unused(engine.state.next_transaction.0, &after)?;
                let mut record = entry(id, DECLARED_DEFENDER, assignment.defending_player);
                record.slot = slot;
                record.value = value;
                after.push(record);
            }
            mutations.push(MagicEventKind::ObjectDesignationsChanged {
                object,
                before,
                after,
            });
        }
    }
    let known = &engine
        .active_game()
        .players
        .get(&player)
        .ok_or(EngineFault::ProgramEvaluation)?
        .designations;
    attacked.retain(|defender| {
        !known.iter().any(|designation| {
            designation.kind == ATTACKED_PLAYER
                && designation.duration == duration
                && designation.value == TypedValue::Player(*defender)
        })
    });
    if attacked.is_empty() {
        return Ok(());
    }
    let extended = mutations.iter_mut().find_map(|event| {
        if let MagicEventKind::PlayerDesignationsChanged {
            player: changed,
            after,
            ..
        } = event
            && *changed == player
        {
            Some(after)
        } else {
            None
        }
    });
    let mut added = extended
        .as_deref()
        .cloned()
        .unwrap_or_else(|| known.clone());
    for defender in attacked {
        let id = unused(engine.state.next_transaction.0, &added)?;
        added.push(entry(id, ATTACKED_PLAYER, defender));
    }
    if let Some(after) = extended {
        *after = added;
    } else {
        mutations.push(MagicEventKind::PlayerDesignationsChanged {
            game,
            player,
            before: known.clone(),
            after: added,
        });
    }
    Ok(())
}

/// The record of a declared defender that is not the player: its slot and the
/// permanent. The record of the defending player keeps slot zero.
fn attacked_permanent(defender: &DefenderRef) -> Option<(u16, TypedValue)> {
    match defender {
        DefenderRef::Player(_) => None,
        DefenderRef::Planeswalker(walker) => {
            Some((PLANESWALKER_ATTACKED, TypedValue::Object(walker.clone())))
        }
        DefenderRef::Battle(battle) => Some((BATTLE_ATTACKED, TypedValue::Object(battle.clone()))),
    }
}

fn unused(first: u64, records: &[DesignationState]) -> Result<u64, EngineFault> {
    let mut id = first;
    while records.iter().any(|record| record.id.0 == id) {
        id = id.checked_add(1).ok_or(EngineFault::ProgramEvaluation)?;
    }
    Ok(id)
}

/// The player of one object query. `Absent` when the object has none.
pub(super) fn object_player(
    query: RulesQuery<'_>,
    kind: QueryKind,
    object: &ObjectReference,
) -> RuntimeLookup<PlayerId> {
    let player = if kind == QueryKind::DefendingPlayer {
        defending_player(query, object)
    } else if kind == QueryKind::AttachedPlayer {
        attached_player(query, object)
    } else if kind == QueryKind::ChosenPlayer {
        chosen_player(query, object)
    } else if kind == QueryKind::ProtectedByOpponent {
        protector(query, object)
    } else {
        return RuntimeLookup::Unavailable;
    };
    RuntimeLookup::from_complete(player)
}

pub(super) fn players_relation(
    query: RulesQuery<'_>,
    kind: QueryKind,
    first: PlayerId,
    second: PlayerId,
) -> Option<bool> {
    query.player(first)?;
    query.player(second)?;
    if kind == QueryKind::PlayerAttacksPlayer {
        return Some(attacks(query, first, second));
    }
    if kind == QueryKind::PlayerAttackedPlayerThisTurn {
        return attacked_this_turn(query, first, second);
    }
    if kind == QueryKind::PlayerAttackedPlayerLastTurn {
        return Some(super::player_facts::attacked_last_turn(
            query, first, second,
        ));
    }
    None
}

/// The object as it is now, or its last known information.
fn known(query: RulesQuery<'_>, object: &ObjectReference) -> Option<ObjectReference> {
    let mut reference = object.clone();
    query.resume_information_reference(&mut reference)?;
    Some(reference)
}

/// The defending player of one attacker (rules 508.5 and 508.5a). An object
/// that did not attack has none.
pub(super) fn defending_player(
    query: RulesQuery<'_>,
    object: &ObjectReference,
) -> Option<PlayerId> {
    let reference = known(query, object)?;
    if let ObjectReference::Live(object) = reference
        && let Some(assignment) = query.active_flow().combat.as_ref().and_then(|combat| {
            combat
                .attackers
                .iter()
                .find(|assignment| assignment.attacker == object)
        })
    {
        return Some(assignment.defending_player);
    }
    query
        .reference_object(&reference)?
        .designations
        .iter()
        .rev()
        .find_map(|designation| {
            if let TypedValue::Player(player) = &designation.value
                && designation.kind == DECLARED_DEFENDER
                && query.duration_active(&designation.duration)
            {
                Some(*player)
            } else {
                None
            }
        })
}

/// The player that the Aura is attached to, or was as it left.
fn attached_player(query: RulesQuery<'_>, object: &ObjectReference) -> Option<PlayerId> {
    match known(query, object)? {
        ObjectReference::Live(object) => query.attached_player(object),
        ObjectReference::LastKnown(last_known) => {
            let snapshot = query.last_known(last_known)?;
            snapshot.relations.iter().find_map(|relation| {
                if relation.kind == RelationKind::Attachment
                    && relation.from == RelationEndpoint::Object(snapshot.object.id)
                    && let RelationEndpoint::Player(player) = relation.to
                {
                    Some(player)
                } else {
                    None
                }
            })
        }
    }
}

/// The protector of a battle that is on the battlefield now.
fn protector(query: RulesQuery<'_>, object: &ObjectReference) -> Option<PlayerId> {
    if let ObjectReference::Live(battle) = known(query, object)? {
        super::battle::protector(query, battle)
    } else {
        None
    }
}

/// The player that was chosen for this object.
fn chosen_player(query: RulesQuery<'_>, object: &ObjectReference) -> Option<PlayerId> {
    let reference = known(query, object)?;
    query
        .reference_object(&reference)?
        .designations
        .iter()
        .find_map(|designation| {
            if let TypedValue::Player(player) = &designation.value
                && designation.kind == crate::state::CHOSEN_PLAYER_DESIGNATION
                && designation.slot == 0
            {
                Some(*player)
            } else {
                None
            }
        })
}

/// Whether the object, or its last known information, holds the anchor word
/// with this tag as its entry choice (rule 607.2d).
pub(super) fn chose_anchor_word(
    query: RulesQuery<'_>,
    object: &ObjectReference,
    word: i64,
) -> Option<bool> {
    let reference = known(query, object)?;
    Some(
        query
            .reference_object(&reference)?
            .designations
            .iter()
            .any(|designation| {
                designation.kind == crate::state::CHOSEN_ANCHOR_WORD_DESIGNATION
                    && designation.slot == 0
                    && matches!(&designation.value, TypedValue::Integer(value) if value.get() == word)
            }),
    )
}

/// The player or planeswalker that one attacker attacks (rules 508.4 and
/// 608.2h). The current combat answers for a creature that is attacking. A
/// creature that left combat or the battlefield gives what it was declared to
/// attack. A battle is neither, and an attack on a planeswalker that left
/// combat reaches nothing.
pub(super) fn attacked_recipient(
    query: RulesQuery<'_>,
    object: &ObjectReference,
) -> RuntimeLookup<TargetRef> {
    let Some(reference) = known(query, object) else {
        return RuntimeLookup::Absent;
    };
    if let ObjectReference::Live(object) = reference
        && let Some(assignment) = query.active_flow().combat.as_ref().and_then(|combat| {
            combat
                .attackers
                .iter()
                .find(|assignment| assignment.attacker == object)
        })
    {
        return RuntimeLookup::from_complete(
            assignment.current_defender.as_ref().and_then(recipient_of),
        );
    }
    let Some(object) = query.reference_object(&reference) else {
        return RuntimeLookup::Absent;
    };
    // The records of one declaration are adjacent, the permanent after the
    // defending player. A later declaration of this turn follows them.
    let Some(declared) = object.designations.iter().rev().find(|designation| {
        designation.kind == DECLARED_DEFENDER && query.duration_active(&designation.duration)
    }) else {
        return RuntimeLookup::Absent;
    };
    let recipient = if declared.slot == PLAYER_ATTACKED
        && let TypedValue::Player(player) = declared.value
    {
        Some(TargetRef::Player(player))
    } else if declared.slot == PLANESWALKER_ATTACKED
        && let TypedValue::Object(walker) = &declared.value
    {
        recipient_of(&DefenderRef::Planeswalker(walker.clone()))
    } else {
        None
    };
    RuntimeLookup::from_complete(recipient)
}

fn recipient_of(defender: &DefenderRef) -> Option<TargetRef> {
    match defender {
        DefenderRef::Player(player) => Some(TargetRef::Player(*player)),
        DefenderRef::Planeswalker(ObjectReference::Live(walker)) => {
            Some(TargetRef::Object(*walker))
        }
        DefenderRef::Planeswalker(ObjectReference::LastKnown(_)) | DefenderRef::Battle(_) => None,
    }
}

/// Whether a creature of `attacker` attacks the player now. A creature that
/// attacks a planeswalker or a battle does not attack the player.
fn attacks(query: RulesQuery<'_>, attacker: PlayerId, defender: PlayerId) -> bool {
    query.active_flow().combat.as_ref().is_some_and(|combat| {
        combat.attackers.iter().any(|assignment| {
            assignment.controller == attacker
                && matches!(
                    assignment.current_defender,
                    Some(DefenderRef::Player(player)) if player == defender
                )
        })
    })
}

/// Whether any creature attacks the player now.
pub(super) fn being_attacked(query: RulesQuery<'_>, defender: PlayerId) -> bool {
    query.active_flow().combat.as_ref().is_some_and(|combat| {
        combat.attackers.iter().any(|assignment| {
            matches!(
                assignment.current_defender,
                Some(DefenderRef::Player(player)) if player == defender
            )
        })
    })
}

/// Whether `attacker` declared an attack on the player this turn.
fn attacked_this_turn(
    query: RulesQuery<'_>,
    attacker: PlayerId,
    defender: PlayerId,
) -> Option<bool> {
    Some(
        query
            .active_game()
            .players
            .get(&attacker)?
            .designations
            .iter()
            .any(|designation| {
                designation.kind == ATTACKED_PLAYER
                    && designation.value == TypedValue::Player(defender)
                    && query.duration_active(&designation.duration)
            }),
    )
}
