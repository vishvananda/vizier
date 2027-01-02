//! What every place that asks a condition shares: the other printed spellings
//! of a condition, the read of a part of the turn, and the engine gap that a
//! refusal names.
//!
//! An equivalence is between `Condition` nodes, so the owner of each operand
//! still lowers it. Each rewrite makes a number of nodes that does not depend
//! on the game.

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, ObjectQuality,
    Operation, PlayerFact, QueryKind, Register, SharedQuality, SharedWith, TurnWindow, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability, same_ir};
use super::player_facts;

/// A test of an object that is one or more tests of its own: a choice that
/// holds a nested condition, and the X of the source's cast (rule 107.3m).
fn of_object(object: &ir::ObjectRef, filter: &ir::ObjectFilter) -> Option<ir::Condition> {
    if let ir::ObjectFilter::AnyOf(parts) = filter
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::Condition(_)))
    {
        return Some(ir::Condition::AnyOf(
            parts
                .iter()
                .map(|filter| ir::Condition::ObjectMatches {
                    object: object.clone(),
                    filter: filter.clone(),
                })
                .collect(),
        ));
    }
    if let ir::ObjectFilter::AttachedCount {
        attachments,
        comparison,
        value,
    } = filter
        && matches!(object, ir::ObjectRef::Source)
    {
        return Some(attachment_count(attachments, comparison.clone(), value));
    }
    if let ir::ObjectFilter::Property {
        property: ir::Property::SpellX,
        test,
    } = filter
        && matches!(object, ir::ObjectRef::Source)
    {
        return Some(ir::Condition::Compare {
            left: ir::Expr::CastX(object.clone()),
            test: test.clone(),
        });
    }
    // "If there are cards exiled with this": the source's record holds a card
    // that is still in exile (rule 607.2a). A higher number also prints as
    // "have been exiled with this", which counts cards that left exile, and
    // no record keeps that number.
    if let ir::ObjectFilter::Property {
        property: ir::Property::ExiledCount,
        test:
            test @ ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = filter
        && matches!(object, ir::ObjectRef::Source)
    {
        return Some(ir::Condition::Compare {
            left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source),
            })),
            test: test.clone(),
        });
    }
    of_granting_counters(object, filter)
}

/// "Then if it has no task counters on it": the counters of the object that
/// granted the ability.
fn of_granting_counters(
    object: &ir::ObjectRef,
    filter: &ir::ObjectFilter,
) -> Option<ir::Condition> {
    let (
        ir::ObjectRef::GrantingObject,
        ir::ObjectFilter::Counters {
            kind,
            comparison,
            value,
        },
    ) = (object, filter)
    else {
        return None;
    };
    Some(ir::Condition::Compare {
        left: ir::Expr::CountCounters {
            recipients: Box::new(ir::Recipients::Objects(ir::ObjectSet::One(object.clone()))),
            kind: kind.clone(),
            information: ir::Information::CurrentOrLastKnown,
        },
        test: ir::NumberTest::Compare {
            comparison: comparison.clone(),
            value: value.clone(),
        },
    })
}

/// "If a card is put into exile this way": the new object of the earlier
/// move is in that zone.
pub(super) fn arrived_in(condition: &ir::Condition) -> Option<ir::Condition> {
    let ir::Condition::ObjectMatches {
        object:
            ir::ObjectRef::Result {
                result,
                phase: ir::ObjectPhase::After,
                index: 0,
            },
        filter: ir::ObjectFilter::InZone(ir::ZoneScope::Shared(zone)),
    } = condition
    else {
        return None;
    };
    Some(ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::InZone {
            objects: Box::new(ir::ObjectSet::Transition {
                result: result.clone(),
                phase: ir::ObjectPhase::After,
            }),
            zone: zone.clone(),
        })),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    })
}

/// The number of permanents of this kind that are attached to the source.
fn attachment_count(
    attachments: &ir::ObjectFilter,
    comparison: ir::Comparison,
    value: &ir::Expr,
) -> ir::Condition {
    let source = ir::ObjectFilter::SameObject(ir::ObjectRef::Source);
    ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::AllOf(vec![
                attachments.clone(),
                ir::ObjectFilter::AttachedTo(Box::new(source)),
            ]),
        })),
        test: ir::NumberTest::Compare {
            comparison,
            value: value.clone(),
        },
    }
}

