//! Mana that a program adds as it resolves: the kinds that a player chooses
//! then (rule 608.2d), computed fixed kinds, and mana that stays past a step
//! (rule 106.4).

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, DecisionKind, Operation, Register, SelectorKind, ValueType,
};

use super::super::bindings::{Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{operation, values, vocabulary};
use super::{add, bounded, mana_choice, one_unit};
use crate::ManaColor;

/// Whether the mana is added as an instruction of a program. A spell and a
/// triggered ability resolve their choices. So does an activated ability that
/// is no mana ability, because it uses the stack (rule 605.1a).
pub(super) fn resolves(lowering: &Lowering, scope: &Scope) -> bool {
    match scope.resolution {
        Resolution::Spell | Resolution::Triggered => true,
        Resolution::Activated => lowering.stack_activation || scope.bindings.announces(),
        Resolution::Other => scope.spell_mode || scope.triggered_mode,
    }
}

/// Some colors, the amount of mana, and whether each mana has its own color.
pub(super) struct Choice<'a> {
    pub(super) colors: Vec<ManaColor>,
    pub(super) amount: &'a ir::Expr,
    pub(super) each: bool,
}

pub(super) fn choice(production: &ir::ManaProduction) -> Option<Choice<'_>> {
    const ONE: &ir::Expr = &ir::Expr::Constant(1);
    if let ir::ManaProduction::ChooseOne(options) = production {
        return Some(Choice {
            colors: mana_choice::colors(options)?,
            amount: ONE,
            each: false,
        });
    }
    let ir::ManaProduction::Repeat {
        amount,
        production,
        choice,
    } = production
    else {
        return None;
    };
    let ir::ManaProduction::ChooseOne(options) = production.as_ref() else {
        return None;
    };
    Some(Choice {
        colors: mana_choice::colors(options)?,
        amount,
        each: matches!(choice, ir::ManaChoiceTiming::EachUnit),
    })
}

/// Ask for the color or colors, then add the mana. All choices come first, so
/// no mana is in the pool between two of them. The work is linear in the
/// constant number of choices.
pub(super) fn lower_choice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    choice: &Choice<'_>,
    lifetime: Option<vizier_rules::ResourceLifetime>,
) -> Lowered<()> {
    let lifetime = lifetime.map(|lifetime| scope.emitter.constant(i64::from(lifetime.tag())));
    if choice.each {
        let units = if let ir::Expr::Constant(amount) = choice.amount {
            bounded(*amount)
        } else {
            None
        };
        let Some(units) = units else {
            // Only the number of each color matters: the mana is added at
            // once.
            if lifetime.is_none() {
                return split(lowering, scope, player, &choice.colors, choice.amount);
            }
            return Err(lowering.refuse(
                "Expr",
                choice.amount,
                NodeCapability::Engine("a color choice for each mana of a computed amount"),
            ));
        };
        let colors = (0..units)
            .map(|_| ask_color(scope, player, &choice.colors))
            .collect::<Vec<_>>();
        for color in colors {
            let one = scope.emitter.constant(1);
            produce(scope, [player, color, one], lifetime, 1);
        }
        return Ok(());
    }
    // Addition is commutative; emit a measured value before a fixed
    // increment to retain the established executable data flow.
    let normalized = if let ir::Expr::Add(left, right) = choice.amount
        && matches!(left.as_ref(), ir::Expr::Constant(_))
        && !matches!(right.as_ref(), ir::Expr::Constant(_))
    {
        Some(ir::Expr::Add(right.clone(), left.clone()))
    } else {
        None
    };
    let count = lowering.field("amount", |lowering| {
        values::nonnegative(
            lowering,
            scope,
            normalized.as_ref().unwrap_or(choice.amount),
        )
    })?;
    // The one-decision continuation of kept mana reads its constant bound.
    let bound = match (lifetime, choice.amount) {
        (Some(_), ir::Expr::Constant(amount)) => bounded(*amount).unwrap_or(1),
        (Some(_) | None, _) => 1,
    };
    let color = ask_color(scope, player, &choice.colors);
    produce(scope, [player, color, count], lifetime, bound);
    Ok(())
}

