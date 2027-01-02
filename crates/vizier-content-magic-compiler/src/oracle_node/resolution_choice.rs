//! Owner of an `ir::Instruction::ChooseOne` that is not a complete spell or
//! ability: the decider names one of the printed instructions as this one
//! resolves (rule 608.2d). The answer is its number, and each instruction runs
//! under the test of its own number, so `choice_prefix` rebuilds the wait as it
//! rebuilds any answer of one value. Modes are chosen earlier (rule 700.2) and
//! have their own owner.
//!
//! `ir::Operation::ChooseAction` offers the same choice to one player that
//! the effect names. In a villainous choice the player may name an impossible
//! option and does as much of it as possible (rule 701.55b). Elsewhere only a
//! possible option can be chosen (rule 608.2d), so an option that the game
//! can stop is tested before the offer, with the tests of a payment.
//!
//! Work: one test and one block for each printed option.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::borrow::Cow;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, BRANCH_OPTIONS, Capability, DecisionKind, IntegerComparison, MAXIMUM_BOUNDED_ITEMS,
    MAXIMUM_POSSIBLE_BRANCHES, Operation, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability, PathStep};
use super::{flow, players};
use crate::gather::Gather as _;

/// No exact public test says whether one of the options can be carried out.
const IMPOSSIBLE: &str = "no offer of only the possible options of a resolution choice";

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    decider: &ir::PlayerRef,
    options: &[ir::Program],
    offered: Option<&ir::Expr>,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap))
    };
    if offered.is_some() {
        return Err(refuse(lowering, "no random offer of resolution options"));
    }
    let options = options.iter().gather::<Vec<_>>();
    if let Some(gap) = unsupported(scope, &options) {
        return Err(refuse(lowering, gap));
    }
    let player = lowering.field("decider", |lowering| {
        players::lower_player(lowering, scope, decider)
    })?;
    let before = scope.card_sets.marks();
    if !run_chosen(lowering, scope, (decider, player), (&options, false))? {
        return Err(refuse(lowering, IMPOSSIBLE));
    }
    if let Some(objects) = moved_by_each(&options) {
        super::card_sets::moved_by_each_branch(scope, before, objects);
    }
    Ok(())
}

/// The chosen cards that every option moves: "put the chosen cards onto the
/// battlefield or into your hand". They leave whichever option is taken, so a
/// later instruction knows the rest (rule 608.2c).
fn moved_by_each<'a>(options: &[&'a ir::Program]) -> Option<&'a ir::ObjectSet> {
    let moved = |option: &'a ir::Program| {
        let [
            ir::Instruction::Effect {
                operation: ir::Operation::Move { objects, .. },
                ..
            },
        ] = option.instructions.as_slice()
        else {
            return None;
        };
        if let ir::ObjectSet::Selected(result) = objects {
            Some((result.0, objects))
        } else {
            None
        }
    };
    let (first, rest) = options.split_first()?;
    let (result, objects) = moved(first)?;
    rest.iter()
        .all(|option| moved(option).is_some_and(|(other, _)| other == result))
        .then_some(objects)
}

/// The named player chooses one of the instruction lists and does it. A choice
/// by several players needs one wait for each of them.
pub(super) fn lower_action(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::ChooseAction {
        actor,
        options,
        villainous,
    } = operation
    else {
        unreachable!("dispatched choice of an action")
    };
    let villainous = *villainous;
    let refuse = |lowering: &mut Lowering, gap| {
        lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
    };
    let ir::PlayerSet::One(decider) = actor else {
        return Err(refuse(lowering, "a choice of action by several players"));
    };
    let mut programs = Vec::with_capacity(options.len());
    for option in options {
        let Some(program) = option_program(option) else {
            return Err(refuse(
                lowering,
                "a choice between values that are no actions",
            ));
        };
        programs.push(program);
    }
    let programs: Vec<&ir::Program> = programs.iter().map(Cow::as_ref).collect();
    if let Some(gap) = unsupported(scope, &programs) {
        return Err(refuse(lowering, gap));
    }
    let player = lowering.field("actor", |lowering| {
        players::lower_player(lowering, scope, decider)
    })?;
    // A player who chooses a word chooses no action, so every word can be
    // chosen, as every option of a villainous choice can.
    let any = villainous
        || options
            .iter()
            .all(|option| matches!(option, ir::Operand::Term { .. }));
    if !run_chosen(lowering, scope, (decider, player), (&programs, any))? {
        return Err(refuse(lowering, IMPOSSIBLE));
    }
    Ok(())
}