/// The same condition in the form whose owner reads it, for every place.
pub(super) fn normalized(condition: &ir::Condition) -> Option<ir::Condition> {
    if let ir::Condition::MostCommonColor {
        color,
        objects,
        tied,
    } = condition
    {
        return most_common_color(color, objects, *tied);
    }
    if let ir::Condition::PlayerDid {
        player,
        event,
        window,
    } = condition
    {
        return happened(player, event, window);
    }
    if let ir::Condition::ObjectMatches { object, filter } = condition {
        return of_object(object, filter);
    }
    if let Some(test) = super::counters_put::of_source(condition) {
        return Some(test);
    }
    // "Your first, second or third turn": one comparison for each number.
    if let ir::Condition::Compare {
        left,
        test: ir::NumberTest::AnyOf(tests),
    } = condition
        && !tests.is_empty()
        && tests.len() < vizier_rules::MAXIMUM_OPERATION_DEPTH
        && tests
            .iter()
            .all(|test| matches!(test, ir::NumberTest::Compare { .. }))
    {
        return Some(ir::Condition::AnyOf(
            tests
                .iter()
                .map(|test| ir::Condition::Compare {
                    left: left.clone(),
                    test: test.clone(),
                })
                .gather(),
        ));
    }
    // "Two cards that share a color were milled", "as long as they all share
    // a color": some color has that many of the objects, so five counts
    // answer it (rule 105.2). A colorless object shares no color.
    if let ir::Condition::SubsetMeets {
        objects,
        comparison: ir::Comparison::Equal | ir::Comparison::GreaterOrEqual,
        amount,
        constraints,
    } = condition
        && (matches!(amount, ir::Expr::Constant(count) if *count >= 2)
            || counts_all(amount, objects))
        && let [ir::SelectionConstraint::CommonProperty(ir::DistinctProperty::Colors)] =
            constraints.as_slice()
    {
        return Some(shared_color(objects, amount));
    }
    // "Cards with at least six different mana values": some that many of them
    // differ pairwise when the set has that many values.
    if let ir::Condition::SubsetMeets {
        objects,
        comparison: ir::Comparison::Equal | ir::Comparison::GreaterOrEqual,
        amount,
        constraints,
    } = condition
        && matches!(
            constraints.as_slice(),
            [ir::SelectionConstraint::DifferentProperty(
                ir::Property::ManaValue
            )]
        )
    {
        return Some(ir::Condition::Compare {
            left: ir::Expr::CountDistinct {
                objects: Box::new(objects.clone()),
                property: ir::DistinctProperty::ManaValues,
            },
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: amount.clone(),
            },
        });
    }
    if let ir::Condition::ExistsPlayer {
        players,
        binding,
        condition,
    } = condition
    {
        return some_player(players, binding.0, condition)
            .or_else(|| one_set_of_a_union(players, binding, condition));
    }
    // Only a set that the player count reads is a count of one player.
    if let ir::Condition::PlayerIn { player, players } = condition
        && matches!(
            players,
            ir::PlayerSet::One(_) | ir::PlayerSet::OpponentsOf(_)
        )
    {
        return Some(named_in(player, players));
    }
    // "In their upkeep": that player's turn, during an upkeep (rule 503.1).
    if let ir::Condition::PlayerState {
        player,
        state: ir::PlayerState::InTheirUpkeep,
    } = condition
    {
        let upkeep = ir::Condition::Window(ir::TurnWindow::Upkeep);
        return Some(if matches!(player, ir::PlayerRef::Active) {
            upkeep
        } else {
            ir::Condition::AllOf(vec![ir::Condition::PlayerIsActive(player.clone()), upkeep])
        });
    }
    None
}

/// "You or a player you're attacking has it": some player of a union passes
/// when some player of one of its sets does.
fn one_set_of_a_union(
    players: &ir::PlayerSet,
    binding: &ir::LoopBinding,
    condition: &ir::Condition,
) -> Option<ir::Condition> {
    let ir::PlayerSet::Union(sets) = players else {
        return None;
    };
    Some(ir::Condition::AnyOf(
        sets.iter()
            .map(|set| ir::Condition::ExistsPlayer {
                players: set.clone(),
                binding: binding.clone(),
                condition: Box::new(condition.clone()),
            })
            .gather(),
    ))
}

/// "An opponent cast a blue spell": some member of a set did it exactly when
/// the set as one did it. Some member is the active player when the set has
/// the active player in it.
fn some_player(
    players: &ir::PlayerSet,
    bound: u32,
    inner: &ir::Condition,
) -> Option<ir::Condition> {
    let names_bound =
        |found: &ir::PlayerRef| matches!(found, ir::PlayerRef::Bound(id) if id.0 == bound);
    if let ir::Condition::PlayerIsActive(player) = inner
        && names_bound(player)
        && matches!(
            players,
            ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
                | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
    {
        return Some(named_in(&ir::PlayerRef::Active, players));
    }
    // At least one spell of one member is at least one spell of the set.
    if let ir::Condition::Compare { left, test } = inner
        && let ir::Expr::EventHistory {
            event,
            measure: ir::HistoryMeasure::Occurrences,
            window,
        } = left
        && let ir::EventSpec::Spell {
            event,
            players: ir::PlayerSet::One(caster),
            spells,
        } = event.as_ref()
        && names_bound(caster)
        && matches!(
            test,
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            }
        )
    {
        return Some(ir::Condition::Compare {
            left: ir::Expr::EventHistory {
                event: Box::new(ir::EventSpec::Spell {
                    event: event.clone(),
                    players: players.clone(),
                    spells: spells.clone(),
                }),
                measure: ir::HistoryMeasure::Occurrences,
                window: window.clone(),
            },
            test: test.clone(),
        });
    }
    None
}

/// Whether the number is the count of the whole set.
fn counts_all(amount: &ir::Expr, objects: &ir::ObjectSet) -> bool {
    let ir::Expr::CountObjects(counted) = amount else {
        return false;
    };
    matches!(
        (serde_json::to_value(counted), serde_json::to_value(objects)),
        (Ok(counted), Ok(objects)) if counted == objects
    )
}

const COLORS: [ir::ManaColor; 5] = [
    ir::ManaColor::White,
    ir::ManaColor::Blue,
    ir::ManaColor::Black,
    ir::ManaColor::Red,
    ir::ManaColor::Green,
];

fn count_of_color(
    objects: &ir::ObjectSet,
    color: ir::ManaColor,
    comparison: ir::Comparison,
    value: ir::Expr,
) -> ir::Condition {
    ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Matching {
            objects: Box::new(objects.clone()),
            filter: ir::ObjectFilter::Color(color),
        })),
        test: ir::NumberTest::Compare { comparison, value },
    }
}

/// Some color is on at least this many objects of the set.
fn shared_color(objects: &ir::ObjectSet, count: &ir::Expr) -> ir::Condition {
    ir::Condition::AnyOf(
        COLORS
            .into_iter()
            .map(|color| {
                count_of_color(
                    objects,
                    color,
                    ir::Comparison::GreaterOrEqual,
                    count.clone(),
                )
            })
            .gather(),
    )
}