/// `player` divides a computed number of mana among the colors: how much is
/// of each color but the last, which takes the rest (rule 106.4). Each number
/// is chosen before any mana is added.
fn split(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    colors: &[ManaColor],
    amount: &ir::Expr,
) -> Lowered<()> {
    let mut rest = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, amount)
    })?;
    let mut numbers = Vec::with_capacity(colors.len());
    for _ in 1..colors.len() {
        let chosen = operation::counted_number(scope, rest);
        let left = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedSubtract {
            out: left,
            left: rest,
            right: chosen,
        });
        numbers.push(chosen);
        rest = left;
    }
    numbers.push(rest);
    for (&color, number) in colors.iter().zip(numbers) {
        let kind = scope.emitter.constant(crate::compiler_mana::mana_kind_tag(
            crate::catalog_builder::mana_color_kind(color),
        ));
        add(scope, player, kind, number);
    }
    Ok(())
}

fn produce(scope: &mut Scope, inputs: [Register; 3], lifetime: Option<Register>, bound: u16) {
    let inputs = inputs.into_iter().chain(lifetime).collect();
    operation::apply(scope, ActionKind::ProduceColoredMana, inputs, bound);
}

/// `player` names one of `colors` as the program resolves.
fn ask_color(scope: &mut Scope, player: Register, colors: &[ManaColor]) -> Register {
    let mask = (colors.len() < ManaColor::ALL.len()).then(|| {
        let mask = ManaColor::ALL
            .iter()
            .enumerate()
            .filter(|(_, color)| colors.contains(color))
            .fold(0_i64, |mask, (place, _)| mask | 1 << place);
        scope.emitter.constant(mask)
    });
    let selector = if mask.is_some() {
        SelectorKind::ColorSubsetOptions
    } else {
        SelectorKind::ColorOptions
    };
    select_color(scope, player, selector, mask)
}

fn select_color(
    scope: &mut Scope,
    player: Register,
    selector: SelectorKind,
    operand: Option<Register>,
) -> Register {
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: options,
        selector,
        inputs: operand.into_iter().collect(),
        maximum: 5,
    });
    let color = scope.emitter.register(ValueType::Color);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Choose {
        out: color,
        player,
        options,
        kind: DecisionKind::Color,
        continuation_slot,
        maximum: 1,
    });
    color
}

/// Bind "other color" only to a single color chosen for the preceding
/// part of the same addition. Both choices precede either credit (608.2d).
pub(super) fn distinct_parts(
    scope: &mut Scope,
    player: Register,
    parts: &[ir::ManaProduction],
) -> bool {
    let [
        first,
        ir::ManaProduction::Repeat {
            amount: ir::Expr::Constant(second_count),
            choice: ir::ManaChoiceTiming::Once,
            production,
        },
    ] = parts
    else {
        return false;
    };
    let Some(Choice {
        colors,
        amount: ir::Expr::Constant(first_count),
        each: false,
    }) = choice(first)
    else {
        return false;
    };
    if !matches!(production.as_ref(), ir::ManaProduction::OtherColor)
        || bounded(*first_count).is_none()
        || bounded(*second_count).is_none()
    {
        return false;
    }
    let first_count = scope.emitter.constant(*first_count);
    let second_count = scope.emitter.constant(*second_count);
    let first = ask_color(scope, player, &colors);
    let other = select_color(scope, player, SelectorKind::ColorOptions, Some(first));
    produce(scope, [player, first, first_count], None, 1);
    produce(scope, [player, other, second_count], None, 1);
    true
}

/// A computed number of one fixed kind, or of one kind times a fixed number:
/// "add {C}{C} for each card revealed this way".
pub(super) struct Multiple<'a> {
    color: &'a ir::ManaColor,
    times: i64,
    amount: &'a ir::Expr,
}

/// The kind and number of a fixed part, "{C}{C}" or "{G}".
pub(super) fn uniform(production: &ir::ManaProduction) -> Option<(&ir::ManaColor, i64)> {
    if let ir::ManaProduction::Amount {
        color,
        amount: ir::Expr::Constant(amount @ 1..),
    } = production
    {
        return Some((color, *amount));
    }
    let ir::ManaProduction::All(parts) = production else {
        return None;
    };
    let (first, rest) = parts.split_first()?;
    let (color, mut total) = uniform(first)?;
    for part in rest {
        let (next, amount) = uniform(part)?;
        if next != color {
            return None;
        }
        total = total.checked_add(amount)?;
    }
    Some((color, total))
}

/// A repetition of one printed kind has no choice, whatever its timing.
pub(super) fn multiplied(production: &ir::ManaProduction) -> Option<Multiple<'_>> {
    let ir::ManaProduction::Repeat {
        amount,
        production,
        choice: _,
    } = production
    else {
        return None;
    };
    let (color, times) = uniform(production)?;
    // A color that nothing prints has its own owner.
    (!matches!(color, ir::ManaColor::Chosen)).then_some(Multiple {
        color,
        times,
        amount,
    })
}