/// The instructions of one option. A named action, such as "self" or
/// "others", states them beside the word that names it; the word itself
/// changes nothing. An option of two clauses, as "you draw two cards and they
/// lose 2 life", lists one program for each, and they run in printed order.
fn option_program(option: &ir::Operand) -> Option<Cow<'_, ir::Program>> {
    if let ir::Operand::Program(program) = option {
        return Some(Cow::Borrowed(program));
    }
    if let ir::Operand::List(parts) = option {
        let mut instructions = Vec::new();
        for part in parts {
            let ir::Operand::Program(program) = part else {
                return None;
            };
            instructions.extend(program.instructions.iter().cloned());
        }
        return (!parts.is_empty()).then_some(Cow::Owned(ir::Program { instructions }));
    }
    if let ir::Operand::Term {
        family, operands, ..
    } = option
        && family == "NamedAction"
        && let [ir::Operand::Text(_), ir::Operand::List(programs)] = operands.as_slice()
        && let [ir::Operand::Program(program)] = programs.as_slice()
    {
        return Some(Cow::Borrowed(program));
    }
    None
}

fn unsupported(scope: &Scope, options: &[&ir::Program]) -> Option<&'static str> {
    if !u8::try_from(options.len()).is_ok_and(|count| BRANCH_OPTIONS.contains(&count)) {
        return Some("resolution choice with this number of options");
    }
    if !matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) {
        return Some("resolution choice inside a mode or a replacement");
    }
    None
}

/// The test of each option that the game can stop, in printed order. `None`
/// is a list with an option that has no exact test.
fn tests(
    lowering: &mut Lowering,
    scope: &mut Scope,
    decider: (&ir::PlayerRef, Register),
    options: &[&ir::Program],
) -> Lowered<Option<Vec<Option<Register>>>> {
    let mut tests = Vec::with_capacity(options.len());
    // Where one option does nothing, the player may name a payment that they
    // cannot make: that pays nothing, as taking the empty option does. The
    // payment itself says whether it was made (rule 118.3).
    let declinable = declinable(options);
    for (number, option) in options.iter().enumerate() {
        if always_possible(option)
            || reveals_for_a_card(option)
            || (declinable && pays_mana(decider.0, option))
        {
            tests.push(None);
            continue;
        }
        if let Some(reveal) = first_reveal(option) {
            tests.push(Some(shows_a_card(scope, decider.1, reveal)));
            continue;
        }
        let test = lowering.at(PathStep::Index(number), |lowering| {
            flow::possible(lowering, scope, decider, option).transpose()
        })?;
        let Some(test) = test else {
            return Ok(None);
        };
        tests.push(test);
    }
    Ok(Some(tests))
}

/// The zone that the first instruction of an option reveals one card from,
/// when the other instructions only test what it showed. Such an option is
/// possible while the chooser has a card there (rule 608.2d).
fn first_reveal(option: &ir::Program) -> Option<RegionKind> {
    let (first, rest) = option.instructions.split_first()?;
    if rest.is_empty()
        || !rest
            .iter()
            .all(|instruction| matches!(instruction, ir::Instruction::If { .. }))
    {
        return None;
    }
    let ir::Instruction::Effect { operation, .. } = first else {
        return None;
    };
    if matches!(
        operation,
        ir::Operation::RevealFromHand {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            cards: ir::ObjectFilter::Any,
            count: Some(ir::Expr::Constant(1)),
            at_random: false,
        }
    ) {
        return Some(RegionKind::Hand);
    }
    let ir::Operation::Reveal {
        objects:
            ir::ObjectSet::Take {
                objects,
                count: ir::Expr::Constant(1),
                from: ir::SequenceEnd::Top,
            },
    } = operation
    else {
        return None;
    };
    matches!(
        objects.as_ref(),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Library,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            filter: ir::ObjectFilter::Any,
            ..
        }
    )
    .then_some(RegionKind::Library)
}