fn named_in(player: &ir::PlayerRef, players: &ir::PlayerSet) -> ir::Condition {
    ir::Condition::Compare {
        left: ir::Expr::CountPlayers(ir::PlayerSet::Intersection(vec![
            ir::PlayerSet::One(player.clone()),
            players.clone(),
        ])),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    }
}

/// "An opponent was dealt ..." asked about one player's act: the history has
/// at least one such event. Only an act that an event states is rewritten.
fn happened(
    player: &ir::PlayerRef,
    history: &ir::PlayerHistory,
    window: &ir::ObjectWindow,
) -> Option<ir::Condition> {
    let window = match window {
        ir::ObjectWindow::ThisTurn => ir::HistoryWindow::ThisTurn,
        ir::ObjectWindow::ThisCombat => ir::HistoryWindow::ThisCombat,
        ir::ObjectWindow::ThisGame => ir::HistoryWindow::ThisGame,
        ir::ObjectWindow::LastTurnOf(_)
        | ir::ObjectWindow::SinceLastUpkeepOf(_)
        | ir::ObjectWindow::SinceLastTurnOf(_)
        | ir::ObjectWindow::LastCombatOf(_)
        | ir::ObjectWindow::TurnOf(_) => return None,
    };
    let players = ir::PlayerSet::One(player.clone());
    let yours = |filter: &ir::ObjectFilter| {
        let controlled = ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player.clone()));
        if matches!(filter, ir::ObjectFilter::Any) {
            controlled
        } else {
            ir::ObjectFilter::AllOf(vec![filter.clone(), controlled])
        }
    };
    let event = match history {
        ir::PlayerHistory::CastSpell(spells) => ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players,
            spells: spells.as_ref().clone(),
        },
        ir::PlayerHistory::PermanentEntered(objects) => ir::EventSpec::ZoneChange {
            from: None,
            to: ir::EventZone::Battlefield,
            objects: yours(objects),
        },
        ir::PlayerHistory::AttackedWith(objects) => {
            if matches!(objects.as_ref(), ir::ObjectFilter::Any) {
                ir::EventSpec::Player {
                    event: ir::PlayerEvent::Attacks,
                    players,
                    objects: None,
                }
            } else {
                ir::EventSpec::Object {
                    event: ir::ObjectEvent::Attacks,
                    objects: yours(objects),
                }
            }
        }
        ir::PlayerHistory::Cycled(comparison, amount, cards)
            if matches!(cards.as_ref(), ir::ObjectFilter::Any) =>
        {
            return Some(ir::Condition::Compare {
                left: ir::Expr::EventHistory {
                    event: Box::new(ir::EventSpec::Discard {
                        players,
                        cards: ir::ObjectFilter::Any,
                        source_only: false,
                        kind: ir::DiscardKind::Cycling,
                        grouping: ir::DiscardGrouping::Card,
                    }),
                    window,
                    measure: ir::HistoryMeasure::Occurrences,
                },
                test: ir::NumberTest::Compare {
                    comparison: comparison.clone(),
                    value: amount.clone(),
                },
            });
        }
        ir::PlayerHistory::AttackedWithTotalPower(..)
        | ir::PlayerHistory::AttackedBy(_)
        | ir::PlayerHistory::AttackedPlayer(_)
        | ir::PlayerHistory::AttackedDefender(_)
        | ir::PlayerHistory::PlayedLandNotFromHand
        | ir::PlayerHistory::PlayedFromExile(_)
        | ir::PlayerHistory::ActivatedGraveyardAbility
        | ir::PlayerHistory::ActivatedExhaust
        | ir::PlayerHistory::WasDealtCombatDamage
        | ir::PlayerHistory::PaidOrLostEnergy(..)
        | ir::PlayerHistory::Cycled(..)
        | ir::PlayerHistory::RolledDie(..)
        | ir::PlayerHistory::WasMonarch
        | ir::PlayerHistory::BentAllFour
        | ir::PlayerHistory::VotedFor(_) => return None,
    };
    Some(ir::Condition::Compare {
        left: ir::Expr::EventHistory {
            event: Box::new(event),
            window,
            measure: ir::HistoryMeasure::Occurrences,
        },
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    })
}

/// "Red is the most common color among all permanents or is tied for most
/// common": there is a red one, and no other color has more. Five counts.
fn most_common_color(
    color: &ir::Operand,
    objects: &ir::ObjectSet,
    tied: bool,
) -> Option<ir::Condition> {
    let ir::Operand::Vocabulary { family, form } = color else {
        return None;
    };
    if family != "Color" {
        return None;
    }
    let ir::ObjectSet::Zone {
        scope,
        kind,
        filter,
    } = objects
    else {
        return None;
    };
    let colors = [
        ("White", ir::ManaColor::White),
        ("Blue", ir::ManaColor::Blue),
        ("Black", ir::ManaColor::Black),
        ("Red", ir::ManaColor::Red),
        ("Green", ir::ManaColor::Green),
    ];
    let named = colors.iter().position(|(name, _)| name == form)?;
    let count = |color: &ir::ManaColor| {
        let color = ir::ObjectFilter::Color(color.clone());
        ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
            scope: scope.clone(),
            kind: kind.clone(),
            filter: if matches!(filter, ir::ObjectFilter::Any) {
                color
            } else {
                ir::ObjectFilter::AllOf(vec![filter.clone(), color])
            },
        }))
    };
    let compare = |comparison, value| ir::Condition::Compare {
        left: count(&colors[named].1),
        test: ir::NumberTest::Compare { comparison, value },
    };
    let mut parts = vec![compare(ir::Comparison::Greater, ir::Expr::Constant(0))];
    for (position, (_, other)) in colors.iter().enumerate() {
        if position != named {
            let comparison = if tied {
                ir::Comparison::GreaterOrEqual
            } else {
                ir::Comparison::Greater
            };
            parts.push(compare(comparison, count(other)));
        }
    }
    Some(ir::Condition::AllOf(parts))
}

