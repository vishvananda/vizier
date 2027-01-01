//! Current-turn occurrence tests. The engine records nonland departures
//! and warped spells in one flag (the Void ability word, rule 207.2c).
use oracle_ir_grammar::model::{
    ir::{self, Condition, EventSpec, Expr, ObjectEvent, ObjectFilter, PlayerSet},
    mtg_types::CardType,
};

/// All spells cast in this turn, regardless of controller or present zone.
pub(super) fn spells_cast_this_turn(objects: &ir::ObjectSet) -> bool {
    matches!(objects, ir::ObjectSet::FromHistory {
        event,
        window: ir::HistoryWindow::ThisTurn,
    } if matches!(event.as_ref(), EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: PlayerSet::All,
        spells: ObjectFilter::Any,
    }))
}

pub(crate) fn turn_history(expr: &Expr) -> Option<&EventSpec> {
    let Expr::EventHistory {
        event,
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::Occurrences,
    } = expr
    else {
        return None;
    };
    Some(event.as_ref())
}

/// The event of "it happened in this combat".
pub(super) fn history_at_least_one_combat(condition: &Condition) -> Option<&EventSpec> {
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisCombat,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    Some(event.as_ref())
}

pub(crate) fn history_at_least_one(condition: &Condition) -> Option<&EventSpec> {
    let Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    turn_history(left)
}

/// "Has dealt damage": the candidate is the source of a damage of any kind
/// at some time since it entered (rule 120.3).
pub(super) fn has_dealt_damage(condition: &Condition) -> bool {
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisGame,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        EventSpec::Damage(ir::DamageEvent {
            source_kind: ir::ObjectKind::Permanent,
            sources: ObjectFilter::SameObject(ir::ObjectRef::Candidate),
            recipients: ir::DamageRecipients::Any,
            kind: ir::DamageKind::Any,
            grouping: ir::DamageGrouping::SourceRecipient,
            subject: ir::DamageSubject::Source,
        })
    )
}

/// A candidate's participation against one announced target this turn.
pub(super) fn target_combat_pair(filter: &ObjectFilter) -> Option<(ir::PairEvent, u16, u16)> {
    let ObjectFilter::Condition(condition) = filter else {
        return None;
    };
    let EventSpec::Pair {
        event,
        objects: ObjectFilter::SameObject(ir::ObjectRef::Candidate),
        others: ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index }),
    } = history_at_least_one(condition)?
    else {
        return None;
    };
    Some((*event, slot.0, *index))
}

/// Both directions must refer to the same target and cover the union.
pub(super) fn target_combat_union(filter: &ObjectFilter) -> Option<(u16, u16)> {
    let ObjectFilter::AnyOf(parts) = filter else {
        return None;
    };
    let [first, second] = parts.as_slice() else {
        return None;
    };
    let (a, slot, index) = target_combat_pair(first)?;
    let (b, other_slot, other_index) = target_combat_pair(second)?;
    (slot == other_slot
        && index == other_index
        && matches!(
            (a, b),
            (ir::PairEvent::Blocks, ir::PairEvent::BecomesBlockedBy)
                | (ir::PairEvent::BecomesBlockedBy, ir::PairEvent::Blocks)
        ))
    .then_some((slot, index))
}

/// The current source's battlefield incarnation did not enter this turn.
pub(super) fn source_did_not_enter(condition: &Condition) -> bool {
    let Condition::Not(inner) = condition else {
        return false;
    };
    let Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter: ObjectFilter::Condition(history),
    } = inner.as_ref()
    else {
        return false;
    };
    entered_this_turn(history)
}

/// The candidate itself entered the battlefield at least once this turn.
pub(super) fn entered_this_turn(history: &Condition) -> bool {
    matches!(
        history_at_least_one(history),
        Some(EventSpec::ZoneChange {
            from: None,
            to: ir::EventZone::Battlefield,
            objects: ObjectFilter::SameObject(ir::ObjectRef::Candidate),
        })
    )
}

pub(crate) fn void_history(condition: &Condition) -> bool {
    let Condition::AnyOf(conditions) = condition else {
        return false;
    };
    let [first, second] = conditions.as_slice() else {
        return false;
    };
    let leaves = |condition| {
        matches!(history_at_least_one(condition), Some(EventSpec::Object {
        event: ObjectEvent::LeavesBattlefield,
        objects: ObjectFilter::Not(filter),
    }) if matches!(filter.as_ref(), ObjectFilter::CardType(CardType::Land)))
    };
    let warped = |condition| {
        matches!(
            history_at_least_one(condition),
            Some(EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players: PlayerSet::All,
                spells: ObjectFilter::State(ir::ObjectState::Warped),
            })
        )
    };
    (leaves(first) && warped(second)) || (leaves(second) && warped(first))
}

/// Both histories use the last upkeep of the same player. A creature
/// participating on either side of a block satisfies the disjunction.
pub(super) fn blocked_since_upkeep(filter: &ObjectFilter) -> bool {
    use ir::{ObjectHistory, ObjectWindow, PlayerRef};
    let ObjectFilter::AnyOf(filters) = filter else {
        return false;
    };
    let [first, second] = filters.as_slice() else {
        return false;
    };
    let history = |filter: &ObjectFilter| {
        let ObjectFilter::History {
            event,
            window: ObjectWindow::SinceLastUpkeepOf(PlayerRef::AbilityController),
        } = filter
        else {
            return None;
        };
        Some(event.to_owned())
    };
    matches!(
        (history(first), history(second)),
        (
            Some(ObjectHistory::Blocked),
            Some(ObjectHistory::WasBlocked)
        ) | (
            Some(ObjectHistory::WasBlocked),
            Some(ObjectHistory::Blocked)
        )
    )
}

