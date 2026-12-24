//! A reference to the object or the number of an event or of an earlier
//! instruction reads the one register that the frame binds (rules 603.10a
//! and 608.2h).

use super::CompilePath;

fn creature(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000e0b1",
        "name":"Event Object Probe","layout":"normal","mana_cost":"{2}{R}",
        "type_line":"Creature — Human Wizard","power":"2","toughness":"2",
        "oracle_text":text
    }))
    .expect("card source")
}

/// The resolution program of a card that lowers and links into a catalog.
fn admitted(text: &str) -> vizier_rules::Program {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&creature(text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let compiled = result.unwrap();
    let program = compiled.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    program
}

fn refused(text: &str) {
    let audit = super::tests::audit("Creature — Human Wizard", text);
    assert!(!audit[0].admitted(), "{text}");
}

fn object_parameters(program: &vizier_rules::Program) -> usize {
    program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == vizier_rules::ValueType::Object)
        .count()
}

#[test]
fn the_one_attacker_of_a_declaration_is_the_event_subject() {
    let program = admitted(
        "Whenever a creature attacks you or a planeswalker you control, it gets -1/-0 until end of turn.",
    );
    assert_eq!(object_parameters(&program), 1);
    let program = admitted(
        "Whenever a creature attacks you or a planeswalker you control, its controller loses 1 life.",
    );
    assert_eq!(object_parameters(&program), 1);
    admitted("Whenever a creature you control attacks alone, it gets +1/+1 until end of turn.");
    // Each attacker of the attached player is the subject of its own trigger.
    let program =
        admitted("Whenever a creature attacks enchanted player, put a +1/+1 counter on it.");
    assert_eq!(object_parameters(&program), 1);
    // An attack on the player states no one attacker for "it" to name.
    let rules = crate::default_ruleset().unwrap();
    let (_, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(
            &creature("Whenever enchanted player is attacked, put a +1/+1 counter on it."),
            &rules,
        );
    assert!(result.is_err(), "{result:?}");
}

#[test]
fn an_intervening_if_keeps_the_entered_and_the_departed_permanent() {
    admitted(
        "Whenever another creature you control enters, if it has power 2 or less, put a +1/+1 counter on it.",
    );
    admitted(
        "Whenever a nontoken creature enters, if this creature is untapped, that creature's controller loses 1 life.",
    );
    admitted(
        "Whenever a creature an opponent controls dies, if this creature is untapped, that creature's controller loses 1 life.",
    );
}

#[test]
fn a_condition_keeps_the_spell_of_a_cast() {
    admitted(
        "Whenever a player casts a spell, if this creature is untapped, this creature deals damage equal to that spell's mana value to each opponent.",
    );
}

#[test]
fn an_entry_from_another_zone_binds_the_permanent_that_entered() {
    admitted(
        "Whenever a creature enters from your graveyard, that creature deals damage equal to its power to any target.",
    );
}

#[test]
fn a_mode_reads_the_permanent_of_the_event() {
    admitted(
        "Whenever a Vehicle you control attacks, choose one —\n• That Vehicle gains first strike until end of turn.\n• Untap this creature.",
    );
    admitted(
        "Whenever another creature you control enters, choose one —\n• Put a +1/+1 counter on that creature.\n• You gain 1 life.",
    );
    // The mode that reads the entrant need not be the first one.
    admitted(
        "Whenever another creature you control enters, choose one —\n• You gain 1 life.\n• Put a +1/+1 counter on that creature.",
    );
}

#[test]
fn a_condition_of_an_entry_event_reads_the_source() {
    admitted(
        "Whenever another creature you control enters while this creature has a -1/-1 counter on it, remove a -1/-1 counter from this creature.",
    );
    // A departure looks back and the costs of a cast can still change the
    // game, so those conditions read no live fact. The grammar reads no such
    // departure.
    refused("Whenever you cast a spell while this creature is attacking, you gain 1 life.");
}

#[test]
fn a_combat_dealer_is_named_by_role_beside_you() {
    for text in [
        "Whenever a creature you control deals combat damage to a player, you gain life equal to that creature's toughness.",
        "Whenever a creature you control deals combat damage to a player, draw a card if that creature has a +1/+1 counter on it. If it doesn't, put a +1/+1 counter on it.",
    ] {
        let program = admitted(text);
        let dealer = vizier_content_magic::event_parameter(
            &program,
            vizier_content_magic::EventRole::Object,
        );
        assert!(dealer.is_some(), "{text}: {program:?}");
    }
}

#[test]
fn a_payer_and_the_card_of_one_event_are_named_by_role() {
    for text in [
        "Whenever a creature an opponent controls dies, they may pay 3 life. If they don't, return that card under your control with a finality counter on it.",
        "Whenever a permanent an opponent controls is put into a graveyard, put that card onto the battlefield under your control unless that opponent pays 3 life.",
    ] {
        let program = admitted(text);
        for role in [
            vizier_content_magic::EventRole::Object,
            vizier_content_magic::EventRole::Player,
        ] {
            assert!(
                vizier_content_magic::event_parameter(&program, role).is_some(),
                "{text}: {program:?}"
            );
        }
    }
}

#[test]
fn a_count_after_a_placement_reads_the_resolving_source() {
    for text in [
        "Whenever a creature dies, put a quest counter on this creature. Target opponent loses 1 life. That player loses 2 life instead if there are seven or more quest counters on this creature.",
        "Whenever you cast a noncreature spell, put a quest counter on this creature. Draw a card. Then discard a card unless this creature has three or more quest counters on it.",
    ] {
        let program = admitted(text);
        assert!(
            program.operations.iter().any(|operation| matches!(
                operation,
                vizier_rules::Operation::Query {
                    kind: vizier_rules::QueryKind::ResolvingSourceCounterCount,
                    ..
                }
            )),
            "{text}: {program:?}"
        );
        assert!(
            vizier_rules::choice_prefix::reads_number_after_change(&program),
            "{text}"
        );
    }
}

#[test]
fn a_blocker_names_the_creature_that_it_blocks() {
    for text in [
        "When this creature blocks a creature, destroy that creature and this creature.",
        "Whenever this creature blocks a creature, this creature deals damage to that creature's controller equal to this creature's power.",
        "When this creature blocks a creature, destroy both creatures.",
        "Whenever this creature blocks or becomes blocked by a creature, destroy that creature. You gain life equal to that creature's toughness.",
        "Whenever this creature becomes blocked by a creature, that creature's controller loses 2 life and you gain 2 life.",
    ] {
        admitted(text);
    }
}

/// The running totals that a program reads.
fn totals(program: &vizier_rules::Program) -> usize {
    program
        .captures
        .iter()
        .filter(|capture| vizier_rules::performed_total_capture(capture.tag))
        .count()
}

#[test]
fn an_amount_done_this_way_reads_a_running_total() {
    for text in [
        "When this creature enters, it deals 2 damage to each opponent. You gain life equal to the damage dealt this way.",
        "When this creature enters, target opponent loses 3 life. You gain that much life.",
    ] {
        let program = admitted(text);
        assert_eq!(totals(&program), 1, "{text}: {program:?}");
    }
    // One action takes the life of each opponent and gains what they lost, so
    // it needs no total.
    let text = "When this creature enters, each opponent loses 2 life. You gain life equal to the life lost this way.";
    let program = admitted(text);
    assert_eq!(totals(&program), 0, "{text}: {program:?}");
    let drains = program.operations.iter().filter(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DrainOpponentLife,
                ..
            }
        )
    });
    assert_eq!(drains.count(), 1, "{text}: {program:?}");
}

