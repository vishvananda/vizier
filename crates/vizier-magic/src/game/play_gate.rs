//! The condition of a granted permission to play cards: "During any turn you
//! attacked with a Rogue, you may cast that card" and "you may play it if you
//! control a Kavu" (rule 601.3). The window is a term of the permission. Its
//! predicate and its words are in the program that made the grant, so the
//! effect stores nothing more, and the condition is asked each time the
//! permission is read.
//!
//! Work: one visit of each instruction of the granting program, then one pass
//! over the facts of the turn or over the permanents.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::TargetPredicateInput;
use vizier_core::PlayerId;
use vizier_rules::{
    HistoryEvent, HistoryMoveQuery, HistoryReduction, ObjectPredicate, Operation, PlayWindow,
    Register,
};

use super::evaluator::{PredicateInput, RuntimeQueries as _};
use super::query::RulesQuery;
use crate::state::{
    EffectState, Happening, HistoryFactKind, ObjectReference, RulesSource, ZoneKind,
};

/// What a gated permission asks: its window, predicate and word operands.
type Gate<'a> = (PlayWindow, Option<&'a ObjectPredicate>, &'a [Register]);

/// The first gated permission of the program: a program makes at most one.
fn gate(operations: &[Operation]) -> Option<Gate<'_>> {
    find_permission(operations, &|permission, predicate, words| {
        permission
            .window
            .is_gated()
            .then_some((permission.window, predicate, words))
    })
}

/// A recipient without the gate witness cannot use the grant as evidence
/// of another route to play a recorded card.
pub(super) fn has_gate(operations: &[Operation]) -> bool {
    gate(operations).is_some()
}

/// Read the same permission instructions for active gates and for checking
/// that a recipient's effect has the terms its program actually grants.
pub(super) fn find_permission<'a, T>(
    operations: &'a [Operation],
    visit: &impl Fn(
        vizier_rules::PlayPermission,
        Option<&'a ObjectPredicate>,
        &'a [Register],
    ) -> Option<T>,
) -> Option<T> {
    visit_permission(operations, &|permission, predicate, inputs, _block| {
        // The words come before the cards, the player and the duration.
        let end = inputs.len().checked_sub(3)?;
        visit(permission, predicate, inputs.get(..end)?)
    })
}

/// A single play shared by the members of a union, through the end of
/// the controller's next turn. Read both operands from the granting block.
pub(super) fn shared_play(operations: &[Operation]) -> Option<vizier_rules::PlayPermission> {
    use vizier_rules::{
        DurationKind, DurationPlayer, DurationStep, PlayActions, PlayFrequency,
        PlayPermissionCards, PlayZone, SelectorKind,
    };
    visit_permission(operations, &|permission, predicate, inputs, block| {
        let [cards, _player, duration] = inputs else {
            return None;
        };
        if permission.cards != PlayPermissionCards::Granted
            || permission.zone != PlayZone::Exile
            || permission.frequency != PlayFrequency::Total(1)
            || permission.actions != PlayActions::LandsAndSpells
            || permission.window != PlayWindow::AnyTurn
            || predicate.is_some()
        {
            return None;
        }
        let joined = block.iter().any(|op| {
            matches!(op, Operation::Select {
            out, selector: SelectorKind::ObjectSetUnion, ..
        } if out == cards)
        });
        let expires = block.iter().any(|op| {
            matches!(op, Operation::ConstDuration {
            out, value: DurationKind::UntilNextStep {
                player: DurationPlayer::EffectController, step: DurationStep::Cleanup,
            },
        } if out == duration)
        });
        (joined && expires).then_some(permission)
    })
}

fn visit_permission<'a, T>(
    operations: &'a [Operation],
    visit: &impl Fn(
        vizier_rules::PlayPermission,
        Option<&'a ObjectPredicate>,
        &'a [Register],
        &'a [Operation],
    ) -> Option<T>,
) -> Option<T> {
    operations.iter().find_map(|operation| {
        if let Operation::EmitPlayPermission {
            permission,
            predicate,
            inputs,
        } = operation
        {
            visit(*permission, predicate.as_ref(), inputs, operations)
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            visit_permission(then_operations, visit)
                .or_else(|| visit_permission(else_operations, visit))
        } else if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } = operation
        {
            visit_permission(operations, visit)
        } else {
            None
        }
    })
}

