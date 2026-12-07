//! Conditions with existing Vizier queries, independent of the effect they guard.

use oracle_ir::counter::{CounterKind as OracleCounter, CounterName};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::compiler_permanent_condition::battlefield_selector;
use crate::{
    EffectCondition, EffectRecipient, ManaColor, ObjectSetSelector, PermanentSetColor,
    PermanentType,
};

use super::{color, mechanics, target_move, tokens};

pub(super) fn lower(condition: &ir::Condition) -> Option<EffectCondition> {
    use ir::{Condition, Expr, NumberTest, PlayerRef, PlayerSet};
    if let Some((PlayerRef::AbilityController, filter, minimum)) = control_count(condition) {
        if minimum == 1 && snow_land(filter) {
            return Some(EffectCondition::SourceControllerControlsSnowLand);
        }
        if minimum == 1 && own_commander(filter) {
            return Some(EffectCondition::SourceControllerControlsOwnCommander);
        }
        return controls(
            controlled(filter, EffectRecipient::AbilityController)?,
            minimum,
        );
    }
    match condition {
        Condition::ExistsPlayer {
            players: PlayerSet::All,
            binding,
            condition,
        } => {
            let Some((PlayerRef::Bound(player), ir::ObjectFilter::Color(value), 1)) =
                control_count(condition)
            else {
                return None;
            };
            if player.0 != binding.0 {
                return None;
            }
            Some(EffectCondition::ObjectSetNonEmpty(Box::new(
                battlefield_selector(
                    None,
                    Some(PermanentSetColor::Constant(color(value)?)),
                    false,
                ),
            )))
        }
        Condition::ExistsPlayer {
            players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
            binding,
            condition,
        } => opponent(binding.0, condition),
        Condition::ExistsPlayer {
            players: PlayerSet::OthersThan(PlayerRef::AbilityController),
            binding,
            condition,
        } if matches!(condition.as_ref(), Condition::PlayerIsActive(PlayerRef::Bound(player))
            if player.0 == binding.0) =>
        {
            Some(EffectCondition::Not(Box::new(
                EffectCondition::SourceControllerIsActivePlayer,
            )))
        }
        Condition::Compare {
            left,
            test:
                NumberTest::Compare {
                    comparison,
                    value: Expr::Constant(value),
                },
        } => compare(left, comparison, *value),
        Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter:
                ir::ObjectFilter::Counters {
                    comparison,
                    kind: Some(counter),
                    value: Expr::Constant(value),
                },
        } => {
            let counter = super::permanents::counter(counter)?;
            match comparison {
                ir::Comparison::Equal => Some(EffectCondition::SourceCounterCountExact {
                    counter,
                    count: positive(*value)?,
                }),
                ir::Comparison::GreaterOrEqual => {
                    Some(EffectCondition::SourceCounterCountAtLeast {
                        counter,
                        count: positive(*value)?,
                    })
                }
                ir::Comparison::Greater => Some(EffectCondition::SourceCounterCountAtLeast {
                    counter,
                    count: positive(value.checked_add(1)?)?,
                }),
                _ => None,
            }
        }
        Condition::PlayerIsActive(PlayerRef::AbilityController) => {
            Some(EffectCondition::SourceControllerIsActivePlayer)
        }
        Condition::PlayerState {
            player: PlayerRef::AbilityController,
            state: ir::PlayerState::CitysBlessing,
        } => Some(EffectCondition::SourceControllerHasCitysBlessing),
        Condition::PlayerState {
            player: PlayerRef::AbilityController,
            state: ir::PlayerState::EnduringStory,
        } => Some(EffectCondition::SourceControllerHasEnduringStory),
        Condition::PlayerState {
            player: PlayerRef::AbilityController,
            state: ir::PlayerState::MaxSpeed,
        } => Some(EffectCondition::SourceControllerMaxSpeed),
        Condition::Not(condition) => Some(EffectCondition::Not(Box::new(lower(condition)?))),
        _ => None,
    }
}