#[test]
fn the_objects_of_a_creation_in_a_branch_are_its_entries() {
    for text in [
        "Whenever this creature attacks, you may pay {2}{R}. If you do, create a 3/1 red Elemental creature token with haste. Exile that token at the beginning of the next end step.",
        "When this creature enters, manifest dread, then put two +1/+1 counters on that creature.",
    ] {
        let program = admitted(text);
        assert_eq!(totals(&program), 1, "{text}: {program:?}");
    }
}

#[test]
fn a_grouped_discard_counts_its_discards() {
    let program = admitted(
        "Whenever you discard one or more cards, this creature deals that much damage to each opponent.",
    );
    assert!(
        program
            .captures
            .iter()
            .any(|capture| capture.tag == vizier_content_magic::EventRole::Amount.capture_tag()),
        "{program:?}"
    );
}

#[test]
fn a_permanent_damaged_this_way_is_in_the_damaged_total() {
    let program = admitted(
        "Whenever another creature you control enters, this creature deals 2 damage to it. If a Dinosaur is dealt damage this way, this creature gets +2/+0 until end of turn.",
    );
    // One proposal states what it damaged, so no running total is read.
    assert_eq!(totals(&program), 0, "{program:?}");
    let dealt = program
        .operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::Select {
                    selector: vizier_rules::SelectorKind::ObjectsDealtDamage,
                    ..
                }
            )
        })
        .count();
    assert_eq!(dealt, 1, "{program:?}");
}