/// The engine's name of a printed part of the turn. `None` is a part that the
/// engine cannot yet name exactly.
pub(super) fn turn_window(window: ir::TurnWindow) -> Option<TurnWindow> {
    use ir::TurnWindow as Printed;
    Some(match window {
        Printed::BeforeAttackersDeclared => TurnWindow::BeforeAttackersDeclared,
        Printed::Combat => TurnWindow::Combat,
        Printed::Upkeep => TurnWindow::Upkeep,
        Printed::EndStep => TurnWindow::EndStep,
        Printed::BeforeCombatDamage => TurnWindow::BeforeCombatDamage,
        Printed::DeclareAttackers => TurnWindow::DeclareAttackersStep,
        Printed::DeclareBlockers => TurnWindow::DeclareBlockersStep,
        Printed::BeforeBlockersDeclared => TurnWindow::BeforeBlockersDeclared,
        Printed::AfterBlockersDeclared => TurnWindow::AfterBlockersDeclared,
        Printed::MainPhase => TurnWindow::MainPhase,
        Printed::BeforeCombat => TurnWindow::BeforeCombat,
        Printed::AfterCombat => TurnWindow::AfterCombat,
        Printed::EndOfCombatStep => TurnWindow::EndOfCombatStep,
        Printed::AfterUpkeep => TurnWindow::AfterUpkeep,
        Printed::DrawStep => TurnWindow::DrawStep,
        Printed::FirstCombat
        | Printed::BeforeEndOfCombatStep
        | Printed::BeforeEndStep
        | Printed::BeforeFirstCombat
        | Printed::UntapStep
        | Printed::FirstEndStep
        | Printed::ExtraTurn => return None,
    })
}

/// The reads of the game that need no operand lowering, for every place.
pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    if let ir::Condition::Window(part) = condition {
        return player_facts::first_of_turn(scope, *part)
            .or_else(|| window(scope, *part))
            .map(Ok);
    }
    if let ir::Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
        && let Some(holds) = attacked_player(lowering, scope, left)
    {
        return Some(holds);
    }
    if matches!(
        condition,
        ir::Condition::Outcome(ir::PriorOutcome::GuessedWrong)
    ) {
        return super::guess::wrong(scope).map(Ok);
    }
    // The outcome belongs to the particular clash that caused this trigger.
    if matches!(
        condition,
        ir::Condition::Outcome(ir::PriorOutcome::WonClash)
    ) && let Some(clash) = &mut scope.clash_outcome
    {
        let amount = *clash
            .amount
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Int));
        let won = scope.emitter.constant(1);
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out,
            comparison: IntegerComparison::Equal,
            left: amount,
            right: won,
        });
        return Some(Ok(out));
    }
    // "Until no one pays life" reads the payers of this pass.
    if matches!(
        condition,
        ir::Condition::Outcome(ir::PriorOutcome::NoLifePaid)
    ) && let Some(tag) = scope.paid_this_pass
    {
        return Some(Ok(nobody(scope, tag)));
    }
    if let Some(acted) = player_facts::tallied_act(lowering, scope, condition) {
        return Some(acted);
    }
    if let Some(flipped) = super::coin_receipt::condition(lowering, scope, condition) {
        return Some(flipped);
    }
    if let Some(took) = super::participation::condition(lowering, scope, condition) {
        return Some(took);
    }
    if let Some(voted) = super::voting::condition(lowering, scope, condition) {
        return Some(voted);
    }
    if let ir::Condition::IsPrime(value) = condition {
        return Some(super::values::number_functions::is_prime(
            lowering, scope, value,
        ));
    }
    if let ir::Condition::GraveyardDirectlyAbove {
        card,
        player,
        above,
    } = condition
    {
        return Some(super::graveyard_neighbor::directly_above(
            lowering, scope, condition, card, player, above,
        ));
    }
    if matches!(condition, ir::Condition::ItsNight) {
        return Some(player_facts::night(lowering, scope, condition));
    }
    if let ir::Condition::PlayerAttacks { attacker, defender } = condition {
        return Some(attacks(lowering, scope, attacker, defender));
    }
    if let ir::Condition::ChosenWord(word) = condition {
        return Some(chosen_word(lowering, scope, condition, word));
    }
    // "Two cards that share a card type": some card of the set shares a value
    // with another one (rules 201.2a and 205.2a).
    if let ir::Condition::SubsetMeets {
        objects,
        comparison: ir::Comparison::Equal | ir::Comparison::GreaterOrEqual,
        amount: ir::Expr::Constant(2),
        constraints,
    } = condition
        && let [ir::SelectionConstraint::CommonProperty(property)] = constraints.as_slice()
        && let Some(quality) = pair_quality(property)
    {
        return Some(shared_pair(lowering, scope, objects, quality));
    }
    // "Two cards that share all their card types", "unless either one is a
    // color the other isn't": the largest group of the set with exactly the
    // same card types or colors has that many (rules 105.2 and 205.2).
    if let ir::Condition::SubsetMeets {
        objects,
        comparison: ir::Comparison::Equal | ir::Comparison::GreaterOrEqual,
        amount,
        constraints,
    } = condition
        && let [ir::SelectionConstraint::AllSameProperty(property)] = constraints.as_slice()
        && let Some(quality) = whole_quality(property)
    {
        let ir::ObjectSet::Targets(slot) = objects else {
            return Some(same_quality(lowering, scope, objects, amount, quality));
        };
        // Rule 608.2b: a target that is illegal now is still read, so the
        // test is of the two targets themselves and not of a count.
        if counts_all(amount, objects)
            && let Some(both) = super::fixed_group::both_objects(scope, slot.0)
        {
            return Some(same_of_two(lowering, scope, both, quality));
        }
        let gap = NodeCapability::Engine("a test of the targets other than of two");
        return Some(Err(lowering.refuse("Condition", condition, gap)));
    }
    if let Some(holds) = protected_by_opponent(lowering, scope, condition) {
        return Some(holds);
    }
    if let ir::Condition::Searched(result) = condition {
        return searched_this_way(scope, result.0).map(Ok);
    }
    None
}

