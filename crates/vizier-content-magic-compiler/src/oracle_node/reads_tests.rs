//! One reference to an earlier object has one meaning for a number, a filter
//! and an action (rules 400.7j and 608.2h).

use vizier_content_magic::EventRole;
use vizier_rules::{Operation, ProposalKind, QueryKind};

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

#[test]
fn a_number_reads_the_card_that_the_instruction_exiled() {
    let read = operations(
        "Sorcery",
        "Exile target creature card from your graveyard. Create X 1/1 white Bird creature tokens with flying, where X is the exiled card's toughness.",
    )
    .unwrap();
    assert!(
        read.iter()
            .any(|operation| matches!(operation, Operation::AggregateObjects { .. }))
    );
}

#[test]
fn an_action_and_a_filter_read_the_returned_card() {
    let read = operations(
        "Sorcery",
        "Put target creature card from a graveyard onto the battlefield under your control. That creature deals damage equal to its power to each other creature.",
    )
    .unwrap();
    // The dealer is the one member of the arrivals, and "other" is a test
    // against that set, which an empty set does not narrow.
    assert!(read.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::SoleObject,
            ..
        }
    )));
    assert!(read.iter().any(|operation| matches!(operation,
        Operation::SelectMatching { predicate, .. }
            if format!("{predicate:?}").contains("Not(InSet"))));
}

#[test]
fn a_number_reads_the_one_card_that_was_discarded() {
    for text in [
        "Choose any target. Draw three cards, then discard a card. Node Probe deals damage equal to the discarded card's mana value to that permanent or player.",
        "Target player discards a card. Node Probe deals damage to that player equal to that card's mana value.",
    ] {
        operations("Sorcery", text).unwrap();
    }
}

#[test]
fn a_delayed_trigger_captures_the_returned_card() {
    let read = operations(
        "Instant — Arcane",
        "Return target legendary creature card from your graveyard to the battlefield. That creature gains haste. Exile it at the beginning of the next end step.",
    )
    .unwrap();
    assert!(read.iter().any(|operation| matches!(
        operation,
        Operation::Capture { capture_tag, .. }
            if *capture_tag == vizier_rules::SCHEDULED_REFERENCE_CAPTURE
    )));
    // The object that the returned card became is the one sacrificed (rule
    // 400.7j).
    let sacrificed = operations(
        "Sorcery — Arcane",
        "Return target creature card from your graveyard to the battlefield. Sacrifice that creature at the beginning of the next end step.",
    )
    .unwrap();
    assert!(
        sacrificed
            .iter()
            .any(|operation| matches!(operation, Operation::Capture { .. }))
    );
}

/// Rule 608.2h. The number is read before the move that hides the card. A
/// card that an earlier instruction put into the hand is not found.
#[test]
fn a_card_is_read_only_before_it_goes_to_a_hidden_zone() {
    let read = operations(
        "Sorcery",
        "Return target creature card from your graveyard to your hand. You gain life equal to its mana value.",
    )
    .unwrap();
    let number = read
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::TargetManaValue,
                    ..
                }
            )
        })
        .expect("mana value of the card");
    let moved = read
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
            )
        })
        .expect("return");
    assert!(number < moved, "{read:?}");
    // The card that a partition puts into the hand is one public object of
    // the instruction, so its number is still read.
    let chosen = operations(
        "Instant",
        "Reveal the top three cards of your library and put one of them into your hand. You gain life equal to that card's mana value. Put all other cards revealed this way into your graveyard.",
    )
    .unwrap();
    assert!(
        chosen.iter().any(|operation| matches!(
            operation,
            Operation::AggregateObjects {
                measure: vizier_rules::ObjectMeasure::Number(vizier_rules::ObjectNumber::ManaValue),
                maximum: 1,
                ..
            }
        )),
        "{chosen:?}"
    );
    assert!(
        chosen.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                ..
            }
        )),
        "{chosen:?}"
    );
    // A move of several cards to a hand does not say which card "that" is.
    let refused = operations(
        "Instant",
        "Return all creature cards from your graveyard to your hand. You gain life equal to that card's mana value.",
    )
    .unwrap_err();
    // The grammar already finds no one card, so lowering never sees the text.
    assert!(
        refused.contains("that card needs one card the instruction before acted on"),
        "{refused}"
    );
}

#[test]
fn a_delayed_trigger_captures_the_damaged_creature() {
    for text in [
        "Whenever this creature deals combat damage to a creature, destroy that creature at end of combat.",
        "Whenever this creature deals damage to a creature, destroy that creature at end of combat.",
    ] {
        let read = operations("Creature — Basilisk", text).unwrap();
        assert!(
            read.iter().any(|operation| matches!(
                operation,
                Operation::Capture { capture_tag, .. }
                    if *capture_tag == vizier_rules::SCHEDULED_REFERENCE_CAPTURE
            )),
            "{text}: {read:?}"
        );
    }
    // The other creature of a block is kept for the end of combat.
    let kept = "Whenever this creature blocks a creature, return that creature to its owner's hand at end of combat.";
    let read = operations("Creature — Wall", kept).unwrap();
    assert!(
        read.iter().any(|operation| matches!(
            operation,
            Operation::ConstScheduleBoundary { value, .. }
                if value.step == vizier_rules::ScheduleStep::EndOfCombat
        )),
        "{read:?}"
    );
    assert!(
        read.iter().any(|operation| matches!(
            operation,
            Operation::ResolveRegion {
                kind: vizier_rules::RegionKind::Hand,
                ..
            }
        )),
        "{read:?}"
    );
    assert!(
        read.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent { kind: ProposalKind::ZoneMove, inputs }
                if inputs
                    .first()
                    .is_some_and(|moved| moved.value_type == vizier_rules::ValueType::Target)
        )),
        "{read:?}"
    );
    // A later step keeps that creature too.
    let later = operations(
        "Creature — Wall",
        "Whenever this creature blocks a creature, return that creature to its owner's hand at the beginning of the next end step.",
    )
    .unwrap();
    assert!(
        later.iter().any(|operation| matches!(
            operation,
            Operation::Capture { value, .. }
                if value.value_type == vizier_rules::ValueType::Target
        )),
        "{later:?}"
    );
}

