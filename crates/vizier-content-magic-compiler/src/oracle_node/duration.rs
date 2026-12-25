//! Source and affected-object intervals (rules 611.2a and 611.2b).
use super::context::{Lowered, Lowering};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    DurationCharacteristic, DurationComparison, DurationCondition, DurationEvent, DurationObject,
    DurationPlayer, MAXIMUM_DURATION_CONDITIONS,
};

pub(crate) fn conditions(duration: &ir::Duration) -> Option<Vec<DurationCondition>> {
    let mut conditions = if let ir::Duration::Either(parts) = duration {
        if !(2..=MAXIMUM_DURATION_CONDITIONS).contains(&parts.len()) {
            return None;
        }
        // The Oracle IR ends this duration at the first expired part.
        parts
            .iter()
            .map(while_condition)
            .collect::<Option<Vec<_>>>()?
    } else {
        vec![while_condition(duration)?]
    };
    // A duration comparison reads live objects. A separate condition must
    // end the effect when the source leaves to avoid requiring its last-known power.
    if conditions
        .iter()
        .any(|condition| matches!(condition, DurationCondition::CompareCharacteristics { .. }))
        && !conditions.iter().any(|condition| {
            matches!(
                condition,
                DurationCondition::ObjectIsTapped {
                    object: DurationObject::Source
                } | DurationCondition::ObjectControlledBy {
                    object: DurationObject::Source,
                    ..
                }
            )
        })
    {
        return None;
    }
    conditions.sort_unstable();
    conditions
        .windows(2)
        .all(|pair| pair[0] != pair[1])
        .then_some(conditions)
}

pub(crate) fn power_at_most_source_power(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::Property {
            property: ir::Property::Power,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::ObjectProperty {
                    object: ir::ObjectRef::Source,
                    property: ir::Property::Power,
                    information: ir::Information::CurrentOrLastKnown,
                },
            },
        }
    )
}

pub(crate) fn while_condition(duration: &ir::Duration) -> Option<DurationCondition> {
    use ir::{Duration, ObjectRef, PlayerRef};
    if matches!(
        duration,
        Duration::WhileControlled {
            player: PlayerRef::AbilityController,
            object: ObjectRef::Source,
        }
    ) {
        return Some(DurationCondition::ObjectControlledBy {
            object: DurationObject::Source,
            player: DurationPlayer::EffectController,
        });
    }
    let Duration::WhileMatches { object, filter } = duration else {
        return None;
    };
    if matches!(object, ObjectRef::Source) && matches!(filter, ir::ObjectFilter::Tapped) {
        return Some(DurationCondition::ObjectIsTapped {
            object: DurationObject::Source,
        });
    }
    if matches!(
        object,
        ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    ) && power_at_most_source_power(filter)
    {
        return Some(DurationCondition::CompareCharacteristics {
            left_object: DurationObject::Affected,
            left: DurationCharacteristic::Power,
            comparison: DurationComparison::LessThanOrEqual,
            right_object: DurationObject::Source,
            right: DurationCharacteristic::Power,
        });
    }
    None
}

/// Rule 611.2b. "For as long as" it has a counter, is tapped, is enchanted
/// or is equipped, where "it" is an object that the effect changes. A set is
/// changed one member at a time, and each member has its own effect and its
/// own interval. The engine binds such an interval to that object, so the
/// source of the effect may leave first.
pub(super) fn fact_on_affected(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
    duration: &ir::Duration,
) -> Option<Lowered<DurationCondition>> {
    use ir::{Comparison, Expr, ObjectFilter, ObjectRef, ObjectState};
    let ir::EffectSubjects::Objects(set) = affected else {
        return None;
    };
    let subject = if let ir::ObjectSet::One(subject) = set {
        Some(subject)
    } else {
        None
    };
    let (object, filter) = if let ir::Duration::WhileMatches { object, filter } = duration {
        (object, filter)
    } else if let ir::Duration::WhileItMatches(filter) = duration {
        (&ObjectRef::Affected, filter)
    } else {
        return None;
    };
    let same = match (object, subject) {
        (ObjectRef::Affected, _) | (ObjectRef::Source, Some(ObjectRef::Source)) => true,
        (
            ObjectRef::Target { slot, index },
            Some(ObjectRef::Target {
                slot: other,
                index: other_index,
            }),
        ) => slot.0 == other.0 && index == other_index,
        _ => false,
    };
    if !same {
        return None;
    }
    let object = DurationObject::Affected;
    if let ObjectFilter::Counters {
        kind: Some(kind),
        comparison,
        value,
    } = filter
    {
        let at_least_one = matches!(
            (comparison, value),
            (Comparison::GreaterOrEqual, Expr::Constant(1))
                | (Comparison::Greater, Expr::Constant(0))
        );
        return at_least_one.then(|| {
            super::vocabulary::counter_kind(lowering, kind)
                .map(|counter| DurationCondition::ObjectHasCounter { object, counter })
        });
    }
    // A source that remains tapped also bounds its own tap interval.
    if matches!(filter, ObjectFilter::Tapped) {
        return (!matches!(subject, Some(ObjectRef::Source)))
            .then_some(Ok(DurationCondition::ObjectIsTapped { object }));
    }
    let fact = if matches!(filter, ObjectFilter::State(ObjectState::Enchanted)) {
        vizier_rules::ObjectStateFact::Enchanted
    } else if matches!(filter, ObjectFilter::State(ObjectState::Equipped)) {
        vizier_rules::ObjectStateFact::Equipped
    } else {
        return None;
    };
    Some(Ok(DurationCondition::ObjectInState { object, fact }))
}