pub(in crate::compiler::oracle_grammar) fn control_count(
    condition: &ir::Condition,
) -> Option<(&ir::PlayerRef, &ir::ObjectFilter, u32)> {
    use ir::{
        Comparison, Condition, EventZone, Expr, NumberTest, ObjectKind, ObjectSet, PlayerSet,
        ZoneScope,
    };
    let Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Expr::Constant(minimum),
            },
    } = condition
    else {
        return None;
    };
    let ObjectSet::Zone {
        scope:
            ZoneScope::Players {
                zone: EventZone::Battlefield,
                players: PlayerSet::One(player),
            },
        kind: ObjectKind::Permanent,
        filter,
    } = objects.as_ref()
    else {
        return None;
    };
    Some((player, filter, u32::try_from(*minimum).ok()?))
}

pub(in crate::compiler::oracle_grammar) fn controlled_creature_power_threshold(
    condition: &ir::Condition,
) -> Option<i64> {
    use ir::{Comparison, Expr, NumberTest, ObjectFilter, PlayerRef, Property};
    let Some((PlayerRef::AbilityController, ObjectFilter::AllOf(filters), 1)) =
        control_count(condition)
    else {
        return None;
    };
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::Property {
            property: Property::Power,
            test,
        },
    ]
    | [
        ObjectFilter::Property {
            property: Property::Power,
            test,
        },
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    let NumberTest::Compare {
        comparison: Comparison::GreaterOrEqual,
        value: Expr::Constant(threshold),
    } = test
    else {
        return None;
    };
    Some(*threshold)
}

fn controls(selector: ObjectSetSelector, minimum: u32) -> Option<EffectCondition> {
    match minimum {
        0 => None,
        1 => Some(EffectCondition::ObjectSetNonEmpty(Box::new(selector))),
        count => Some(EffectCondition::ObjectSetCountAtLeast {
            selector: Box::new(selector),
            count,
        }),
    }
}

fn opponent(binding: u32, condition: &ir::Condition) -> Option<EffectCondition> {
    use ir::{Condition, Expr, NumberTest, PlayerRef, PlayerSet, Recipients};
    if let Some((PlayerRef::Bound(player), filter, minimum)) = control_count(condition)
        && player.0 == binding
    {
        if minimum == 1
            && let ir::ObjectFilter::Color(value) = filter
        {
            return Some(EffectCondition::OpponentControlsPermanent {
                color: color(value)?,
            });
        }
        return controls(
            controlled(filter, EffectRecipient::TargetController)?,
            minimum,
        );
    }
    match condition {
        Condition::Compare {
            left:
                Expr::CountCounters {
                    recipients,
                    kind: Some(OracleCounter::Named(CounterName::PoisonCounter)),
                    information: ir::Information::CurrentOrLastKnown,
                },
            test:
                NumberTest::Compare {
                    comparison: ir::Comparison::GreaterOrEqual,
                    value: Expr::Constant(count),
                },
        } if matches!(recipients.as_ref(), Recipients::Players(PlayerSet::One(PlayerRef::Bound(player)))
            if player.0 == binding) =>
        {
            Some(EffectCondition::OpponentCountersAtLeast(
                vizier_content_magic::OpponentCounterThreshold {
                    counter: crate::CounterKind::Poison,
                    count: positive(*count)?,
                },
            ))
        }
        _ => None,
    }
}

