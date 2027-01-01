//! A later instruction reads an object that an earlier part made known
//! (rules 400.7, 608.2h and 608.2c).

use vizier_rules::{ActionKind, Operation, SelectorKind};

use super::CompilePath;

/// Every operation of every program of a printed card.
fn operations(type_line: &str, text: &str) -> Result<Vec<Operation>, String> {
    fn visit(operations: &[Operation], out: &mut Vec<Operation>) {
        for operation in operations {
            out.push(operation.clone());
            for block in vizier_rules::register_flow::blocks(operation) {
                visit(block, out);
            }
        }
    }
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path != CompilePath::Node {
        return Err(format!("{path:?}: {result:?}"));
    }
    let card = result.map_err(|error| format!("{error:?}"))?;
    let mut out = Vec::new();
    for ability in &card.abilities {
        visit(&ability.program.operations, &mut out);
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(out)
}

fn loads(operations: &[Operation], tag: u16) -> bool {
    operations.iter().any(|operation| {
        matches!(operation, Operation::LoadCapture { capture_tag, .. } if *capture_tag == tag)
    })
}

#[test]
fn a_paid_sacrifice_is_read_as_it_last_existed() {
    let read = operations(
        "Creature",
        "Whenever this creature attacks, you may sacrifice another creature. If you do, put a number of +1/+1 counters on this creature equal to the sacrificed creature's power.",
    )
    .unwrap();
    assert!(loads(&read, vizier_rules::SACRIFICED_OBJECTS_CAPTURE));
}

#[test]
fn a_paid_discard_is_read_after_a_mana_part() {
    let read = operations(
        "Creature",
        "Whenever this creature attacks, you may pay {1}{R} and discard a card. If you do, this creature deals damage to target creature or planeswalker equal to the discarded card's mana value.",
    )
    .unwrap();
    assert!(loads(&read, vizier_rules::DISCARDED_CARDS_CAPTURE));
}

#[test]
fn a_payment_that_no_instruction_reads_records_nothing() {
    let read = operations(
        "Creature",
        "Whenever this creature attacks, you may sacrifice another creature. If you do, draw a card.",
    )
    .unwrap();
    assert!(!loads(&read, vizier_rules::SACRIFICED_OBJECTS_CAPTURE));
}

#[test]
fn one_players_sacrifice_is_filtered_by_their_control() {
    let read = operations(
        "Sorcery",
        "Each player sacrifices a creature of their choice. If you sacrificed a creature this way, draw a card.",
    )
    .unwrap();
    assert!(read.iter().any(|operation| matches!(
        operation,
        Operation::Select {
            selector: SelectorKind::ObjectsInSetControlledByPlayer,
            ..
        }
    )));
}

#[test]
fn who_discarded_is_known_before_the_discard() {
    // A player discards exactly when their hand has a card (rule 609.3), so
    // no record of the cards is read, whatever zone they reach (rule 701.9c).
    let read = operations(
        "Creature",
        "When this creature enters, each player discards a card. If you discarded a card this way, draw a card.",
    )
    .unwrap();
    assert!(read.iter().any(|operation| matches!(
        operation,
        Operation::Capture {
            capture_tag: vizier_rules::GATHERED_PLAYERS_CAPTURE,
            ..
        }
    )));
    assert!(read.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: vizier_rules::QueryKind::PlayerInSet,
            ..
        }
    )));
}

#[test]
fn the_new_object_of_a_paid_move_is_read() {
    operations(
        "Creature",
        "{1}{G}, {T}: You may put a creature card from your hand onto the battlefield. If it's a Wolf or Werewolf, untap this creature. Activate only as a sorcery.",
    )
    .unwrap();
}

#[test]
fn a_casting_cost_of_one_chosen_object_supplies_a_filtered_read() {
    for text in [
        "As an additional cost to cast this spell, discard a card.\nDraw two cards. If the discarded card wasn't a land card, Node Probe deals 2 damage to each opponent.",
        "As an additional cost to cast this spell, sacrifice a permanent.\nNode Probe deals 4 damage to any target. If the sacrificed permanent was an artifact, you gain 4 life.",
        "As an additional cost to cast this spell, sacrifice an artifact.\nCreate two tapped Powerstone tokens. If the sacrificed artifact was legendary, draw a card.",
    ] {
        operations("Sorcery", text).unwrap();
    }
}

#[test]
fn a_random_discard_cost_reads_the_performed_cards_color_count() {
    let steps = operations(
        "Creature",
        "{2}{R}, Discard a card at random: This creature deals 2 damage to any target. If the discarded card was multicolored, this creature deals 4 damage instead.",
    )
    .unwrap();
    assert!(steps.iter().any(|step| matches!(
        step,
        Operation::SelectMatching {
            predicate: vizier_rules::ObjectPredicate::Compare {
                number: vizier_rules::ObjectNumber::ColorCount,
                value: 1,
                ..
            },
            maximum: 1,
            ..
        }
    )));
}

#[test]
fn a_delayed_trigger_keeps_the_new_object_of_a_payment() {
    let steps = operations(
        "Enchantment",
        "Whenever a player cycles a card, you may exile target creature. If you do, return that card to the battlefield under its owner's control at the beginning of the next end step.",
    )
    .unwrap();
    assert!(
        steps.iter().any(|step| matches!(
            step,
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                ..
            }
        )),
        "{steps:?}"
    );
}

#[test]
fn a_delayed_trigger_sacrifices_what_a_payment_put_in_while_it_is_there() {
    let steps = operations(
        "Enchantment",
        "{R}: You may put a creature card from your hand onto the battlefield. That creature gains haste. Sacrifice the creature at the beginning of the next end step.",
    )
    .unwrap();
    assert!(
        steps.iter().any(|step| matches!(
            step,
            Operation::Select {
                selector: SelectorKind::PresentObjects,
                ..
            }
        )),
        "{steps:?}"
    );
}

#[test]
fn a_delayed_trigger_does_not_read_a_paid_object_as_it_was() {
    let refused = operations(
        "Creature",
        "Whenever this creature attacks, you may sacrifice another creature. If you do, you gain life equal to the sacrificed creature's toughness at the beginning of the next end step.",
    );
    assert!(refused.is_err(), "{refused:?}");
}