/// The later act that ends the duration "until a player ...". The act is of
/// any player, and the engine tells no more about it.
pub(super) fn occurrence(event: &ir::EventSpec) -> Option<DurationEvent> {
    if matches!(
        event,
        ir::EventSpec::Player {
            event: ir::PlayerEvent::PlaneswalksAway,
            players: ir::PlayerSet::All,
            objects: None,
        }
    ) {
        return Some(DurationEvent::Planeswalk);
    }
    matches!(
        event,
        ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: ir::PlayerSet::All,
            spells: ir::ObjectFilter::CardType(CardType::Creature),
        }
    )
    .then_some(DurationEvent::CreatureSpellCast)
}

/// What the engine lacks for a duration that no other rule names.
pub(super) fn unheld(duration: &ir::Duration) -> &'static str {
    use ir::Duration as D;
    match duration {
        D::WhileOnBattlefield(..) => "duration that another object's departure ends",
        D::WhileControlled { .. } => "duration that a change of this controller ends",
        D::WhileMatches { .. } => "duration condition on this object or characteristic",
        D::DuringNextUntapStep(..)
        | D::DuringControllersNextUntapStep
        | D::UntilNextUntapStep(..)
        | D::DuringControllersNextUntapSteps(..) => "duration of one player's untap step",
        D::Either(..) => "duration that the first of these events ends",
        D::UntilPaid { .. } => "duration that a payment ends",
        D::While(..) => "duration while a condition holds",
        D::UntilAnotherExiled { .. } => "duration that a later exile ends",
        D::UntilStateBasedActionsChecked => "duration that a state-based check ends",
        D::WhileFaceUpPlane(..)
        | D::WhileCastPermanentMatches { .. }
        | D::Primitive { .. }
        | D::EndOfTurn
        | D::EndOfCombat
        | D::Indefinite
        | D::UntilNextTurn(..)
        | D::UntilEndOfNextTurn(..)
        | D::UntilEndOfNextUpkeep(..)
        | D::ThroughNextTurn
        | D::EndOfCombatOnNextTurn(..)
        | D::ExtraTurn(..)
        | D::ExtraCombat(..)
        | D::UntilNext { .. }
        | D::UntilCast(..)
        | D::UntilEvent(..)
        | D::DuringNextTurn(..)
        | D::WhileExiled(..)
        | D::WhileAnyExiled(..)
        | D::WhileItMatches(..)
        | D::WhilePlayerHasCounter { .. }
        | D::UntilLibraryTopChanges(..) => "duration of this kind",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_intersection_is_canonical_and_refuses_duplicate_conditions() {
        let tap = || ir::Duration::WhileMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::Tapped,
        };
        let control = || ir::Duration::WhileControlled {
            object: ir::ObjectRef::Source,
            player: ir::PlayerRef::AbilityController,
        };
        let parts = conditions(&ir::Duration::Either(vec![tap(), control()])).unwrap();
        assert_eq!(parts.len(), 2);
        assert!(parts[0] < parts[1]);
        assert_eq!(
            conditions(&ir::Duration::Either(vec![control(), tap()])),
            Some(parts)
        );
        assert_eq!(conditions(&ir::Duration::Either(vec![tap(), tap()])), None);
        assert_eq!(
            conditions(&ir::Duration::Either(vec![tap(), ir::Duration::EndOfTurn])),
            None
        );
    }
}