fn controlled(filter: &ir::ObjectFilter, controller: EffectRecipient) -> Option<ObjectSetSelector> {
    use ir::ObjectFilter;
    let mut selector = battlefield_selector(Some(controller), None, false);
    let filters = match filter {
        ObjectFilter::AllOf(filters) if !filters.is_empty() => filters.as_slice(),
        filter => std::slice::from_ref(filter),
    };
    for filter in filters {
        match filter {
            ObjectFilter::CardType(kind) if selector.permanent_types.is_empty() => {
                selector
                    .permanent_types
                    .push(target_move::permanent_type(kind)?);
            }
            ObjectFilter::Subtype(kind)
                if selector.required_subtypes.is_empty() && selector.permanent_types.is_empty() =>
            {
                let (name, kind) = if let Some(land) = mechanics::land_label(kind) {
                    (land, PermanentType::Land)
                } else if matches!(
                    kind,
                    oracle_ir_grammar::model::mtg_types::SubType::Equipment
                ) {
                    ("Equipment", PermanentType::Artifact)
                } else {
                    (tokens::creature_subtype(kind)?, PermanentType::Creature)
                };
                selector.permanent_types.push(kind);
                selector.required_subtypes.push(name.to_owned());
            }
            ObjectFilter::Color(value) if selector.color.is_none() => {
                selector.color = Some(PermanentSetColor::Constant(color(value)?));
            }
            ObjectFilter::AnyOf(colors) if selector.color.is_none() => {
                let [ObjectFilter::Color(a), ObjectFilter::Color(b)] = colors.as_slice() else {
                    return None;
                };
                let (a, b) = (color(a)?, color(b)?);
                if a == b || a == ManaColor::Colorless || b == ManaColor::Colorless {
                    return None;
                }
                selector.color = Some(PermanentSetColor::AnyOfTwo(a, b));
            }
            ObjectFilter::Not(filter) if matches!(filter.as_ref(), ObjectFilter::Token) => {
                selector.nontoken = true;
            }
            ObjectFilter::Any => {}
            _ => return None,
        }
    }
    Some(selector)
}

fn snow_land(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter::{AllOf, CardType as Type, Supertype};
    use oracle_ir_grammar::model::mtg_types::SuperType;
    matches!(filter, AllOf(filters) if matches!(filters.as_slice(),
        [Type(CardType::Land), Supertype(SuperType::Snow)]
            | [Supertype(SuperType::Snow), Type(CardType::Land)]))
}

pub(super) fn own_commander(filter: &ir::ObjectFilter) -> bool {
    use ir::{ObjectFilter, ObjectState, PlayerRef, PlayerSet};
    matches!(filter, ObjectFilter::AllOf(filters) if matches!(filters.as_slice(),
        [ObjectFilter::State(ObjectState::Commander), ObjectFilter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController))]
            | [ObjectFilter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController)), ObjectFilter::State(ObjectState::Commander)]))
}

fn compare(left: &ir::Expr, test: &ir::Comparison, value: i64) -> Option<EffectCondition> {
    use ir::{Comparison as Op, Expr, ObjectFilter, PlayerRef};
    match (left, test, value) {
        (
            Expr::CountDistinct {
                objects,
                property: ir::DistinctProperty::Powers,
            },
            Op::GreaterOrEqual,
            value,
        ) if value >= 0
            && matches!(objects.as_ref(), ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter,
        } if super::activation::controlled_creatures(filter)) =>
        {
            Some(EffectCondition::ControllerDistinctCreaturePowersAtLeast(
                value,
            ))
        }
        (Expr::CountObjects(objects), Op::Equal, 0)
            if matches!(
                own_cards(objects, &ir::EventZone::Hand),
                Some(ObjectFilter::Any)
            ) =>
        {
            Some(EffectCondition::SourceControllerHandEmpty)
        }
        (Expr::CountObjects(objects), Op::GreaterOrEqual, value) => {
            if let Some(filter) = own_cards(objects, &ir::EventZone::Graveyard) {
                return match filter {
                    ObjectFilter::Any => {
                        Some(EffectCondition::SourceControllerGraveyardCardCountAtLeast(
                            positive(value)?,
                        ))
                    }
                    ObjectFilter::AnyOf(types)
                        if matches!(types.as_slice(),
                            [ObjectFilter::CardType(CardType::Instant), ObjectFilter::CardType(CardType::Sorcery)] |
                            [ObjectFilter::CardType(CardType::Sorcery), ObjectFilter::CardType(CardType::Instant)]) =>
                    {
                        Some(EffectCondition::SourceCountAtLeast {
                            count: crate::CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards,
                            minimum: positive(value)?,
                        })
                    }
                    ObjectFilter::AnyOf(types) if is_permanent_card_union(types) => Some(
                        EffectCondition::SourceControllerGraveyardPermanentCardCountAtLeast(
                            positive(value)?,
                        ),
                    ),
                    _ => None,
                };
            }
            count_controlled_permanents(objects, positive(value)?)
        }
        (
            Expr::CountDistinct {
                objects,
                property: ir::DistinctProperty::CardTypes,
            },
            Op::GreaterOrEqual,
            value,
        ) if matches!(
            own_cards(objects, &ir::EventZone::Graveyard),
            Some(ObjectFilter::Any)
        ) =>
        {
            Some(EffectCondition::SourceControllerGraveyardCardTypesAtLeast(
                positive(value)?,
            ))
        }
        (
            Expr::PlayerNumber {
                player: PlayerRef::AbilityController,
                number: ir::PlayerNumber::Life,
            },
            Op::LessOrEqual,
            value,
        ) if value >= 0 => Some(EffectCondition::SourceControllerLifeAtMost(value)),
        (
            Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
            Op::GreaterOrEqual,
            value,
        ) => history(event, value),
        _ => None,
    }
}