fn shows_a_card(scope: &mut Scope, player: Register, zone: RegionKind) -> Register {
    let region = super::movement::resolve_region(scope, zone, Some(player));
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: cards,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![region],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![cards],
    });
    let one = scope.emitter.constant(1);
    let possible = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: possible,
        comparison: IntegerComparison::GreaterThanOrEqual,
        left: size,
        right: one,
    });
    possible
}

/// "Reveal cards until you reveal a land card. Put that card into your hand
/// and the rest on the bottom": a library without such a card, or an empty
/// one, is revealed as far as it goes, so this can always be chosen, and no
/// step waits for an object that may not exist (rules 608.2d and 609.3).
fn reveals_for_a_card(option: &ir::Program) -> bool {
    let Some((first, rest)) = option.instructions.split_first() else {
        return false;
    };
    matches!(
        first,
        ir::Instruction::Effect {
            operation: ir::Operation::RevealUntil { .. },
            ..
        }
    ) && !rest.is_empty()
        && rest.iter().all(|instruction| {
            matches!(
                instruction,
                ir::Instruction::Effect {
                    operation: ir::Operation::Move {
                        objects: ir::ObjectSet::Matching { .. },
                        ..
                    } | ir::Operation::ReorderLibrary { .. },
                    ..
                }
            )
        })
}

fn declinable(options: &[&ir::Program]) -> bool {
    options.iter().any(|option| option.instructions.is_empty())
}

/// "Pay [mana]. When you do, ...": the decider pays mana, and what follows
/// waits for the payment in an ability of its own.
fn pays_mana(decider: &ir::PlayerRef, option: &ir::Program) -> bool {
    let Some((first, rest)) = option.instructions.split_first() else {
        return false;
    };
    let ir::Instruction::Effect {
        operation: ir::Operation::PayCost { player, cost, .. },
        ..
    } = first
    else {
        return false;
    };
    let mana = cost
        .parts
        .iter()
        .all(|part| matches!(part, ir::CostPart::Mana(..)));
    super::players::same_player(player, decider)
        && mana
        && rest.iter().all(|instruction| {
            matches!(
                instruction,
                ir::Instruction::Effect {
                    operation: ir::Operation::ReflexiveTrigger { .. },
                    ..
                }
            )
        })
}

/// Emit the choice and each option under the test of its number. `false` means
/// that an option may be impossible and has no test, or that it waits for
/// objects that may not exist.
fn run_chosen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (decider, player): (&ir::PlayerRef, Register),
    (options, any): (&[&ir::Program], bool),
) -> Lowered<bool> {
    // A villainous choice can name an impossible option (rule 701.55b).
    let tested = if any {
        vec![None; options.len()]
    } else {
        let Some(tested) = lowering.field("options", |lowering| {
            tests(lowering, scope, (decider, player), options)
        })?
        else {
            return Ok(false);
        };
        tested
    };
    let chosen = if tested.iter().all(Option::is_none) {
        ask(
            scope,
            player,
            u8::try_from(options.len()).unwrap_or(u8::MAX),
        )
    } else if options.len() <= usize::from(MAXIMUM_POSSIBLE_BRANCHES) {
        ask_possible(scope, player, &tested)
    } else {
        return Ok(false);
    };
    let extent = std::mem::replace(&mut scope.extent, Extent::Branch);
    // Only one option runs, so each can create the same ability: "when you
    // do, ..." after either of two actions is one ability.
    let outer = scope.scheduled.take();
    let mut created = None;
    let lowered = lowering.field("options", |lowering| {
        options
            .iter()
            .enumerate()
            .try_fold(true, |waits, (number, option)| {
                let value = scope
                    .emitter
                    .constant(i64::try_from(number).unwrap_or(i64::MAX));
                let taken = scope.emitter.register(ValueType::Bool);
                scope.emitter.push(Operation::CompareInt {
                    out: taken,
                    left: chosen,
                    right: value,
                    comparison: IntegerComparison::Equal,
                });
                let operations = lowering.at(PathStep::Index(number), |lowering| {
                    flow::branch(lowering, scope, "option", option)
                })?;
                if let Some(part) = scope.scheduled.take() {
                    if outer.is_some() || created.as_ref().is_some_and(|one| *one != part) {
                        return Err(lowering.refuse(
                            "Instruction",
                            option,
                            NodeCapability::Engine("second created ability"),
                        ));
                    }
                    created = Some(part);
                }
                // A tested option found the objects that it waits for. A
                // villainous option can be impossible, and a choice of no
                // object finishes without a wait.
                let possible = any
                    || tested[number].is_some()
                    || reveals_for_a_card(option)
                    || declinable(options) && pays_mana(decider, option)
                    || operations.iter().all(waits_only_where_possible);
                scope
                    .emitter
                    .push(flow::conditional(taken, false, operations, Vec::new()));
                Ok(waits && possible)
            })
    });
    scope.extent = extent;
    scope.scheduled = outer.or(created);
    lowered
}

