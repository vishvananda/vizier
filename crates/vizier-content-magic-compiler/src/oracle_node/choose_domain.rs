//! The parts of a resolution choice among objects (rules 608.2c, 608.2d):
//! the domain, the count and the chooser, each stated once for every choice.
//!
//! The domain is an object set like any other. A choice is offered only when
//! its chooser can see every candidate; a random draw asks no player. Each
//! part of a union is selected by the same rule.
//!
//! Work: one selection visits each card or permanent of the named zones once,
//! and each predicate pass visits each selected object once.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, ObjectNumber,
    ObjectPredicate, Operation, QueryKind, RegionKind, Register, SELECTED_OBJECTS_CAPTURE,
    SelectionSetTest, SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{
    card_choice, card_sets, chance, move_results, movement, objects, operation, players, values,
};

/// The player who chooses: any one player that the ability names.
#[derive(Clone, Copy)]
pub(super) struct Chooser<'a> {
    pub(super) register: Register,
    /// The player as the ability names them.
    named: &'a ir::PlayerRef,
    /// The chooser is the ability's controller, who sees what the program
    /// looked at.
    pub(super) controller: bool,
}

/// How many objects a choice takes.
#[derive(Clone, Copy)]
pub(super) struct Amount {
    /// The number, read as the choice opens.
    pub(super) register: Register,
    /// The most that any reading of the number gives.
    pub(super) maximum: u16,
    /// Whether the chooser must take that many, or all that there are.
    pub(super) required: bool,
}

/// The conditions of a choice that are not conditions of one object.
#[derive(Clone, Copy, Default)]
pub(super) struct Constraints<'a> {
    /// The game draws the objects for the named player (rule 609.3).
    pub(super) at_random: bool,
    /// Only an object that can move to the battlefield is offered.
    enters: bool,
    /// Only an object of an opponent of the ability's controller is offered,
    /// by its controller or, for a card outside the battlefield, its owner.
    of_opponents: Option<bool>,
    /// What the whole answer meets.
    pub(super) test: Option<SetTest<'a>>,
}

/// A condition over the chosen set and its printed operands.
#[derive(Clone, Copy)]
pub(super) struct SetTest<'a> {
    pub(super) kind: SelectionSetTest,
    pub(super) bound: Option<&'a ir::Expr>,
    pub(super) groups: &'a [ir::ObjectFilter],
}

const fn of_type(card_type: CardType) -> ir::ObjectFilter {
    ir::ObjectFilter::CardType(card_type)
}

/// One group for each permanent type (rule 110.4).
static PERMANENT_TYPES: [ir::ObjectFilter; 6] = [
    of_type(CardType::Artifact),
    of_type(CardType::Battle),
    of_type(CardType::Creature),
    of_type(CardType::Enchantment),
    of_type(CardType::Land),
    of_type(CardType::Planeswalker),
];

/// One group for each card type that a card of a deck can have (rule 300.1).
static CARD_TYPES: [ir::ObjectFilter; 9] = [
    of_type(CardType::Artifact),
    of_type(CardType::Battle),
    of_type(CardType::Creature),
    of_type(CardType::Enchantment),
    of_type(CardType::Instant),
    of_type(CardType::Kindred),
    of_type(CardType::Land),
    of_type(CardType::Planeswalker),
    of_type(CardType::Sorcery),
];