/// A turn trigger can ask whether its observed object attacked. The
/// candidate of the nested filter is that object, even if the Aura moved.
pub(super) fn attacked_this_turn(condition: &Condition) -> bool {
    matches!(condition, Condition::ObjectMatches {
        object: ir::ObjectRef::EventSubject,
        filter: ObjectFilter::Condition(test),
    } if matches!(history_at_least_one(test),Some(EventSpec::Object {
        event: ir::ObjectEvent::Attacks,
        objects: ObjectFilter::SameObject(ir::ObjectRef::Candidate),
    })))
}

/// The turn event binds the object before the filter binds its candidate.
pub(super) fn observed_did_not_attack(condition: &Condition) -> bool {
    matches!(condition,Condition::ObjectMatches{
        object:ir::ObjectRef::EventSubject,
        filter:ObjectFilter::Condition(test),
    } if candidate_did_not_attack_this_turn(test))
}

/// Damage history with the source incarnation and recipient preserved.
pub(super) fn source_damage_this_game(condition: &ir::Condition) -> Option<&ir::DamageRecipients> {
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisGame,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    let ir::EventSpec::Damage(ir::DamageEvent {
        sources: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        source_kind: ir::ObjectKind::Permanent,
        recipients,
        kind: ir::DamageKind::Any,
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Recipient,
    }) = event.as_ref()
    else {
        return None;
    };
    Some(recipients)
}

/// A candidate's current-turn attack history, scoped to its current incarnation.
pub(super) fn candidate_did_not_attack_this_turn(condition: &Condition) -> bool {
    let Condition::Not(inner) = condition else {
        return false;
    };
    matches!(
        history_at_least_one(inner),
        Some(EventSpec::Object {
            event: ObjectEvent::Attacks,
            objects: ObjectFilter::SameObject(ir::ObjectRef::Candidate),
        })
    )
}

/// The candidate in each history is the object tested by `ObjectMatches`.
pub(super) fn source_attacked_or_blocked(condition: &ir::Condition) -> bool {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter: ir::ObjectFilter::AnyOf(filters),
    } = condition
    else {
        return false;
    };
    let [first, second] = filters.as_slice() else {
        return false;
    };
    let event = |filter: &ir::ObjectFilter, expected: ir::ObjectEvent| {
        matches!(filter, ir::ObjectFilter::Condition(condition)
            if matches!(condition.as_ref(), ir::Condition::Compare {
                left: ir::Expr::EventHistory {
                    event,
                    window: ir::HistoryWindow::ThisCombat,
                    measure: ir::HistoryMeasure::Occurrences,
                },
                test: ir::NumberTest::Compare {
                    comparison: ir::Comparison::GreaterOrEqual,
                    value: ir::Expr::Constant(1),
                },
            } if matches!(event.as_ref(), ir::EventSpec::Object {
                event, objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Candidate),
            } if *event == expected)))
    };
    (event(first, ir::ObjectEvent::Attacks) && event(second, ir::ObjectEvent::Blocks))
        || (event(first, ir::ObjectEvent::Blocks) && event(second, ir::ObjectEvent::Attacks))
}

/// The candidate did not attack during this combat.
pub(super) fn candidate_did_not_attack_this_combat(condition: &Condition) -> bool {
    let Condition::Not(inner) = condition else {
        return false;
    };
    matches!(inner.as_ref(), Condition::Compare {
        left: Expr::EventHistory { event, window: ir::HistoryWindow::ThisCombat, measure: ir::HistoryMeasure::Occurrences },
        test: ir::NumberTest::Compare { comparison: ir::Comparison::GreaterOrEqual, value: Expr::Constant(1) },
    } if matches!(event.as_ref(), EventSpec::Object { event: ObjectEvent::Attacks,
        objects: ObjectFilter::SameObject(ir::ObjectRef::Candidate) }))
}

/// A creature damaged by this source died during the current turn.
pub(super) fn source_damage_death(event: &EventSpec) -> bool {
    matches!(event, EventSpec::ZoneChange {
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
        objects,
    } if super::event_subject::damaged_creature(objects))
}

/// Battlefield creatures participating in either direction against a target.
fn target_combat_opponents(objects: &ir::ObjectSet) -> Option<(u16, u16)> {
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ir::ObjectFilter::AllOf(parts),
    } = objects
    else {
        return None;
    };
    let [first, second] = parts.as_slice() else {
        return None;
    };
    let creature = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)
        )
    };
    if creature(first) {
        target_combat_union(second)
    } else if creature(second) {
        target_combat_union(first)
    } else {
        None
    }
}

pub(super) fn destroy_opponents(
    scope: &mut super::bindings::Scope,
    objects: &ir::ObjectSet,
    regeneration: bool,
) -> bool {
    if scope.combat_history_target
        && scope.final_step
        && regeneration
        && target_combat_opponents(objects) == Some((0, 0))
    {
        let selector = crate::RelatedObjectSetSelector {
            subject: crate::EffectRecipient::Source,
            relation: crate::ObjectRelationKind::CombatOpponentThisTurn,
            filters: Vec::new(),
        };
        if let Some(program) =
            crate::compiler_triggers::lowering::destroy_related_objects_program(&selector, true)
            && scope.emitter.install_unbound_sole_program(program)
        {
            scope.combat_history_target = false;
            return true;
        }
    }
    false
}
