//! Mana payments that the engine offers while a spell or ability resolves
//! (rules 101.4, 107.1b, 118.12, 118.12a and 608.2h).

use vizier_rules::{ActionKind, Operation};

use super::CompilePath;
use super::tests::probe_source;
use crate::{CompiledCard, OracleGrammarCompiler, default_ruleset};

fn compiled(type_line: &str, text: &str) -> CompiledCard {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let rules = default_ruleset().unwrap();
    let mut source = probe_source(type_line, text);
    if type_line.starts_with("Creature") {
        source.power = Some("1".into());
        source.toughness = Some("1".into());
    }
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

fn counter_payments(operations: &[Operation]) -> usize {
    operations
        .iter()
        .map(|operation| {
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                return counter_payments(then_operations) + counter_payments(else_operations);
            }
            usize::from(matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CounterTargetUnlessControllerPays,
                    ..
                }
            ))
        })
        .sum()
}

#[test]
fn a_counter_payment_reads_its_amount_on_resolution() {
    for text in [
        "Counter target spell unless its controller pays {1} for each card in your graveyard.",
        "Counter target spell unless its controller pays {2} plus an additional {1} for each artifact you control.",
        "Counter target spell unless its controller pays {X}, where X is the greatest power among creatures you control.",
    ] {
        let card = compiled("Instant", text);
        let operations = &card.abilities[0].program.operations;
        assert_eq!(counter_payments(operations), 1, "{text}");
        // The program computes the amount operand. It is not a printed
        // constant.
        let amount = operations
            .iter()
            .find_map(|operation| {
                let Operation::ApplyAction {
                    kind: ActionKind::CounterTargetUnlessControllerPays,
                    inputs,
                    ..
                } = operation
                else {
                    return None;
                };
                inputs.get(1).copied()
            })
            .unwrap();
        assert!(
            !operations.iter().any(|operation| matches!(
                operation,
                Operation::ConstInt { out, .. } if *out == amount
            )),
            "{text}: {operations:?}"
        );
    }
    // An independent instruction follows the payment in the same program.
    let card = compiled(
        "Instant",
        "Counter target spell unless its controller pays {1} for each card in your graveyard. You gain 1 life.",
    );
    let operations = &card.abilities[0].program.operations;
    let paid = operations
        .iter()
        .position(|operation| matches!(operation, Operation::PayCost { .. }));
    let gained = operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::LifeChange,
                ..
            }
        )
    });
    assert!(paid.is_some() && paid < gained, "{operations:?}");
}

#[test]
fn a_counter_payment_lowers_in_both_branches() {
    let card = compiled(
        "Instant",
        "Counter target spell unless its controller pays {1}. If you control a creature with flying, counter that spell unless its controller pays {4} instead.",
    );
    assert_eq!(counter_payments(&card.abilities[0].program.operations), 2);
    // The draw is an earlier instruction, so the program pays in its
    // instructions (rules 118.12 and 608.2c).
    let card = compiled(
        "Instant",
        "Draw a card. Counter target spell unless its controller pays {1}.",
    );
    let program = &card.abilities[0].program;
    assert_eq!(counter_payments(&program.operations), 0);
    assert!(
        vizier_rules::choice_prefix::staged_sequence(program),
        "{program:?}"
    );
}