pub(super) fn fixed_multiple(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    multiple: &Multiple<'_>,
) -> Lowered<()> {
    fixed(lowering, scope, player, multiple, None)
}

/// One `AddResource` of one kind: the amount times the printed number.
fn fixed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    multiple: &Multiple<'_>,
    lifetime: Option<Register>,
) -> Lowered<()> {
    let kind = lowering.field("color", |lowering| {
        vocabulary::mana_kind(lowering, multiple.color)
    })?;
    let kind = scope
        .emitter
        .constant(crate::compiler_mana::mana_kind_tag(kind));
    let mut count = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, multiple.amount)
    })?;
    if multiple.times > 1 {
        let times = scope.emitter.constant(multiple.times);
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedMultiply {
            out,
            left: count,
            right: times,
        });
        count = out;
    }
    if let Some(lifetime) = lifetime {
        operation::apply(
            scope,
            ActionKind::AddResource,
            vec![player, kind, count, lifetime],
            1,
        );
    } else {
        add(scope, player, kind, count);
    }
    Ok(())
}

/// The part as a number of one kind.
fn part(production: &ir::ManaProduction) -> Option<Multiple<'_>> {
    if let ir::ManaProduction::Amount { color, amount } = production {
        return Some(Multiple {
            color,
            times: 1,
            amount,
        });
    }
    multiplied(production)
}

/// A combination with a computed part, "{U} for each and {R} for each".
pub(super) fn computed_parts(parts: &[ir::ManaProduction]) -> bool {
    parts.iter().all(|one| part(one).is_some())
        && parts
            .iter()
            .any(|one| part(one).is_some_and(|one| !matches!(one.amount, ir::Expr::Constant(_))))
}

/// Each part adds its own count, in printed order.
pub(super) fn fixed_parts(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    parts: &[ir::ManaProduction],
) -> Lowered<()> {
    for production in parts {
        let Some(one) = part(production) else {
            return Err(lowering.refuse(
                "ManaProduction",
                production,
                NodeCapability::Engine("this production within a combination"),
            ));
        };
        fixed(lowering, scope, player, &one, None)?;
    }
    Ok(())
}

/// Splits a printed "you don't lose this mana" from what the mana can be
/// spent on. An attack trigger resolves in the combat phase, so mana that
/// lasts until end of combat lasts until that phase ends (rule 500.4).
pub(super) fn kept<'a>(
    lowering: &Lowering,
    restriction: Option<&'a ir::ManaUse>,
) -> (
    Option<&'a ir::ManaUse>,
    Option<vizier_rules::ResourceLifetime>,
) {
    let lifetime = |part: &ir::ManaUse| {
        if matches!(part, ir::ManaUse::Persists(ir::Duration::EndOfTurn)) {
            Some(vizier_rules::ResourceLifetime::Turn)
        } else {
            (lowering.attack_trigger
                && matches!(part, ir::ManaUse::Persists(ir::Duration::EndOfCombat)))
            .then_some(vizier_rules::ResourceLifetime::Phase)
        }
    };
    let Some(restriction) = restriction else {
        return (None, None);
    };
    if let Some(kept) = lifetime(restriction) {
        return (None, Some(kept));
    }
    if let ir::ManaUse::All(parts) = restriction
        && let [first, second] = parts.as_slice()
    {
        if let Some(kept) = lifetime(second) {
            return (Some(first), Some(kept));
        }
        if let Some(kept) = lifetime(first) {
            return (Some(second), Some(kept));
        }
    }
    (Some(restriction), None)
}