/// "If you search your library this way": the searcher's answer where the
/// search asks for one. Else the controller's search, which the block of the
/// program holds, made when no rule stops it (rules 101.2 and 701.23a).
fn searched_this_way(scope: &mut Scope, result: u32) -> Option<Register> {
    let included = super::card_sets::library_receipt(scope, result);
    if let Some(super::card_sets::ThroughLibrary::Asked(asked)) = included {
        return Some(asked);
    }
    // The block of a search takes its selection with it.
    let (found, _) = scope.selections.get(&result).copied()?;
    if !super::card_sets::found_by_controller(scope, found)
        || included.is_none() && super::card_sets::searched_result(scope) != Some(result)
    {
        return None;
    }
    Some(may_search(scope))
}

/// The search that the searcher said yes to, and the branch that it allows.
/// The program has no conjunction, so a rule that stops the search is a
/// second test inside the answer (rules 101.2 and 701.23a). `None` is another
/// condition, and a search that asks nothing.
pub(super) fn if_searched(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered<()>> {
    let ir::Condition::Searched(result) = condition else {
        return None;
    };
    let Some(super::card_sets::ThroughLibrary::Asked(asked)) =
        super::card_sets::library_receipt(scope, result.0)
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() {
        return None;
    }
    scope.emitter.open_block();
    let made = may_search(scope);
    let then = super::flow::branch(lowering, scope, "then", then).map(|operations| {
        scope.emitter.push(super::flow::conditional(
            made,
            false,
            operations,
            Vec::new(),
        ));
    });
    let operations = scope.emitter.close_block();
    scope.emitter.push(super::flow::conditional(
        asked,
        false,
        operations,
        Vec::new(),
    ));
    Some(then)
}

/// Whether no rule stops the controller's search of a library now.
fn may_search(scope: &mut Scope) -> Register {
    let player = scope.controller();
    let tag = scope
        .emitter
        .constant(i64::from(PlayerFact::MaySearchLibraries.tag()));
    let may = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: may,
        kind: QueryKind::PlayerFact,
        inputs: vec![player, tag],
    });
    let one = scope.emitter.constant(1);
    let made = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: made,
        left: may,
        right: one,
        comparison: IntegerComparison::GreaterThanOrEqual,
    });
    made
}

/// "If an opponent protects it": some opponent is the protector of the one
/// battle (rule 310.9).
fn protected_by_opponent(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::ExistsPlayer {
        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        binding,
        condition,
    } = condition
    else {
        return None;
    };
    let ir::Condition::ObjectMatches {
        object,
        filter: ir::ObjectFilter::ProtectedBy(protector),
    } = condition.as_ref()
    else {
        return None;
    };
    if !matches!(protector, ir::PlayerSet::One(ir::PlayerRef::Bound(id)) if id.0 == binding.0) {
        return None;
    }
    Some(
        super::object_refs::lower_object(lowering, scope, object).map(|battle| {
            let battle = super::object_refs::object_of(scope, battle);
            let player = scope.controller();
            let out = scope.emitter.register(ValueType::Bool);
            scope.emitter.require(Capability::StateQuery);
            scope.emitter.push(Operation::Query {
                out,
                kind: QueryKind::ProtectedByOpponent,
                inputs: vec![battle, player],
            });
            out
        }),
    )
}

/// The quality that a pair of a set can share. A shared color is a count of
/// each color.
fn pair_quality(property: &ir::DistinctProperty) -> Option<ObjectQuality> {
    match property {
        ir::DistinctProperty::CardTypes => Some(ObjectQuality::CardType),
        ir::DistinctProperty::Names => Some(ObjectQuality::Name),
        ir::DistinctProperty::Powers
        | ir::DistinctProperty::CreatureTypes
        | ir::DistinctProperty::Colors
        | ir::DistinctProperty::BasicLandTypes
        | ir::DistinctProperty::LandTypes
        | ir::DistinctProperty::Owners
        | ir::DistinctProperty::Controllers
        | ir::DistinctProperty::Toughness
        | ir::DistinctProperty::ManaValues
        | ir::DistinctProperty::PlaneswalkerTypes
        | ir::DistinctProperty::CounterTypes
        | ir::DistinctProperty::PermanentTypes
        | ir::DistinctProperty::ManaCosts
        | ir::DistinctProperty::ColorPairs
        | ir::DistinctProperty::UnlockedDoorNames => None,
    }
}

/// The quality whose whole value two objects can have in common.
fn whole_quality(property: &ir::DistinctProperty) -> Option<ObjectQuality> {
    match property {
        ir::DistinctProperty::CardTypes => Some(ObjectQuality::CardTypeSet),
        ir::DistinctProperty::Colors => Some(ObjectQuality::ColorSet),
        ir::DistinctProperty::Names
        | ir::DistinctProperty::Powers
        | ir::DistinctProperty::CreatureTypes
        | ir::DistinctProperty::BasicLandTypes
        | ir::DistinctProperty::LandTypes
        | ir::DistinctProperty::Owners
        | ir::DistinctProperty::Controllers
        | ir::DistinctProperty::Toughness
        | ir::DistinctProperty::ManaValues
        | ir::DistinctProperty::PlaneswalkerTypes
        | ir::DistinctProperty::CounterTypes
        | ir::DistinctProperty::PermanentTypes
        | ir::DistinctProperty::ManaCosts
        | ir::DistinctProperty::ColorPairs
        | ir::DistinctProperty::UnlockedDoorNames => None,
    }
}

