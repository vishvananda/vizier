//! "Cards exiled with this" reads one record, and refuses where the record or
//! the read would be incomplete.

use crate::oracle_node::{CompilePath, tests::probe_source};
use vizier_rules::{Operation, ProposalKind, Register, SelectorKind, ValueType};

use crate::gather::Gather as _;

const WRITER: &str = "{T}: Exile target creature.";
const READER: &str = "{2}, {T}: Return all cards exiled with this artifact to their owners' hands.";

fn compiles(type_line: &str, text: &str) -> Option<crate::CompiledCard> {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    let card = result.ok();
    if card.is_some() {
        assert_eq!(path, CompilePath::Node, "{text}");
    }
    card
}

#[test]
fn departure_reads_only_the_owner_of_a_single_entry_exile() {
    let entry =
        "When this artifact enters, exile up to one target creature with toughness 5 or less.";
    let leave =
        "When this artifact leaves the battlefield, the exiled card's owner manifests dread.";
    let linked = compiles("Artifact", &format!("{entry}\n{leave}")).unwrap();
    assert_eq!(reads_record(&linked), 1);
    assert_eq!(reads_record(&compiles("Artifact", entry).unwrap()), 0);
    assert!(compiles("Artifact", leave).is_none());
    assert!(compiles("Artifact", &format!("{entry}\n{entry}\n{leave}")).is_none());
    let reader = &linked.abilities[1].program;
    assert!(vizier_rules::choice_prefix::staged_sequence(reader));
    assert!(reader.operations.iter().any(|operation| matches!(operation,
        Operation::ApplyAction {
            kind: vizier_rules::ActionKind::CompleteManifestDread,
            inputs,
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            ..
        } if inputs.iter().map(|r| r.value_type).eq([ValueType::PlayerSet, ValueType::ObjectSet])
    )));
    let owners = reader.operations.iter().find_map(|operation| {
        if let Operation::ForEach {
            item,
            operations,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            ..
        } = operation
            && item.value_type == ValueType::Player
        {
            return Some((*item, operations));
        }
        None
    });
    let (owner, visit) = owners.expect("one bounded player loop");
    assert!(visit.iter().any(|op| matches!(op,
        Operation::Select { selector: SelectorKind::ObjectsInSetOwnedByPlayer, inputs, .. }
            if inputs.last() == Some(&owner)
    )));
    assert!(visit.iter().any(|op| matches!(op,
        Operation::If { then_operations, .. } if then_operations.iter().any(|step| matches!(step,
            Operation::ApplyAction {
                kind: vizier_rules::ActionKind::BindLibrarySelection, inputs, ..
            } if inputs.first() == Some(&owner) && inputs.last() == Some(&owner)
        ))
    )));
}

fn reads_record(card: &crate::CompiledCard) -> usize {
    card.abilities
        .iter()
        .filter(|ability| vizier_content_magic::reads_exile_record(&ability.program))
        .count()
}