#[test]
fn a_later_instruction_counters_the_spell_that_was_cast() {
    let read = operations(
        "Enchantment",
        "When a player casts a spell, sacrifice this enchantment and counter that spell.",
    )
    .unwrap();
    assert!(read.iter().any(|operation| matches!(operation,
        Operation::ApplyAction { kind, .. }
            if *kind == vizier_rules::ActionKind::CounterStackObject)));
    // "That card" of a countered spell is a new object, which this trigger
    // does not bind.
    let refused = operations(
        "Enchantment",
        "Whenever a player casts a creature spell, counter that spell and put that card onto the battlefield under your control.",
    )
    .unwrap_err();
    assert!(
        refused.contains("the card of a spell that this ability countered"),
        "{refused}"
    );
}

/// The observer stores the spell and the player who cast it, and the program
/// names each by its role (rules 603.2 and 608.2h).
#[test]
fn a_payment_offer_reads_the_spell_and_the_player_who_cast_it() {
    let read = operations(
        "Enchantment",
        "Whenever a player casts a spell, counter that spell unless that player pays {X}, where X is the number of cards in all graveyards with the same name as the spell.",
    )
    .unwrap();
    let held = |role: EventRole| {
        read.iter()
            .find_map(|operation| {
                if let Operation::Capture { capture_tag, value } = operation
                    && *capture_tag == role.capture_tag()
                {
                    Some(*value)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("no {role:?}: {read:?}"))
    };
    let spell = held(EventRole::Object);
    let caster = held(EventRole::Player);
    assert!(
        read.iter().any(|operation| matches!(
            operation,
            Operation::PayCost { payer, .. } if *payer == caster
        )),
        "{read:?}"
    );
    let countered = read
        .iter()
        .find_map(|operation| {
            if let Operation::AsTarget { out, input } = operation
                && *input == spell
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("a value of the spell");
    assert!(
        read.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction { kind, inputs, .. }
                if *kind == vizier_rules::ActionKind::CounterStackObject
                    && inputs.first() == Some(&countered)
        )),
        "{read:?}"
    );
}

#[test]
fn an_entry_condition_reads_the_controller_of_the_entering_card() {
    let read = operations(
        "Creature",
        "This creature enters with a +1/+1 counter on it if you attacked this turn.",
    );
    assert!(read.is_ok(), "{read:?}");
}

#[test]
fn an_entry_amount_reads_the_controller_of_the_entering_card() {
    let read = operations(
        "Creature",
        "This creature enters with X +1/+1 counters on it, where X is the amount of life you've gained this turn.",
    );
    assert!(read.is_ok(), "{read:?}");
}

/// Rule 400.7j. Each zone change supplies the card that it made, not only a
/// death.
#[test]
fn a_trigger_reads_the_card_that_came_from_anywhere() {
    operations(
        "Enchantment",
        "Whenever another card is put into a graveyard from anywhere, exile that card.",
    )
    .unwrap();
    // Both events move a card to a graveyard, so each captures its own.
    operations(
        "Enchantment",
        "Whenever you sacrifice a Desert and whenever a Desert card is put into your graveyard from your hand or library, put that card onto the battlefield under your control at the beginning of your next end step.",
    )
    .unwrap();
}

/// Rules 601.2h and 608.2h. A casting cost supplies the creature that it
/// tapped.
#[test]
fn a_counter_goes_on_the_creature_that_the_casting_cost_tapped() {
    let read = operations(
        "Sorcery",
        "As an additional cost to cast this spell, tap an untapped creature you control.\nExile target tapped creature. Put a +1/+1 counter on the creature tapped to pay this spell's additional cost.",
    )
    .unwrap();
    assert!(read.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        }
    )));
    // A later step reads the object as the cost took it, not the card that
    // the sacrifice made.
    let refused = operations(
        "Artifact Creature — Construct",
        "Defender\n{4}, Sacrifice another nontoken creature: Return that card to the battlefield under its owner's control at the beginning of the next end step.",
    )
    .unwrap_err();
    assert!(
        refused.contains("new object that a cost payment made"),
        "{refused}"
    );
}

/// Rule 609.3. "Up to one target" names a set that can be empty.
#[test]
fn a_union_of_optional_targets_moves_each_of_them() {
    operations(
        "Sorcery",
        "Return up to one target instant card and up to one target sorcery card from your graveyard to your hand. Exile Node Probe.",
    )
    .unwrap();
    // Each Sliver counts the same others, so one number serves all of them.
    operations(
        "Creature — Sliver",
        "All Sliver creatures get +1/+1 for each other Sliver on the battlefield.",
    )
    .unwrap();
    // Shared creature types per affected creature now lower through
    // CharacteristicCount::OtherCreaturesSharingCreatureType.
    operations(
        "Artifact",
        "Each creature gets +1/+1 for each other creature on the battlefield that shares at least one creature type with it.",
    )
    .unwrap();
    // An unrepresented per-affected-creature count still refuses.
    let refused = operations(
        "Legendary Creature — Minotaur Warrior",
        "Each creature you control gets +1/+0 for each time it has attacked this turn.",
    )
    .unwrap_err();
    assert!(
        refused.contains("each affected object as an operand"),
        "{refused}"
    );
}