/// Whether the two targets have the same value of the quality, each as it is
/// or as it last was (rule 608.2h).
fn same_of_two(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (first, second): (Register, Register),
    quality: ObjectQuality,
) -> Lowered<Register> {
    let predicate = ObjectPredicate::Shares {
        quality: SharedQuality::Of(quality),
        with: SharedWith::Object,
        input: 0,
    };
    super::flow::object_matches(
        lowering,
        scope,
        second,
        predicate,
        vec![super::filter::Input::Register(first)],
    )
}

/// Whether this many objects of the set have the same value of the quality.
fn same_quality(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    amount: &ir::Expr,
    quality: ObjectQuality,
) -> Lowered<Register> {
    let largest = super::aggregate::quality_reduction(
        lowering,
        scope,
        objects,
        quality,
        vizier_rules::ObjectReduction::LargestGroup,
    )?;
    let needed = lowering.field("amount", |lowering| {
        super::values::lower_int(lowering, scope, amount)
    })?;
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        comparison: IntegerComparison::GreaterThanOrEqual,
        left: largest,
        right: needed,
    });
    Ok(out)
}

/// Whether some object of the set shares the quality with another object of
/// it. The set is read once and each object once.
fn shared_pair(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    quality: ObjectQuality,
) -> Lowered<Register> {
    let set = lowering.field("objects", |lowering| {
        super::objects::counted_set(lowering, scope, objects)
    })?;
    let shared = super::objects::select_matching(
        lowering,
        scope,
        set,
        MAXIMUM_BOUNDED_ITEMS,
        super::filter::Filter {
            predicate: Some(ObjectPredicate::Shares {
                quality: SharedQuality::Of(quality),
                with: SharedWith::AnotherOf,
                input: 0,
            }),
            inputs: vec![super::filter::Input::Register(set)],
            zone: None,
        },
    )?;
    let count = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: count,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![shared],
    });
    let none = scope.emitter.constant(0);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        comparison: IntegerComparison::GreaterThan,
        left: count,
        right: none,
    });
    Ok(out)
}

/// Whether the set of players in the capture is empty.
pub(super) fn nobody(scope: &mut Scope, tag: u16) -> Register {
    let payers = super::receipt::load(scope, tag, ValueType::PlayerSet);
    let count = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: count,
        kind: QueryKind::PlayerSetSize,
        inputs: vec![payers],
    });
    let none = scope.emitter.constant(0);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        comparison: IntegerComparison::Equal,
        left: count,
        right: none,
    });
    out
}

/// "If the chosen word is this one": an anchor word of the source's own entry
/// choice (rule 607.2d). The face must offer the word.
fn chosen_word(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    word: &str,
) -> Lowered<Register> {
    let offered = match lowering.single_entry_value() {
        Some(crate::EntryValueKind::AnchorWords { first, second }) => [first, second]
            .into_iter()
            .find(|anchor| anchor.printed() == word),
        Some(
            crate::EntryValueKind::Opponent
            | crate::EntryValueKind::LookedAtOpponent
            | crate::EntryValueKind::Player
            | crate::EntryValueKind::Color
            | crate::EntryValueKind::BasicLandType
            | crate::EntryValueKind::CreatureType
            | crate::EntryValueKind::CardType
            | crate::EntryValueKind::ColorExceptWhite
            | crate::EntryValueKind::ColorExceptBlue
            | crate::EntryValueKind::ColorExceptBlack
            | crate::EntryValueKind::ColorExceptRed
            | crate::EntryValueKind::ColorExceptGreen
            | crate::EntryValueKind::Listed(_)
            | crate::EntryValueKind::CardName(_)
            | crate::EntryValueKind::ControllingOpponent
            | crate::EntryValueKind::Parity
            | crate::EntryValueKind::OtherCreature,
        )
        | None => None,
    };
    let Some(anchor) = offered else {
        return Err(lowering.refuse("Condition", condition, gap(condition)));
    };
    let Some(source) = scope.source_object() else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("the source as an object in this frame"),
        ));
    };
    let tag = scope.emitter.constant(i64::from(anchor.tag()));
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::ChosenAnchorWord,
        inputs: vec![source, tag],
    });
    Ok(out)
}

/// "This player is attacking that one": a creature of the first attacks the
/// second now.
fn attacks(
    lowering: &mut Lowering,
    scope: &mut Scope,
    attacker: &ir::PlayerRef,
    defender: &ir::PlayerRef,
) -> Lowered<Register> {
    let attacker = lowering.field("attacker", |lowering| {
        super::players::lower_player(lowering, scope, attacker)
    });
    let defender = lowering.field("defender", |lowering| {
        super::players::lower_player(lowering, scope, defender)
    });
    let inputs = vec![attacker?, defender?];
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::PlayerAttacksPlayer,
        inputs,
    });
    Ok(out)
}

/// Whether the game is in a part of the turn now, whoever's turn it is.
fn window(scope: &mut Scope, window: ir::TurnWindow) -> Option<Register> {
    let window = turn_window(window)?;
    let player = scope.controller();
    let tag = scope.emitter.constant(i64::from(window.tag()));
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::TurnWindow,
        inputs: vec![player, tag],
    });
    Some(out)
}