#[test]
fn a_return_of_the_cards_exiled_with_the_source_reads_the_record() {
    let text = format!("{WRITER}\n{READER}");
    let card = compiles("Artifact", &text).expect("record reader");
    assert_eq!(reads_record(&card), 1);
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_described_part_of_the_record_reads_the_record() {
    // The words of Endless Sands.
    let text = format!(
        "{WRITER}\n{{2}}, {{T}}: Return each creature card exiled with this artifact to the battlefield under its owner's control."
    );
    let card = compiles("Artifact", &text).expect("filtered record reader");
    assert_eq!(reads_record(&card), 1);
}

#[test]
fn a_cost_and_a_graveyard_replacement_write_the_record_that_the_face_reads() {
    for writer in [
        "Exile a creature card from your graveyard: You gain 1 life.",
        "If a creature an opponent controls would die, exile it instead.",
    ] {
        let text = format!("{writer}\n{READER}");
        assert!(compiles("Artifact", &text).is_some(), "{text}");
    }
}

#[test]
fn a_face_whose_mana_cost_exiles_refuses_the_record() {
    let text = format!("{{T}}, Exile a creature card from your graveyard: Add {{C}}.\n{READER}");
    assert!(compiles("Artifact", &text).is_none(), "{text}");
}

#[test]
fn a_read_after_a_move_of_the_same_resolution_reads_the_record() {
    let text = "{T}: Exile target creature. Then return all cards exiled with this artifact to their owners' hands.";
    assert!(compiles("Artifact", text).is_some());
}

#[test]
fn a_record_of_another_object_refuses() {
    let text = format!(
        "{WRITER}\n{}",
        READER.replace("this artifact", "target artifact")
    );
    assert!(compiles("Artifact", &text).is_none());
}

#[test]
fn a_set_of_permanents_phases_out_as_one_group() {
    for text in [
        "Any number of target nonland permanents you control phase out.",
        "All lands you control phase out.",
    ] {
        assert!(compiles("Instant", text).is_some(), "{text}");
    }
}

#[test]
fn a_resolution_counts_hidden_cards_that_a_filter_describes() {
    let text = "You gain 1 life for each creature card in your hand.";
    assert!(compiles("Sorcery", text).is_some(), "{text}");
    let text =
        "This spell costs {1} less to cast for each artifact card in your hand.\nDraw a card.";
    assert!(compiles("Instant", text).is_none(), "{text}");
}

#[test]
fn a_union_of_the_source_a_zone_and_permanents_is_one_set() {
    let text = "{T}: Exile this artifact and each creature your opponents control.";
    assert!(compiles("Artifact", text).is_some(), "{text}");
}

/// The words of Shallow Grave and Act on Impulse.
#[test]
fn an_ordered_zone_gives_its_top_members() {
    use vizier_rules::{Operation, SelectorKind};
    let text = "Return the top creature card of your graveyard to the battlefield. That creature gains haste until end of turn. Exile it at the beginning of the next end step.";
    let card = compiles("Instant", text).expect("the top creature card of a graveyard");
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Select {
                        selector: SelectorKind::TopObjectsOfSetInRegion,
                        ..
                    }
                )
            }),
        "{:?}",
        card.abilities[0].program
    );
    let text =
        "Exile the top three cards of your library. Until end of turn, you may play those cards.";
    assert!(compiles("Sorcery", text).is_some(), "{text}");
    // Rule 608.2c: the top card is read after the earlier move left.
    let text = "When this creature dies, exile it, then return the top creature card of your graveyard to the battlefield.";
    assert!(
        compiles("Creature \u{2014} Zombie", text).is_some(),
        "{text}"
    );
}

#[test]
fn a_value_over_a_set_follows_a_committed_instruction() {
    let text = "Put a +1/+1 counter on each creature you control. Then if creatures you control have total power 10 or greater, draw a card.";
    assert!(compiles("Sorcery", text).is_some(), "{text}");
}