/// The constant subtype word of a register.
pub(super) fn word(operations: &[Operation], register: Register) -> Option<&str> {
    operations.iter().find_map(|operation| {
        if let Operation::ConstSubtype { out, value } = operation
            && *out == register
        {
            Some(value.as_str())
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            word(then_operations, register).or_else(|| word(else_operations, register))
        } else if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } = operation
        {
            word(operations, register)
        } else {
            None
        }
    })
}

/// Whether the source attacked this turn, also if it left the battlefield
/// since.
fn attacked(query: RulesQuery<'_>, source: &ObjectReference) -> bool {
    for fact in super::turn_history::this_turn(query) {
        if let HistoryFactKind::Moved { object, change } = fact
            && change.attacked
            && object.as_ref() == Some(source)
        {
            return true;
        }
    }
    false
}

/// Whether `player` put a lore counter on the source this turn, also if it
/// left the battlefield since.
fn lore_put(query: RulesQuery<'_>, source: &ObjectReference, player: PlayerId) -> bool {
    let asked = Happening::CountersPutBy {
        player,
        kind: super::counter_kind::LORE_COUNTER,
    };
    // The record of a source that left holds the identity that it had.
    let Some(source) = query.reference_object(source).map(|known| known.id) else {
        return false;
    };
    super::turn_history::this_turn(query).any(|fact| {
        matches!(fact, HistoryFactKind::Happened { object, happening }
            if *happening == asked
                && query.reference_object(object).is_some_and(|known| known.id == source))
    })
}

/// Whether `player` controls a permanent that the predicate accepts.
fn controls(
    query: RulesQuery<'_>,
    source: &RulesSource,
    player: PlayerId,
    predicate: &ObjectPredicate,
    words: &[&str],
) -> bool {
    let Some(words) = words
        .iter()
        .map(|word| {
            query
                .pack
                .catalog()
                .registries
                .subtypes
                .id_for(word)
                .map(TargetPredicateInput::Subtype)
        })
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    let source = if let RulesSource::Object(source) = source {
        Some(source)
    } else {
        None
    };
    let battlefield = query.location(ZoneKind::Battlefield, None);
    query.objects_in(battlefield).iter().any(|object| {
        query.controller(*object) == Some(player)
            && super::query::bound_predicate_holds(
                query,
                player,
                source,
                &ObjectReference::Live(*object),
                (predicate, &words),
                &[],
            )
    })
}

/// Whether the permission of `effect` applies to `player` now. A grant without
/// a condition always does.
pub(super) fn open(query: RulesQuery<'_>, effect: &EffectState, player: PlayerId) -> bool {
    let Some(program) = query.pack.catalog().program(effect.program) else {
        return true;
    };
    let Some((window, predicate, registers)) = gate(&program.operations) else {
        return true;
    };
    let Some(words) = registers
        .iter()
        .map(|register| word(&program.operations, *register))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    match window {
        PlayWindow::AnyTurn | PlayWindow::OwnTurn => true,
        PlayWindow::EachPlayersTurn => false, // Static permissions only.
        // Only the creatures of the active player attack, so the attackers of
        // this turn are the player's when the turn is theirs.
        PlayWindow::Attacked(count) => {
            let words = words
                .iter()
                .map(|word| PredicateInput::SubtypeName(word))
                .collect::<Vec<_>>();
            query.active_flow().turn.player.active() == Some(player)
                && super::filtered_history::count(
                    query,
                    HistoryMoveQuery {
                        event: HistoryEvent::Attack,
                        reduction: HistoryReduction::Count,
                    },
                    predicate,
                    &words,
                    &[],
                )
                .is_some_and(|attackers| attackers >= i64::from(count))
        }
        PlayWindow::AttackedWithSource => {
            let RulesSource::Object(source) = &effect.source else {
                return false;
            };
            query.active_flow().turn.player.active() == Some(player) && attacked(query, source)
        }
        PlayWindow::CastSpell => query
            .player_spells_cast_this_turn(player, None)
            .is_some_and(|spells| spells > 0),
        PlayWindow::LoreOnSource => {
            let RulesSource::Object(source) = &effect.source else {
                return false;
            };
            lore_put(query, source, player)
        }
        PlayWindow::Controls => predicate
            .is_some_and(|predicate| controls(query, &effect.source, player, predicate, &words)),
    }
}