/// Kept units carry their lifetime on the resource action itself, not in the
/// activation's spending restriction (rules 106.4 and 106.6).
pub(super) fn turn_lived(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    mana: &ir::ManaProduction,
    kept: vizier_rules::ResourceLifetime,
) -> Lowered<()> {
    // A spell and an ability on the stack add their mana as they resolve. A
    // mana ability is read by the payment owner, which has no lifetime for
    // its units.
    if !resolves(lowering, scope) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("kept mana from an activated ability"),
        ));
    }
    let player = lowering.field("players", |lowering| {
        super::super::players::lower_single_player(lowering, scope, players)
    })?;
    scope.mana_productions = scope.mana_productions.saturating_add(1);
    if let Some(choice) = choice(mana) {
        return lowering.field("mana", |lowering| {
            lower_choice(lowering, scope, player, &choice, Some(kept))
        });
    }
    // "{R}{R}{R}{G}{G}{G}" is one addition for each printed part.
    let parts: &[ir::ManaProduction] = if let ir::ManaProduction::All(parts) = mana {
        parts
    } else {
        std::slice::from_ref(mana)
    };
    for production in parts {
        let one = part(production).or_else(|| {
            let ir::ManaProduction::Repeat {
                amount,
                production,
                choice: _,
            } = production
            else {
                return None;
            };
            Some(Multiple {
                color: one_unit(production)?,
                times: 1,
                amount,
            })
        });
        let Some(one) = one else {
            return Err(lowering.refuse(
                "ManaProduction",
                production,
                NodeCapability::Engine("this production of kept mana"),
            ));
        };
        let lifetime = scope.emitter.constant(i64::from(kept.tag()));
        lowering.field("mana", |lowering| {
            fixed(lowering, scope, player, &one, Some(lifetime))?;
            // A mana ability resolves at once (rule 605.3b), so its count would
            // not see a counter change of the same ability.
            if scope.resolution == Resolution::Activated && scope.counts_after_change {
                return Err(lowering.refuse(
                    "Expr",
                    one.amount,
                    NodeCapability::Engine("count after counter change"),
                ));
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// Whether an instruction of the body draws a card. Such an ability is no mana
/// ability (rule 605.1a), and its choices wait for its resolution. A body with
/// another library move that this does not see keeps the form of a mana
/// ability, which the frame then refuses.
pub(in crate::oracle_node) fn moves_library_card(program: &ir::Program) -> bool {
    program.instructions.iter().any(|instruction| {
        if let ir::Instruction::Effect { operation, .. } = instruction {
            matches!(operation, ir::Operation::Draw { .. })
        } else if let ir::Instruction::Group(body) | ir::Instruction::Optional { body, .. } =
            instruction
        {
            moves_library_card(body)
        } else if let ir::Instruction::If {
            then, otherwise, ..
        } = instruction
        {
            moves_library_card(then) || moves_library_card(otherwise)
        } else {
            false
        }
    })
}

#[test]
fn other_color_binds_one_choice_in_the_same_mana_addition() {
    use ir::ManaChoiceTiming::{EachUnit, Once};
    use ir::ManaProduction::{Amount, ChooseOne, OtherColor, Repeat};

    let unit = |color| Amount {
        color,
        amount: ir::Expr::Constant(1),
    };
    let first = ChooseOne(vec![unit(ir::ManaColor::Blue), unit(ir::ManaColor::Green)]);
    let repeat = |production, count, choice| Repeat {
        production: Box::new(production),
        amount: ir::Expr::Constant(count),
        choice,
    };
    let other = repeat(OtherColor, 3, Once);
    let mut scope = Scope::default();
    let player = scope.controller();
    for parts in [
        vec![other.clone()],
        vec![other.clone(), first.clone()],
        vec![repeat(first.clone(), 2, EachUnit), other.clone()],
        vec![first.clone(), repeat(OtherColor, 3, EachUnit)],
        vec![first.clone(), repeat(OtherColor, 0, Once)],
        vec![first.clone(), other.clone(), other.clone()],
    ] {
        assert!(!distinct_parts(&mut scope, player, &parts));
    }
    assert!(distinct_parts(&mut scope, player, &[first, other]));
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(vizier_rules::choice_prefix::staged_sequence(&program));
    let [
        Operation::ConstInt { value: 1, out: one },
        Operation::ConstInt {
            value: 3,
            out: three,
        },
        Operation::ConstInt { value: 0b10010, .. },
        Operation::Select {
            selector: SelectorKind::ColorSubsetOptions,
            ..
        },
        Operation::Choose { out: first, .. },
        Operation::Select {
            selector: SelectorKind::ColorOptions,
            inputs: except,
            ..
        },
        Operation::Choose { out: other, .. },
        Operation::ApplyAction {
            kind: ActionKind::ProduceColoredMana,
            inputs: a,
            ..
        },
        Operation::ApplyAction {
            kind: ActionKind::ProduceColoredMana,
            inputs: b,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("both distinct questions must precede either production")
    };
    assert_eq!(except.as_slice(), [*first]);
    assert_eq!(a.as_slice(), [player, *first, *one]);
    assert_eq!(b.as_slice(), [player, *other, *three]);
}