/// The constraints of a choice.
pub(super) fn constraints<'a>(
    lowering: &mut Lowering,
    printed: &'a [ir::SelectionConstraint],
) -> Lowered<Constraints<'a>> {
    let mut constraints = Constraints::default();
    for constraint in printed {
        let unsupported = |lowering: &mut Lowering, gap| {
            lowering.refuse(
                "SelectionConstraint",
                constraint,
                NodeCapability::Engine(gap),
            )
        };
        let test = match constraint {
            ir::SelectionConstraint::AtRandom => {
                constraints.at_random = true;
                continue;
            }
            // Rule 608.2d: a player cannot choose an impossible option. Only
            // an entry can be prohibited; every card can go to another zone.
            ir::SelectionConstraint::CanMoveTo { destination } => {
                match destination {
                    ir::MovementDestination::Battlefield { .. } => constraints.enters = true,
                    ir::MovementDestination::Exile { .. }
                    | ir::MovementDestination::Library { .. }
                    | ir::MovementDestination::OwnersHand(_)
                    | ir::MovementDestination::Hand { .. }
                    | ir::MovementDestination::OwnersGraveyard(_)
                    | ir::MovementDestination::CommandZone(_)
                    | ir::MovementDestination::Ante(_)
                    | ir::MovementDestination::OwnersPlanarDeck { .. } => {}
                }
                continue;
            }
            ir::SelectionConstraint::DifferentNames => SetTest {
                kind: SelectionSetTest::DifferentNames,
                bound: None,
                groups: &[],
            },
            ir::SelectionConstraint::DifferentProperty(property) => SetTest {
                kind: SelectionSetTest::DifferentNumber(number(property).ok_or_else(|| {
                    unsupported(lowering, "chosen objects that differ in this property")
                })?),
                bound: None,
                groups: &[],
            },
            ir::SelectionConstraint::TotalProperty {
                property,
                comparison: ir::Comparison::LessOrEqual,
                amount,
            } => SetTest {
                kind: SelectionSetTest::TotalAtMost(number(property).ok_or_else(|| {
                    unsupported(lowering, "total of this property over chosen objects")
                })?),
                bound: Some(amount),
                groups: &[],
            },
            ir::SelectionConstraint::OneForEach(filters) if !filters.is_empty() => SetTest {
                kind: SelectionSetTest::OneForEach,
                bound: None,
                groups: filters,
            },
            ir::SelectionConstraint::OneForEachCardType(ir::CardTypeDomain::Permanent) => SetTest {
                kind: SelectionSetTest::OneForEach,
                bound: None,
                groups: &PERMANENT_TYPES,
            },
            ir::SelectionConstraint::OneForEachCardType(ir::CardTypeDomain::All) => SetTest {
                kind: SelectionSetTest::OneForEach,
                bound: None,
                groups: &CARD_TYPES,
            },
            ir::SelectionConstraint::DifferentControllers => SetTest {
                kind: SelectionSetTest::DifferentControllers,
                bound: None,
                groups: &[],
            },
            ir::SelectionConstraint::DifferentOwners => SetTest {
                kind: SelectionSetTest::DifferentOwners,
                bound: None,
                groups: &[],
            },
            ir::SelectionConstraint::TotalProperty { .. }
            | ir::SelectionConstraint::CommonProperty(_)
            | ir::SelectionConstraint::OneForEach(_)
            | ir::SelectionConstraint::DifferentFromTarget(_)
            | ir::SelectionConstraint::NamedAfterOneEach(_)
            | ir::SelectionConstraint::NoCommonProperty(_)
            | ir::SelectionConstraint::DistinctCount { .. }
            | ir::SelectionConstraint::TotalManaSymbols { .. }
            | ir::SelectionConstraint::SharesLimitWith(_)
            | ir::SelectionConstraint::AllSameProperty(_)
            | ir::SelectionConstraint::Unpicked
            | ir::SelectionConstraint::OneForEachCardType(_)
            | ir::SelectionConstraint::AllWithChosenName
            | ir::SelectionConstraint::Primitive { .. } => {
                return Err(unsupported(lowering, "constraint on a chosen set"));
            }
        };
        if constraints.test.replace(test).is_some() {
            return Err(unsupported(lowering, "two conditions on one chosen set"));
        }
    }
    if constraints.at_random && constraints.test.is_some() {
        return Err(lowering.refuse(
            "SelectionConstraint",
            &ir::SelectionConstraint::AtRandom,
            NodeCapability::Engine("random draw under a condition on the set"),
        ));
    }
    Ok(constraints)
}

/// The numbers that a test of a set can read.
fn number(property: &ir::Property) -> Option<ObjectNumber> {
    if matches!(property, ir::Property::Power) {
        Some(ObjectNumber::Power)
    } else if matches!(property, ir::Property::Toughness) {
        Some(ObjectNumber::Toughness)
    } else if matches!(property, ir::Property::ManaValue) {
        Some(ObjectNumber::ManaValue)
    } else {
        None
    }
}