/// What the engine lacks for a condition that no owner read. A place that
/// refuses such a condition names this.
pub(super) fn gap(condition: &ir::Condition) -> NodeCapability {
    use NodeCapability::{Binding, Engine, Slot};
    match condition {
        ir::Condition::Primitive { .. } => Engine("no read of a primitive condition"),
        ir::Condition::Searched(_) => Engine("no receipt of a search"),
        ir::Condition::TargetsMatch { .. } => Engine("a target condition reads only a permanent"),
        ir::Condition::WasCastFrom { .. } => Engine("no read of the zone a spell was cast from"),
        ir::Condition::ExistsPlayer { .. } => {
            Engine("no test of some player in a resolving instruction")
        }
        ir::Condition::PaymentChosen(_) => Engine("record of this payment"),
        ir::Condition::PlayerIsActive(_) => Slot("active player"),
        ir::Condition::AllOf(_) | ir::Condition::AnyOf(_) => {
            Engine("condition that combines tests of different moments")
        }
        ir::Condition::Not(_) => Slot("negated condition"),
        ir::Condition::ObjectMatches { object, .. } => object_gap(object),
        ir::Condition::Compare { .. } => Slot("comparison"),
        ir::Condition::CoinFlip { .. } | ir::Condition::CoinCameUp { .. } => {
            Engine("no flip receipt in this program")
        }
        ir::Condition::PhysicalFlip { .. } => Engine("no action at the physical table"),
        ir::Condition::PlayerTook { .. } => {
            Engine("no receipt of what one player's visit did here")
        }
        ir::Condition::Window(_) => Engine("no count of the combats or steps of a turn"),
        ir::Condition::PlayerState { state, .. } => player_state_gap(*state),
        ir::Condition::ChosenWord(_) => Engine("no entry choice of an anchor word"),
        ir::Condition::GiftPromised(_) => Engine("no read of the promised gift here"),
        ir::Condition::MostVotes { .. }
        | ir::Condition::Voted(_)
        | ir::Condition::AllVotedFor(_) => Engine("no vote in this program"),
        ir::Condition::VotedAs { .. } => Binding("comparison of a voter in this completed vote"),
        ir::Condition::VotedFor { .. } => Engine("no receipt of each player's vote"),
        ir::Condition::ItsNeitherDayNorNight => Engine("no read of an undecided day"),
        ir::Condition::ItsNight => Slot("day or night"),
        ir::Condition::SameTeam { .. } => Engine("no teams"),
        ir::Condition::PlayerAttacks { .. } => Engine("no read of whom a player attacks"),
        ir::Condition::SubsetMeets { .. } => Engine("no search for a subset within limits"),
        ir::Condition::PlayerDid { .. } => Engine("no record of this act of a player"),
        ir::Condition::ValueChosen(_) => Engine("record of the value that was chosen"),
        ir::Condition::Outcome(outcome) => outcome_gap(outcome),
        ir::Condition::MostCommonColor { .. } => Slot("most common color"),
        ir::Condition::GraveyardPosition { .. } => {
            Engine("no count of the cards above another card of a graveyard")
        }
        ir::Condition::GraveyardDirectlyAbove { .. } => {
            Engine("no read that tells a card directly above from one anywhere above")
        }
        ir::Condition::AsCast { .. } => Engine("no record of what was shown as a spell was cast"),
        ir::Condition::PlayerIn { .. } => Engine("test that a player is in a set"),
        ir::Condition::ValueChosenIs(_) => Binding("chosen player"),
        ir::Condition::ChoseExtreme { .. } | ir::Condition::HadExtreme { .. } => {
            Engine("no record of an extreme choice")
        }
        ir::Condition::TargetCount { .. } => Engine("no count of the targets that pass a test"),
        ir::Condition::ChoseNth { .. } => Binding("ordinal choice receipt"),
        ir::Condition::IsPrime(_) => Slot("primality of a number"),
        ir::Condition::WonSubgame { .. } | ir::Condition::PlayedSubgame(_) => {
            Binding("subgame receipt")
        }
        ir::Condition::CompletedDungeon { .. } => Engine("no record of completed dungeon names"),
        ir::Condition::NotedForDraft { .. } => Engine("no draft notes"),
        ir::Condition::FirstDrawInOwnDrawStep(_) => {
            Engine("no record of the first draw of a draw step")
        }
        ir::Condition::RingBearerChosen(_) => {
            Engine("no record of the creature a Ring temptation chose")
        }
        ir::Condition::MovedToOwnersLibrary { .. } => {
            Engine("record of the cards put into a library")
        }
        ir::Condition::CastPerformed(_) => Engine("record of this cast"),
        ir::Condition::LeftRavnicanGuild(_) | ir::Condition::InRavnicanGuildColor { .. } => {
            Engine("no Ravnica guild membership")
        }
        ir::Condition::EventWasSacrifice => Engine("no cause of the matched departure"),
        ir::Condition::PlayerPaymentChosen { .. } => Binding("receipt of one player's payment"),
        ir::Condition::PaymentAlternative { .. } => Binding("payment alternative receipt"),
    }
}

/// What the engine lacks for a test of an object that no owner can read.
/// Oracle IR gives "that permanent" and a permanent "destroyed this way" one
/// reference, so a destruction cannot stand for either.
fn object_gap(object: &ir::ObjectRef) -> NodeCapability {
    use NodeCapability::Engine;
    if let ir::ObjectRef::Result { phase, .. } = object {
        return Engine(match phase {
            ir::ObjectPhase::Before => {
                "no record of which object an earlier instruction destroyed or moved"
            }
            ir::ObjectPhase::After => "no read of the new object of an earlier instruction",
        });
    }
    if matches!(object, ir::ObjectRef::EventSubject) {
        return Engine("no last-known object of this event for a condition");
    }
    Engine("no read of this object test here")
}