fn own_cards<'a>(
    objects: &'a ir::ObjectSet,
    requested: &ir::EventZone,
) -> Option<&'a ir::ObjectFilter> {
    match objects {
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope:
                ir::ZoneScope::Players {
                    zone,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
            filter,
        } if zone == requested => Some(filter),
        _ => None,
    }
}

fn count_controlled_permanents(objects: &ir::ObjectSet, minimum: u32) -> Option<EffectCondition> {
    use ir::{ObjectFilter, PlayerRef, PlayerSet};
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ObjectFilter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let ([
        ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        filter,
    ]
    | [
        filter,
        ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
    ]) = filters.as_slice()
    else {
        return None;
    };
    controls(
        controlled(filter, EffectRecipient::AbilityController)?,
        minimum,
    )
}

pub(super) fn is_permanent_card_union(types: &[ir::ObjectFilter]) -> bool {
    let required = [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Land,
        CardType::Planeswalker,
    ];
    types.len() == required.len()
        && required.iter().all(|expected| {
            types.iter().any(|filter| {
                matches!(filter, ir::ObjectFilter::CardType(kind)
                    if std::mem::discriminant(kind) == std::mem::discriminant(expected))
            })
        })
}

fn history(event: &ir::EventSpec, count: i64) -> Option<EffectCondition> {
    use ir::{EventSpec, ObjectFilter, PlayerRef, PlayerSet};
    match (event, count) {
        (
            EventSpec::Object {
                event: ir::ObjectEvent::LeavesBattlefield,
                objects: ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            },
            1,
        ) => Some(EffectCondition::SourceControllerPermanentLeftBattlefieldThisTurn),
        (
            EventSpec::ZoneChange {
                from: None,
                to: ir::EventZone::Battlefield,
                objects: ObjectFilter::AllOf(filters),
            },
            2,
        ) if matches!(filters.as_slice(),
                [ObjectFilter::Not(land), ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))]
                    | [ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)), ObjectFilter::Not(land)]
                if matches!(land.as_ref(), ObjectFilter::CardType(CardType::Land))) =>
        {
            Some(EffectCondition::SourceControllerCelebration)
        }
        (
            EventSpec::Player {
                event: ir::PlayerEvent::GainsLife,
                players: PlayerSet::One(PlayerRef::AbilityController),
                objects: None,
            },
            1,
        ) => Some(EffectCondition::SourceControllerGainedLifeThisTurn),
        _ => None,
    }
}

fn positive(value: i64) -> Option<u32> {
    u32::try_from(value).ok().filter(|&amount| amount > 0)
}