/// The number of a choice whose printed count states a condition on the
/// answer: a minimum, or one object for each of these players (rules 101.4
/// and 608.2d). Both are tests of the answer. Another count is read by
/// [`amount`].
pub(super) fn counted<'a>(
    lowering: &mut Lowering,
    scope: &mut Scope,
    count: &'a ir::Count,
    objects: &ir::ObjectSet,
    constraints: &mut Constraints<'a>,
) -> Lowered<Amount> {
    let refuse =
        |lowering: &mut Lowering, gap| lowering.refuse("Count", count, NodeCapability::Engine(gap));
    let all = |scope: &mut Scope, required| Amount {
        register: scope.emitter.constant(i64::from(MAXIMUM_BOUNDED_ITEMS)),
        maximum: MAXIMUM_BOUNDED_ITEMS,
        required,
    };
    let states_a_condition = matches!(
        count,
        ir::Count::AtLeast(_) | ir::Count::Between { .. } | ir::Count::PerPlayer { .. }
    );
    if states_a_condition && constraints.at_random {
        return Err(refuse(lowering, "random draw under a condition on the set"));
    }
    let (kind, bound, amount_of) = match count {
        ir::Count::AtLeast(minimum) => (SelectionSetTest::AtLeast, Some(minimum), None),
        ir::Count::Between { minimum, maximum } => {
            (SelectionSetTest::AtLeast, Some(minimum), Some(maximum))
        }
        ir::Count::PerPlayer { players, each } => {
            let required = match each.as_ref() {
                ir::Count::Exactly(ir::Expr::Constant(1))
                | ir::Count::AsManyAsCan(ir::Expr::Constant(1)) => true,
                ir::Count::UpTo(ir::Expr::Constant(1)) => false,
                ir::Count::Exactly(_)
                | ir::Count::AsManyAsCan(_)
                | ir::Count::UpTo(_)
                | ir::Count::AnyNumber
                | ir::Count::All
                | ir::Count::AtLeast(_)
                | ir::Count::Between { .. }
                | ir::Count::PerPlayer { .. } => {
                    return Err(refuse(lowering, "several choices for each player of a set"));
                }
            };
            // A card outside the battlefield has no controller.
            let cards = card_choice::domain(objects).is_some();
            if matches!(
                players,
                ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
            ) {
                constraints.of_opponents = Some(cards);
            } else if !matches!(players, ir::PlayerSet::All) {
                return Err(refuse(lowering, "choice count for these players"));
            }
            let kind = if cards {
                SelectionSetTest::DifferentOwners
            } else {
                SelectionSetTest::DifferentControllers
            };
            if constraints
                .test
                .replace(SetTest {
                    kind,
                    bound: None,
                    groups: &[],
                })
                .is_some()
            {
                return Err(refuse(lowering, "two conditions on one chosen set"));
            }
            return Ok(all(scope, required));
        }
        ir::Count::Exactly(_)
        | ir::Count::UpTo(_)
        | ir::Count::AsManyAsCan(_)
        | ir::Count::All
        | ir::Count::AnyNumber => return amount(lowering, scope, count),
    };
    if constraints
        .test
        .replace(SetTest {
            kind,
            bound,
            groups: &[],
        })
        .is_some()
    {
        return Err(refuse(lowering, "two conditions on one chosen set"));
    }
    let Some(maximum) = amount_of else {
        return Ok(all(scope, true));
    };
    let register = lowering.field("maximum", |lowering| {
        values::nonnegative(lowering, scope, maximum)
    })?;
    Ok(Amount {
        register,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        required: true,
    })
}

/// The chooser's choice of an answer that meets the test. A required
/// selection holds as many of the number as the test allows (rule 609.3).
pub(super) fn select_tested(
    lowering: &mut Lowering,
    scope: &mut Scope,
    chooser: Register,
    candidates: Register,
    amount: Amount,
    test: SetTest<'_>,
) -> Lowered<Register> {
    let operands = test_operands(lowering, scope, candidates, test)?;
    let required = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: required,
        value: amount.required,
    });
    let mut inputs = vec![chooser, candidates, amount.register, required];
    inputs.extend(operands);
    Ok(selected(scope, inputs))
}