#[test]
fn surveil_before_a_counted_payment_rebuilds_the_target_and_amount() {
    use vizier_rules::{QueryKind, choice_prefix};

    let card = compiled(
        "Instant",
        "Choose target spell. Surveil 2, then counter the chosen spell unless its controller pays {1} for each card in your graveyard.",
    );
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.targets.len(), 1);
    assert!(ability.spec.resolution_payment.is_none());
    let program = &ability.program;
    let ops = &program.operations;
    assert_eq!(counter_payments(ops), 0);
    assert_eq!(choice_prefix::staged_gap(program), None);
    let positions = choice_prefix::waiting_positions(program).unwrap();
    let [look, payment] = positions.as_slice() else {
        panic!("{program:?}");
    };
    assert!(matches!(
        ops[look.at],
        Operation::ApplyAction {
            kind: ActionKind::ReorderRegionTop,
            ..
        }
    ));
    let Operation::PayCost { out, cost, payer } = &ops[payment.at] else {
        panic!("{program:?}");
    };
    assert!(!cost.mandatory && cost.symbols.is_empty());
    let amount = cost.generic.unwrap();
    let count = ops
        .iter()
        .position(|op| {
            matches!(op, Operation::Query {
            out, kind: QueryKind::ObjectSetSize, ..
        } if *out == amount)
        })
        .unwrap();
    assert!(look.at < count && count < payment.at);

    let validation = ops
        .iter()
        .position(|op| matches!(op, Operation::ValidateTarget { .. }))
        .unwrap();
    let Operation::ValidateTarget { target, .. } = ops[validation] else {
        unreachable!();
    };
    assert!(validation < look.at);
    let first = choice_prefix::staged_choice(program, look).unwrap();
    let second = choice_prefix::staged_choice(program, payment).unwrap();
    assert!(first.targets.contains(&target.index));
    assert!(second.targets.contains(&target.index));
    assert!(!second.replay[0].contains(&look.at));
    assert!(second.replay[0].contains(&count));
    assert!(second.replay[0].iter().any(|&index| matches!(
        &ops[index],
        Operation::Query { out, kind: QueryKind::TargetController, inputs }
            if out == payer && inputs.as_slice() == [target]
    )));
    assert!(ops.iter().any(|op| matches!(
        op,
        Operation::If { condition, then_operations, else_operations }
            if condition == out && then_operations.is_empty()
                && else_operations.iter().any(|step| matches!(
                    step,
                    Operation::ApplyAction { kind: ActionKind::CounterStackObject, inputs, .. }
                        if inputs.as_slice() == [target]
                ))
    )));

    // The same operands cannot defer the legality check until after the look.
    let mut late = program.clone();
    let check = late.operations.remove(validation);
    late.operations.insert(look.at, check);
    assert_eq!(
        choice_prefix::staged_gap(&late),
        Some(choice_prefix::StagedGap::LaterTarget)
    );
}

#[test]
fn a_targeted_trigger_offers_its_payment() {
    let card = compiled(
        "Enchantment",
        "Whenever a player casts a black spell, you may pay {1}. If you do, target player loses 1 life.",
    );
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.targets.len(), 1);
    let payment = ability.spec.resolution_payment.as_ref().unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
}

/// How often the first program reads the size of the set of payers. An offer
/// that ends at the first payer reads it before each offer too.
fn payer_reads(card: &CompiledCard) -> usize {
    format!("{:?}", card.abilities[0].program)
        .matches("PlayerSetSize")
        .count()
}

#[test]
fn an_activated_ability_asks_any_player() {
    let card = compiled(
        "Creature — Zombie",
        "{B}: This creature gets +1/+1 until end of turn unless any player pays {2}.",
    );
    // The program offers the payment to every player and reads the payers once,
    // after the last offer.
    assert!(card.abilities[0].spec.resolution_payment.is_none());
    assert_eq!(payer_reads(&card), 1);
    // A triggered ability that only sacrifices its source unless a player pays
    // has a payment record.
    let card = compiled(
        "Enchantment",
        "At the beginning of your upkeep, sacrifice this enchantment unless any player pays {2}.",
    );
    let payment = card.abilities[0].spec.resolution_payment.as_ref().unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::AnyPlayer);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    // A spell makes the same offers.
    let text = "Target creature gets +1/+1 until end of turn. That creature gets an additional +4/+4 until end of turn unless any player pays {2}.";
    let card = compiled("Instant", text);
    assert!(
        card.abilities[0].spec.resolution_payment.is_none(),
        "{text}"
    );
    assert_eq!(payer_reads(&card), 1);
    // The record of the triggered form takes generic mana only.
    let text =
        "At the beginning of your upkeep, sacrifice this enchantment unless any player pays {U}.";
    let audit = OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&probe_source("Enchantment", text));
    assert!(
        format!("{audit:?}").contains("any-player payment mana"),
        "{text}: {audit:?}"
    );
}