/// Recognize the exact event-history qualifier for the current candidate's
/// battlefield entry this turn. This is only a source-shape classifier: a
/// runtime target predicate must record entry separately from control changes.
pub(super) fn candidate_entered_battlefield_this_turn(condition: &ir::Condition) -> bool {
    matches!(condition,
        ir::Condition::Compare {
            left: ir::Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
        } if matches!(event.as_ref(), ir::EventSpec::ZoneChange {
            from: None,
            to: ir::EventZone::Battlefield,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Candidate),
        })
    )
}

/// Convert only a bounded conjunction with one permanent type, optional
/// token qualifier, and this candidate's exact battlefield entry this turn.
/// Callers must also verify the target domain and cardinality.
#[allow(
    dead_code,
    reason = "the grouped token-copy producer is not admitted yet"
)]
pub(super) fn entered_this_turn_target(
    filter: &ir::ObjectFilter,
) -> Option<crate::TargetSpecPredicate> {
    let ir::ObjectFilter::AllOf(terms) = filter else {
        return None;
    };
    let mut kind = None;
    let mut tokens_only = false;
    let mut entered = false;
    for term in terms {
        match term {
            ir::ObjectFilter::CardType(card_type) if kind.is_none() => {
                kind = Some(super::target_move::permanent_type(card_type)?);
            }
            ir::ObjectFilter::Token if !tokens_only => tokens_only = true,
            ir::ObjectFilter::Condition(condition)
                if !entered && candidate_entered_battlefield_this_turn(condition) =>
            {
                entered = true;
            }
            _ => return None,
        }
    }
    if !entered {
        return None;
    }
    Some(crate::TargetSpecPredicate::PermanentEnteredThisTurn {
        types: vec![kind?],
        tokens_only,
    })
}

#[cfg(test)]
mod entry_history_source_tests {
    use super::*;

    fn target_condition(value: serde_json::Value) -> Box<ir::Condition> {
        let ir::ObjectFilter::Condition(condition) = serde_json::from_value(value).unwrap() else {
            panic!("event-history condition");
        };
        condition
    }

    #[test]
    fn pinned_octomancer_target_requires_this_incarnations_entry_this_turn() {
        let face: serde_json::Value =
            serde_json::from_str(include_str!("testdata/octomancer-v240-face.json")).unwrap();
        assert_eq!(face["schema_version"], 240);
        assert_eq!(
            face["identity"]["provider_id"],
            "1cf7e5a0-cc8f-4bf7-9767-2f3bcae26339"
        );
        let abilities = face["readings"][0]["card"]["abilities"].as_array().unwrap();
        let filter: ir::ObjectFilter = serde_json::from_value(
            abilities[1]["args"]["announcement"]["targets"][0]["filter"].clone(),
        )
        .unwrap();
        assert_eq!(
            entered_this_turn_target(&filter),
            Some(crate::TargetSpecPredicate::PermanentEnteredThisTurn {
                types: vec![PermanentType::Creature],
                tokens_only: true,
            })
        );
        let ir::ObjectFilter::AllOf(mut terms) = filter else {
            panic!("target conjunction")
        };
        terms.push(ir::ObjectFilter::Token);
        assert!(entered_this_turn_target(&ir::ObjectFilter::AllOf(terms)).is_none());
        let condition = &abilities[1]["args"]["announcement"]["targets"][0]["filter"]["args"][1];
        assert!(candidate_entered_battlefield_this_turn(&target_condition(
            condition.clone()
        )));
        let mut other = condition.clone();
        other["args"]["args"]["left"]["args"]["window"] = "ThisCombat".into();
        assert!(!candidate_entered_battlefield_this_turn(&target_condition(
            other
        )));
        let mut other = condition.clone();
        other["args"]["args"]["left"]["args"]["event"]["ZoneChange"]["objects"]["args"]["kind"] =
            "Source".into();
        assert!(!candidate_entered_battlefield_this_turn(&target_condition(
            other
        )));
        let mut other = condition.clone();
        other["args"]["args"]["test"]["args"]["value"]["args"] = 2.into();
        assert!(!candidate_entered_battlefield_this_turn(&target_condition(
            other
        )));
    }
}