/// The operands that state a test of a whole answer: its code, the number
/// bound and one set of candidates for each group.
pub(super) fn test_operands(
    lowering: &mut Lowering,
    scope: &mut Scope,
    candidates: Register,
    test: SetTest<'_>,
) -> Lowered<Vec<Register>> {
    let bound = if let Some(bound) = test.bound {
        lowering.field("amount", |lowering| {
            values::lower_int(lowering, scope, bound)
        })?
    } else {
        scope.emitter.constant(0)
    };
    let mut groups = Vec::with_capacity(test.groups.len());
    for filter in test.groups {
        let predicate = lowering.field("filter", |lowering| {
            card_choice::card_filter(lowering, scope, filter)
        })?;
        groups.push(objects::select_matching(
            lowering,
            scope,
            candidates,
            MAXIMUM_BOUNDED_ITEMS,
            predicate,
        )?);
    }
    let mut operands = vec![scope.emitter.constant(test.kind.code()), bound];
    operands.extend(groups);
    Ok(operands)
}

/// Apply the selection and read the objects that it captured.
fn selected(scope: &mut Scope, inputs: Vec<Register>) -> Register {
    operation::apply(
        scope,
        ActionKind::ObjectSelection,
        inputs,
        MAXIMUM_BOUNDED_ITEMS,
    );
    scope.emitter.capture(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    let chosen = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::LoadCapture {
        out: chosen,
        capture_tag: SELECTED_OBJECTS_CAPTURE,
    });
    chosen
}

/// The candidates that the constraints let a player choose. Work: one pass.
pub(super) fn allowed(
    scope: &mut Scope,
    candidates: Register,
    constraints: Constraints<'_>,
) -> Register {
    let candidates = if let Some(cards) = constraints.of_opponents {
        of_opponents(scope, candidates, cards)
    } else {
        candidates
    };
    if !constraints.enters {
        return candidates;
    }
    can_enter(scope, candidates)
}

/// A choice that must pay by putting a card onto the battlefield cannot
/// offer an entry prohibited by another rule (CR 118.3, 608.2d).
pub(super) fn can_enter(scope: &mut Scope, candidates: Register) -> Register {
    let battlefield = movement::resolve_region(scope, RegionKind::Battlefield, None);
    let controller = scope.controller();
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectsInSetCanMoveToRegion,
        inputs: vec![candidates, battlefield, controller],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// The members that belong to an opponent of the controller. Work: one pass.
fn of_opponents(scope: &mut Scope, candidates: Register, cards: bool) -> Register {
    let controller = scope.controller();
    let predicate = if cards {
        ObjectPredicate::OwnedByOpponentOf(0)
    } else {
        ObjectPredicate::ControlledByOpponentOf(0)
    };
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out,
        objects: candidates,
        predicate,
        inputs: vec![controller],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// What the choice or the search of `result` offered: the domain that "the
/// rest" is taken from.
pub(super) fn offered(scope: &mut Scope, result: u32) -> Option<Register> {
    if let Some(&offered) = scope.offered.get(&result) {
        return Some(offered);
    }
    let parts = scope.searched_domains.get(&result)?.clone();
    let mut parts = parts.into_iter();
    let first = parts.next()?;
    Some(parts.fold(first, |all, part| super::union_sets::pair(scope, all, part)))
}

/// The members of the set that are not members of the other set.
pub(super) fn without(scope: &mut Scope, set: Register, excluded: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out,
        objects: set,
        predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::InSet { input: 0 })),
        inputs: vec![excluded],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// Draw the number from the candidates with the match's recorded randomness.
/// Fewer candidates give all of them (rule 609.3).
pub(super) fn draw(
    lowering: &mut Lowering,
    scope: &mut Scope,
    count: &ir::Count,
    candidates: Register,
    amount: Amount,
) -> Lowered<Register> {
    let player = scope.controller();
    draw_by(lowering, scope, count, candidates, amount, player)
}

/// A random draw can still name a player to perform it (rule 608.2d).
pub(super) fn draw_by(
    lowering: &mut Lowering,
    scope: &mut Scope,
    count: &ir::Count,
    candidates: Register,
    amount: Amount,
    player: Register,
) -> Lowered<Register> {
    if !amount.required {
        return Err(lowering.refuse(
            "Count",
            count,
            NodeCapability::Engine("random draw of an optional number"),
        ));
    }
    let yes = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: yes,
        value: true,
    });
    Ok(selected(
        scope,
        vec![player, candidates, amount.register, yes, yes],
    ))
}