#[test]
fn the_cards_that_an_instruction_moved_are_counted_from_its_total() {
    for text in [
        "Whenever this creature attacks, you may discard your hand. If you do, draw that many cards.",
        "When this creature dies, each opponent discards a card. You draw a card for each card discarded this way.",
    ] {
        admitted(text);
    }
}

#[test]
fn damage_to_every_creature_still_names_the_damaged_ones() {
    for (name, type_line, cost, text) in [
        (
            "Aggravate",
            "Instant",
            "{3}{R}{R}",
            "Aggravate deals 1 damage to each creature target player controls. Each creature dealt damage this way attacks this turn if able.",
        ),
        (
            "Flamebreak",
            "Sorcery",
            "{R}{R}{R}",
            "Flamebreak deals 3 damage to each creature without flying and each player. Creatures dealt damage this way can't be regenerated this turn.",
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000e0b2",
            "name":name,"layout":"normal","mana_cost":cost,
            "type_line":type_line,"oracle_text":text
        }))
        .expect("card source");
        let rules = crate::default_ruleset().unwrap();
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        assert!(result.is_ok(), "{name}: {result:?}");
    }
}

#[test]
fn a_permanent_destroyed_this_way_is_read_from_the_destruction() {
    for text in [
        "Destroy target enchantment. If a permanent you controlled or a token was destroyed this way, draw a card.",
        "Destroy target creature or enchantment. If an enchantment was destroyed this way, you lose 2 life.",
        "Destroy target artifact or land. If an artifact is destroyed this way, create a Treasure token.",
        // "Dies this way" also asks where the permanent went.
        "Destroy target creature. If that creature dies this way, you gain 2 life.",
    ] {
        let audit = super::tests::audit("Sorcery", text);
        assert!(audit[0].admitted(), "{text}: {audit:?}");
    }
}

#[test]
fn a_departed_source_keeps_what_was_attached_to_it() {
    for text in [
        "Whenever this creature attacks, draw a card for each Aura and Equipment attached to it.",
        "At the beginning of your upkeep, you gain 2 life for each Equipment attached to this creature.",
    ] {
        let program = admitted(text);
        assert!(
            program.operations.iter().any(|operation| matches!(
                operation,
                vizier_rules::Operation::Select {
                    selector: vizier_rules::SelectorKind::RelatedObjectsOfObject,
                    ..
                }
            )),
            "{text}: {program:?}"
        );
    }
}

#[test]
fn a_branch_reads_the_creature_that_died() {
    for text in [
        "Whenever another nontoken creature you control dies, you may pay 2 life. If you do, create a token that's a copy of that creature.",
        "Whenever another creature you control dies, you may pay {1}. If you do, you gain life equal to that creature's toughness.",
    ] {
        let program = admitted(text);
        assert_eq!(object_parameters(&program), 1, "{text}: {program:?}");
    }
}

#[test]
fn a_later_instruction_reads_what_an_earlier_one_left() {
    for (type_line, text) in [
        (
            "Creature — Elephant",
            "When this creature enters, you may destroy up to three target noncreature permanents. For each permanent put into a graveyard this way, its controller creates a 3/3 green Elephant creature token.",
        ),
        // The spell is its own subject while its cast trigger resolves.
        (
            "Artifact Creature — Alien",
            "When you cast this spell, create a token that's a copy of it, except it isn't legendary.",
        ),
    ] {
        let audit = super::tests::audit(type_line, text);
        assert!(audit[0].admitted(), "{text}: {audit:?}");
    }
}

#[test]
fn excess_damage_is_watched_for_each_damaged_permanent() {
    for text in [
        "Whenever one or more creatures your opponents control are dealt excess noncombat damage, create a Treasure token.",
        "Whenever a creature an opponent controls is dealt excess noncombat damage, amass Orcs X, where X is that excess damage.",
    ] {
        let audit = super::tests::audit("Enchantment", text);
        assert!(audit[0].admitted(), "{text}: {audit:?}");
    }
}

#[test]
fn a_one_card_move_is_counted_and_read_by_a_later_instruction() {
    admitted("{1}: Discard a card. Draw a card for each card discarded this way.");
    admitted("{1}: Discard any number of cards, then draw that many cards.");
}

#[test]
fn a_delayed_trigger_keeps_no_card_of_a_hand() {
    // A view of another player holds no card of a hand (rule 400.2).
    let audit = super::tests::audit(
        "Creature — Human Wizard",
        "When this creature enters, seek a card. Discard that card at the beginning of the next end step.",
    );
    assert!(
        format!("{:?}", audit[0]).contains("which a view hides"),
        "{:?}",
        audit[0]
    );
}