#[test]
fn a_mana_ability_that_tests_the_record_binds_its_player_first() {
    let text = "Imprint \u{2014} When this land enters, you may exile a colorless card with mana value 7 or greater from your hand.\n{T}: Add {C}. If a card is exiled with this land, add {C}{C} instead.\n{T}: Return the exiled card to its owner's hand.";
    let card = compiles("Land", text).expect("record test in a mana ability");
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_count_of_matching_cards_of_a_zone_tests_the_zone() {
    let text = "This creature gets +2/+2 as long as an opponent owns a card in exile.";
    assert!(
        compiles("Creature \u{2014} Spirit", text).is_some(),
        "{text}"
    );
}

#[test]
fn a_move_of_a_hidden_zone_and_another_zone_is_one_set() {
    let text = "{T}: Exile all cards from your hand and graveyard.";
    let card = compiles("Artifact", text).expect(text);
    let operations = &card.abilities[0].program.operations;
    let unions: Vec<Register> = operations
        .iter()
        .filter_map(|operation| {
            if let Operation::Select {
                out,
                selector: SelectorKind::ObjectSetUnion,
                ..
            } = operation
            {
                Some(*out)
            } else {
                None
            }
        })
        .gather();
    let [union] = unions.as_slice() else {
        panic!("{operations:?}");
    };
    // The cards of both zones move in one batch (rule 608.2h).
    assert!(
        operations.iter().any(|operation| matches!(
            operation,
            Operation::Simultaneous { operations, .. }
                if matches!(
                    operations.as_slice(),
                    [Operation::ForEach { collection, .. }] if collection == union
                )
        )),
        "{operations:?}"
    );
    // A resolving spell leaves the stack after its last instruction, so no
    // set can move it first.
    let text = "Shuffle this spell and your graveyard into their owner's library.";
    assert!(compiles("Sorcery", text).is_none(), "{text}");
}

#[test]
fn a_later_instruction_reads_the_cards_that_an_exile_moved() {
    let text = "Exile the top ten cards of your library. Put all artifact cards from among them onto the battlefield.";
    assert!(compiles("Sorcery", text).is_some(), "{text}");
}

#[test]
fn a_resolving_move_exiles_cards_face_down() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Exile the top five cards of your library face down.",
        ),
        (
            "Creature \u{2014} Construct",
            "Whenever this creature attacks, exile the top card of your library face down. (You can't look at it.)",
        ),
        (
            "Enchantment",
            "At the beginning of each opponent's upkeep, exile all cards from your hand face down.",
        ),
    ] {
        assert!(compiles(type_line, text).is_some(), "{text}");
    }
}

#[test]
fn a_look_permission_belongs_to_the_face_down_move() {
    // The words of Gustha's Scepter. The last operand of the move names the
    // player who may look at the card, or `false` (rule 406.3a).
    let viewer = |text: &str| {
        let card = compiles("Artifact", text).expect(text);
        let operations = &card.abilities[0].program.operations;
        operations
            .iter()
            .find_map(|operation| {
                if let Operation::ProposeEventWithResult {
                    kind: ProposalKind::ZoneMove,
                    inputs,
                    ..
                } = operation
                {
                    Some((inputs.get(2).copied(), inputs.get(5).copied()))
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("{operations:?}"))
    };
    let (controller, seen) = viewer(
        "{T}: Exile a card from your hand face down. You may look at it for as long as it remains exiled.",
    );
    assert!(controller.is_some());
    assert_eq!(seen, controller);
    let (_, hidden) = viewer("{T}: Exile a card from your hand face down.");
    assert_eq!(
        hidden.map(|register| register.value_type),
        Some(ValueType::Bool)
    );
}

#[test]
fn a_static_look_permission_names_a_record_or_face_down_creatures() {
    for text in [
        "{T}: Exile the top card of your library face down.\nYou may look at cards exiled with this artifact.",
        "You may look at face-down creatures you don't control any time.",
        "You may look at face-down creatures your opponents control any time.",
        "You may look at the top card of your library and at face-down creatures you don't control any time.",
    ] {
        assert!(compiles("Artifact", text).is_some(), "{text}");
    }
    // The rule names face-down creatures or the record. It names no hand.
    let text = "You may look at your opponents' hands any time.";
    assert!(compiles("Artifact", text).is_none(), "{text}");
}

#[test]
fn a_card_in_exile_becomes_plotted() {
    for (type_line, text) in [
        (
            "Creature \u{2014} Bird",
            "When this creature enters, exile target spell. It becomes plotted.",
        ),
        (
            "Enchantment",
            "When this enchantment enters, you may exile a nonland card with mana value 3 or less from your hand. If you do, it becomes plotted.",
        ),
    ] {
        assert!(compiles(type_line, text).is_some(), "{text}");
    }
    // The printed suspend form asks the exiled card for the keyword, which
    // no read answers.
    let text = "Exile target creature and put two time counters on it. If it doesn't have suspend, it gains suspend.";
    assert!(compiles("Instant", text).is_none(), "{text}");
}