/// The set that a random draw takes from. No player needs to see it, so it
/// can be in a library or in another player's hand.
pub(super) fn drawn_from(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectSet,
) -> Lowered<Register> {
    chance::candidates(lowering, scope, printed)
}

/// The controller of the ability, as a chooser.
pub(super) fn controlling(scope: &mut Scope) -> Chooser<'static> {
    Chooser {
        register: scope.controller(),
        named: &ir::PlayerRef::AbilityController,
        controller: true,
    }
}

pub(super) fn an_opponent(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::OneOf(set)
        if matches!(set.as_ref(), ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)))
}

/// The chooser of a printed player reference.
pub(super) fn chooser<'a>(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &'a ir::PlayerRef,
) -> Lowered<Chooser<'a>> {
    let register = if an_opponent(player) {
        super::chosen::one_opponent(lowering, scope, player)?
    } else {
        players::lower_player(lowering, scope, player)?
    };
    Ok(Chooser {
        register,
        named: player,
        controller: matches!(player, ir::PlayerRef::AbilityController),
    })
}

/// The number of objects that the printed count asks for.
pub(super) fn amount(
    lowering: &mut Lowering,
    scope: &mut Scope,
    count: &ir::Count,
) -> Lowered<Amount> {
    let (number, required) = match count {
        ir::Count::Exactly(count) | ir::Count::AsManyAsCan(count) => (Some(count), true),
        ir::Count::UpTo(count) => (Some(count), false),
        ir::Count::AnyNumber => (None, false),
        // "All" is the count of a search (rule 701.23b).
        ir::Count::All => {
            return Err(lowering.refuse(
                "Count",
                count,
                NodeCapability::Slot("every object as a choice count"),
            ));
        }
        // [`counted`] states these two as tests of the answer.
        ir::Count::AtLeast(_) | ir::Count::Between { .. } => {
            return Err(lowering.refuse(
                "Count",
                count,
                NodeCapability::Engine("choice count with a minimum"),
            ));
        }
        ir::Count::PerPlayer { .. } => {
            return Err(lowering.refuse(
                "Count",
                count,
                NodeCapability::Engine("choice count for each player of a set"),
            ));
        }
    };
    let Some(number) = number else {
        let register = scope.emitter.constant(i64::from(MAXIMUM_BOUNDED_ITEMS));
        return Ok(Amount {
            register,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            required,
        });
    };
    let maximum = if let ir::Expr::Constant(number) = number {
        u16::try_from(*number)
            .ok()
            .filter(|number| (1..=MAXIMUM_BOUNDED_ITEMS).contains(number))
            .ok_or_else(|| {
                lowering.refuse(
                    "Expr",
                    &ir::Expr::Constant(*number),
                    NodeCapability::Engine("choice count beyond one selection"),
                )
            })?
    } else {
        MAXIMUM_BOUNDED_ITEMS
    };
    Ok(Amount {
        register: values::nonnegative(lowering, scope, number)?,
        maximum,
        required,
    })
}

/// The set of objects that the choice offers.
pub(super) fn candidates(
    lowering: &mut Lowering,
    scope: &mut Scope,
    chooser: Chooser,
    printed: &ir::ObjectSet,
) -> Lowered<Register> {
    seen(lowering, scope, chooser, printed)?;
    select_set(lowering, scope, printed)
}