/// Offer the numbers of the options and return the register of the answer.
pub(super) fn ask(scope: &mut Scope, player: Register, count: u8) -> Register {
    let size = scope.emitter.constant(i64::from(count));
    ask_from(
        scope,
        player,
        (SelectorKind::BranchOptions, vec![size]),
        u16::from(count),
    )
}

/// Offer the numbers of the options that pass their tests, and return the
/// register of the answer. When none passes, nothing is asked and the answer
/// names no option.
pub(super) fn ask_possible(
    scope: &mut Scope,
    player: Register,
    tested: &[Option<Register>],
) -> Register {
    let inputs = tested
        .iter()
        .map(|test| {
            test.unwrap_or_else(|| {
                let always = scope.emitter.register(ValueType::Bool);
                scope.emitter.push(Operation::ConstBool {
                    out: always,
                    value: true,
                });
                always
            })
        })
        .gather::<Vec<_>>();
    ask_from(
        scope,
        player,
        (SelectorKind::PossibleBranchOptions, inputs),
        u16::try_from(tested.len()).unwrap_or(u16::MAX),
    )
}

fn ask_from(
    scope: &mut Scope,
    player: Register,
    (selector, inputs): (SelectorKind, Vec<Register>),
    count: u16,
) -> Register {
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let chosen = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector,
        inputs,
        maximum: count,
    });
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.push(Operation::Choose {
        out: chosen,
        player,
        options,
        kind: DecisionKind::Branch,
        continuation_slot,
        maximum: 1,
    });
    chosen
}

/// Whether a player can always do what the option says. A payment, a sacrifice,
/// a discard and a counter removal can be impossible, so only the operations
/// below pass. An object that the option chooses is found by its waits.
fn always_possible(option: &ir::Program) -> bool {
    option.instructions.iter().all(|instruction| {
        matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateTokens { .. }
                    | ir::Operation::SetTapped { .. }
                    | ir::Operation::CreateContinuousEffect { .. }
                    | ir::Operation::GainLife { .. }
                    | ir::Operation::LoseLife { .. }
                    | ir::Operation::DealDamage { .. }
                    | ir::Operation::Draw { .. }
                    | ir::Operation::Move { .. }
                    | ir::Operation::Scry { .. }
                    | ir::Operation::Surveil { .. }
                    | ir::Operation::AddMana { .. }
                    | ir::Operation::Destroy {
                        objects: ir::ObjectSet::Zone { .. },
                        ..
                    },
                ..
            }
        ) || matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::PutCounters { placements },
                ..
            } if placements.iter().all(|placement| placement.selection.is_none())
        )
    })
}

/// A wait that chooses objects can have none to choose. An order of the top
/// cards is possible with any number of them.
fn waits_only_where_possible(operation: &Operation) -> bool {
    vizier_rules::choice_prefix::completes(operation)
        || matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                ..
            }
        )
        || matches!(operation, Operation::If { then_operations, else_operations, .. }
            if then_operations.iter().chain(else_operations).all(waits_only_where_possible))
}