fn player_state_gap(state: ir::PlayerState) -> NodeCapability {
    use NodeCapability::{Engine, Slot};
    match state {
        ir::PlayerState::Monarch
        | ir::PlayerState::Initiative
        | ir::PlayerState::Descended
        | ir::PlayerState::CitysBlessing
        | ir::PlayerState::CompletedDungeon
        | ir::PlayerState::FullParty
        | ir::PlayerState::InTheirUpkeep
        | ir::PlayerState::InTheirMainPhase
        | ir::PlayerState::Poisoned
        | ir::PlayerState::EnduringStory
        | ir::PlayerState::CommittedCrime
        | ir::PlayerState::BeingAttacked
        | ir::PlayerState::StartingPlayer
        | ir::PlayerState::MaxSpeed => Slot("player state"),
        ir::PlayerState::ReceivedAVote => Engine("no receipt of each player's vote"),
        ir::PlayerState::HasBoon => Engine("no boons"),
        ir::PlayerState::CouldMulligan => Engine("no record of the mulligan choice"),
        ir::PlayerState::WholePoolInDeck => Engine("no card pool"),
        ir::PlayerState::PossibleDefender => Engine("no read of the possible defenders"),
        ir::PlayerState::RolledHighest => Engine("no comparison of die rolls"),
        ir::PlayerState::ShuffledThisWay => Engine("no receipt of who shuffled"),
        ir::PlayerState::CanDraw => Engine("no read of whether a player can draw"),
        ir::PlayerState::HeadChef => Engine("no draft roles"),
    }
}

/// What the engine lacks for each outcome of an earlier event or instruction.
fn outcome_gap(outcome: &ir::PriorOutcome) -> NodeCapability {
    NodeCapability::Engine(match outcome {
        ir::PriorOutcome::CostPaid => "no receipt of an earlier optional move",
        ir::PriorOutcome::FreerunningPaid => "a freerunning fact outside the library branches",
        ir::PriorOutcome::MayhemPaid => "no cast fact outside a resolving spell",
        ir::PriorOutcome::NoLifePaid => "no receipt that no life was paid",
        ir::PriorOutcome::NoVotes => "no receipt of a vote without ballots",
        ir::PriorOutcome::NoSpellCast => "no receipt of an offer that cast nothing",
        ir::PriorOutcome::WonClash => "no result of an observed clash",
        ir::PriorOutcome::GuessedWrong => "no matching guess in this branch",
        ir::PriorOutcome::RevealedPutInHand => "no receipt of the revealed card's move",
        ir::PriorOutcome::Unearthed => "no read of an unearth return",
        ir::PriorOutcome::ArtSticker => "sticker and attraction mechanics",
        ir::PriorOutcome::TappedForAttacking => "no read of the attack declaration here",
    })
}

/// "An opponent you attacked this turn": at least one declaration of an
/// attacker of that player against that player (rule 508.6). The engine keeps
/// which players each player attacked. `None` is another history.
fn attacked_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    left: &ir::Expr,
) -> Option<Lowered<Register>> {
    let ir::Expr::EventHistory {
        event,
        measure: ir::HistoryMeasure::Occurrences,
        window,
    } = left
    else {
        return None;
    };
    let (event, batched) = if let ir::EventSpec::Batch {
        event,
        per: ir::BatchPer::Defender,
        count: None,
        including: None,
    } = event.as_ref()
    {
        (event, true)
    } else {
        (event, false)
    };
    let ir::EventSpec::Attack {
        attackers: ir::ObjectFilter::Any,
        by: Some(ir::PlayerSet::One(attacker)),
        defenders: ir::AttackDefenders::Players(ir::PlayerSet::One(defender)),
    } = event.as_ref()
    else {
        return None;
    };
    // A past turn is one of the attacker's own. The grammar states "during
    // their last turn" after "attacked" as the batch of the last turn.
    let kind = match window {
        ir::HistoryWindow::ThisTurn => QueryKind::PlayerAttackedPlayerThisTurn,
        ir::HistoryWindow::LastTurn if batched => QueryKind::PlayerAttackedPlayerLastTurn,
        ir::HistoryWindow::LastTurnOf(whose) if same_ir(whose, attacker) => {
            QueryKind::PlayerAttackedPlayerLastTurn
        }
        ir::HistoryWindow::LastTurnOf(_)
        | ir::HistoryWindow::LastTurn
        | ir::HistoryWindow::SinceLastTurnOf(_)
        | ir::HistoryWindow::ThisCombat
        | ir::HistoryWindow::ThisGame => return None,
    };
    Some(lowering.field("left", |lowering| {
        let attacker = super::players::lower_player(lowering, scope, attacker)?;
        let defender = super::players::lower_player(lowering, scope, defender)?;
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind,
            inputs: vec![attacker, defender],
        });
        Ok(out)
    }))
}

#[cfg(test)]
mod clash_outcome_tests {
    use super::*;

    #[test]
    fn clash_outcome_compares_the_captured_integer_to_one() {
        let condition = ir::Condition::Outcome(ir::PriorOutcome::WonClash);
        let mut lowering = Lowering::default();
        let mut scope = Scope {
            clash_outcome: Some(super::super::bindings::ClashOutcome::default()),
            ..Scope::default()
        };
        scope.emitter.open_block();
        let out = read(&mut lowering, &mut scope, &condition)
            .unwrap()
            .unwrap();
        let amount = scope
            .clash_outcome
            .as_ref()
            .and_then(|clash| clash.amount)
            .unwrap();
        let operations = scope.emitter.close_block();
        assert!(matches!(operations.as_slice(), [
            Operation::ConstInt { out: one, value: 1 },
            Operation::CompareInt { out: result, comparison: IntegerComparison::Equal, left, right },
        ] if *left == amount && *right == *one && *result == out));
        assert!(read(&mut lowering, &mut Scope::default(), &condition).is_none());
        assert!(
            super::super::values::lower_int(&mut lowering, &mut scope, &ir::Expr::EventAmount,)
                .is_err()
        );
    }
}