fn select_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectSet,
) -> Lowered<Register> {
    let zone = super::any_zone::named_zone(printed);
    let printed = zone.as_ref().unwrap_or(printed);
    if let ir::ObjectSet::Union(parts) = printed {
        let mut all = None;
        for part in parts {
            let next = select_set(lowering, scope, part)?;
            all = Some(match all {
                None => next,
                Some(set) => super::union_sets::pair(scope, set, next),
            });
        }
        return all.ok_or_else(|| {
            lowering.refuse(
                "ObjectSet",
                printed,
                NodeCapability::Engine("union of no set"),
            )
        });
    }
    if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::Before,
    } = printed
        && let Some(turned) = super::receipt::turned_set(scope, result.0)
    {
        return Ok(turned);
    }
    if let Some(cards) = card_choice::domain(printed) {
        return card_choice::candidates(lowering, scope, cards);
    }
    // "A creature card from among them" narrows a pile of a hand or a
    // graveyard with the facts that a card has there.
    if let ir::ObjectSet::Matching { objects, filter } = printed
        && card_piles(objects)
    {
        let pile = select_set(lowering, scope, objects)?;
        let test = lowering.field("filter", |lowering| {
            card_choice::card_filter(lowering, scope, filter)
        })?;
        return objects::select_matching(lowering, scope, pile, MAXIMUM_BOUNDED_ITEMS, test);
    }
    // A set of exiled cards is a group of one card zone.
    Ok(
        match super::zone_groups::lower_objects(lowering, scope, printed)? {
            objects::Objects::Set(set, _) => set,
            objects::Objects::One(object) => singleton(scope, object),
        },
    )
}

/// Whether every card of the set is a card of a hand or a graveyard: one
/// pile, or a union of piles.
fn card_piles(objects: &ir::ObjectSet) -> bool {
    if let ir::ObjectSet::Union(parts) = objects {
        !parts.is_empty() && parts.iter().all(card_piles)
    } else {
        card_choice::domain(objects).is_some()
    }
}

fn singleton(scope: &mut Scope, object: Register) -> Register {
    let object = if object.value_type == ValueType::Target {
        let out = scope.emitter.register(ValueType::Object);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::TargetObject,
            inputs: vec![object],
        });
        out
    } else {
        object
    };
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope
        .emitter
        .push(Operation::AsObjectSet { out, input: object });
    out
}

/// Refuse a domain that holds a card which the chooser cannot see. A hand is
/// seen by its owner, a library by nobody, and the cards that the controller
/// only looked at by the controller alone (rules 400.2 and 701.20a).
fn seen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    chooser: Chooser,
    printed: &ir::ObjectSet,
) -> Lowered<()> {
    let hidden = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectSet",
            printed,
            NodeCapability::Engine("choice among cards that the chooser cannot see"),
        )
    };
    let named = super::any_zone::named_zone(printed);
    let printed = named.as_ref().unwrap_or(printed);
    match printed {
        ir::ObjectSet::Zone {
            scope: zone,
            filter,
            ..
        } => match zone {
            ir::ZoneScope::Shared(zone)
            | ir::ZoneScope::Players {
                zone,
                players: ir::PlayerSet::All,
            } => match zone {
                ir::EventZone::Battlefield
                | ir::EventZone::Graveyard
                | ir::EventZone::Exile
                | ir::EventZone::Stack
                | ir::EventZone::Command
                | ir::EventZone::Ante => Ok(()),
                ir::EventZone::Hand
                | ir::EventZone::Library
                | ir::EventZone::Outside
                | ir::EventZone::PlanarDeck => Err(hidden(lowering)),
            },
            ir::ZoneScope::Players { zone, players } => match zone {
                ir::EventZone::Battlefield
                | ir::EventZone::Graveyard
                | ir::EventZone::Exile
                | ir::EventZone::Stack
                | ir::EventZone::Command
                | ir::EventZone::Ante => Ok(()),
                ir::EventZone::Hand
                    if card_sets::hand_seen(scope, players, filter, chooser.controller) =>
                {
                    Ok(())
                }
                // The hand of the player who chooses is that player's own,
                // also when each mention reads them anew.
                ir::EventZone::Hand
                    if matches!(players, ir::PlayerSet::One(owner)
                        // "An opponent" chooses anew at each mention.
                        if !matches!(owner, ir::PlayerRef::OneOf(_))
                            && players::same_player(owner, chooser.named)) =>
                {
                    Ok(())
                }
                ir::EventZone::Hand => {
                    let owner = players::lower_single_player(lowering, scope, players)?;
                    if owner == chooser.register {
                        Ok(())
                    } else {
                        Err(hidden(lowering))
                    }
                }
                ir::EventZone::Library | ir::EventZone::Outside | ir::EventZone::PlanarDeck => {
                    Err(hidden(lowering))
                }
            },
        },
        ir::ObjectSet::Matching { objects, .. }
        | ir::ObjectSet::Difference { objects, .. }
        | ir::ObjectSet::Take { objects, .. }
        | ir::ObjectSet::InZone { objects, .. } => seen(lowering, scope, chooser, objects),
        ir::ObjectSet::Union(parts) => {
            for part in parts {
                seen(lowering, scope, chooser, part)?;
            }
            Ok(())
        }
        // Each of these is a set of public objects.
        ir::ObjectSet::Created(_)
        | ir::ObjectSet::EventGroup
        | ir::ObjectSet::EventGroupDeparture
        | ir::ObjectSet::Targets(_)
        | ir::ObjectSet::Damage(_)
        | ir::ObjectSet::Affected(_)
        | ir::ObjectSet::FightParticipants(_)
        | ir::ObjectSet::CounterRecipients(_)
        | ir::ObjectSet::Blighted(_) => Ok(()),
        ir::ObjectSet::Selected(result) | ir::ObjectSet::Recorded(result) => {
            if chooser.controller
                || scope.visitor_sees(chooser.named, result.0)
                || scope.chosen_results.contains(&result.0)
                || card_sets::shown(scope, result.0)
            {
                Ok(())
            } else {
                Err(hidden(lowering))
            }
        }
        ir::ObjectSet::Transition { result, .. }
        | ir::ObjectSet::TransitionWhere { result, .. } => {
            // A milled or exiled card is in a public zone (rule 701.17c).
            if chooser.controller
                || move_results::milled_by_controller(scope, result.0)
                || move_results::exiled(scope, result.0)
                || super::receipt::exiled(scope, result.0)
            {
                Ok(())
            } else {
                Err(hidden(lowering))
            }
        }
        ir::ObjectSet::LibraryTops(_) => Err(hidden(lowering)),
        // The controller sees what the program of its own ability names.
        ir::ObjectSet::Observed(_)
        | ir::ObjectSet::One(_)
        | ir::ObjectSet::CostObjects { .. }
        | ir::ObjectSet::DamageSources(_)
        | ir::ObjectSet::Unselected(_)
        | ir::ObjectSet::MovedBy { .. }
        | ir::ObjectSet::Copies(_)
        | ir::ObjectSet::Unpaid(_)
        | ir::ObjectSet::Primitive { .. }
        | ir::ObjectSet::AnyZone(_)
        | ir::ObjectSet::OutsideTheGame(_)
        | ir::ObjectSet::Earlier { .. }
        | ir::ObjectSet::Scoped
        | ir::ObjectSet::SplicedOnto(_)
        | ir::ObjectSet::TargetsOf(_)
        | ir::ObjectSet::FromHistory { .. }
        | ir::ObjectSet::Prepared(_)
        | ir::ObjectSet::CreationLinkedCards(_)
        | ir::ObjectSet::FromHistoryDestinations { .. }
        | ir::ObjectSet::SacrificedAsEntered(_)
        | ir::ObjectSet::TargetsFor { .. }
        | ir::ObjectSet::ExileUntilMatches(_)
        | ir::ObjectSet::ChosenModeTargets
        | ir::ObjectSet::EventDepartureAuras
        | ir::ObjectSet::OracleCopies(_)
        | ir::ObjectSet::ClashWinningCard
        | ir::ObjectSet::OutsideGiftedCard
        | ir::ObjectSet::PhysicalContacts { .. }
        | ir::ObjectSet::EntryPhysicalContacts => {
            if chooser.controller {
                Ok(())
            } else {
                Err(hidden(lowering))
            }
        }
    }
}
