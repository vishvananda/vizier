//! Numbers that a record of the turn or of the game answers, and their near
//! misses.
use super::CompilePath;
use super::tests::probe_source;
use crate::gather::Gather as _;
use vizier_rules::{ActionKind, Operation, QueryKind};

fn queries(operations: &[Operation], out: &mut Vec<QueryKind>) {
    for operation in operations {
        if let Operation::Query { kind, .. } = operation {
            out.push(*kind);
        }
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            queries(then_operations, out);
            queries(else_operations, out);
        }
        if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } = operation
        {
            queries(operations, out);
        }
    }
}

struct Compiled {
    kinds: Vec<QueryKind>,
    flags: vizier_content_magic::ReleaseFlags,
    separate_creations: bool,
}

/// The queries of the card's programs and its release flags, or none when the
/// card is refused.
fn compiled(type_line: &str, text: &str) -> Option<Compiled> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    let card = result.ok()?;
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let mut kinds = Vec::new();
    for program in &catalog.programs {
        queries(&program.operations, &mut kinds);
    }
    Some(Compiled {
        kinds,
        flags: vizier_content_magic::ReleaseFlags::of(&catalog),
        separate_creations: catalog.programs.iter().any(|program| {
            vizier_content_magic::any_operation(&program.operations, &|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateTokensSeparately,
                        ..
                    }
                )
            })
        }),
    })
}

#[test]
fn a_resolving_ability_counts_its_resolutions_and_marks_the_pack() {
    for text in [
        "Whenever another creature you control enters, you gain 1 life. If this is the second time this ability has resolved this turn, draw a card.",
        "{2}{R}: Creatures you control get +1/+0 until end of turn. If this is the third time this ability has resolved this turn, creatures you control gain first strike until end of turn.",
    ] {
        let card = compiled("Creature — Ally", text).expect(text);
        assert!(
            card.kinds.contains(&QueryKind::AbilityResolutionsThisTurn),
            "{text}"
        );
        assert!(card.flags.tracks_ability_resolutions(), "{text}");
    }
    let card = compiled(
        "Creature — Ally",
        "Whenever another creature you control enters, you gain 1 life.",
    )
    .unwrap();
    assert!(!card.kinds.contains(&QueryKind::AbilityResolutionsThisTurn));
    assert!(!card.flags.tracks_ability_resolutions());
}

#[test]
fn a_computed_number_of_investigations_is_one_event_each() {
    let computed = "When this creature enters, investigate X times, where X is the number of opponents you have.";
    let card = compiled("Creature — Detective", computed).expect(computed);
    assert!(card.separate_creations);
    assert!(card.kinds.contains(&QueryKind::OpponentCount));
    let printed = "When this creature enters, investigate twice.";
    let card = compiled("Creature — Detective", printed).expect(printed);
    assert!(!card.separate_creations);
}

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    super::tests::audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn a_target_count_with_no_upper_bound_lowers_and_a_computed_one_names_its_gap() {
    let open = "One or more target creatures become red until end of turn.";
    assert!(
        refusals("Instant", open)
            .iter()
            .all(|refusal| !refusal.contains("target count")),
        "{open}"
    );
    let text = "Return up to X target creature cards from your graveyard to your hand.";
    let found = refusals("Sorcery", text);
    assert!(
        found
            .iter()
            .any(|refusal| refusal.contains("at most X targets")),
        "{text}: {found:?}"
    );
    // Each player takes a target group of its own (rule 601.2c).
    let text = "For each player, exile up to one target nonland permanent that player controls.";
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(
            &super::tests::probe_source("Sorcery", text),
            &crate::default_ruleset().unwrap(),
        )
        .unwrap_or_else(|coverage| panic!("{:?}", coverage.diagnostics));
    let choosers = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.spec.targets)
        .map(|target| (target.chooser, target.maximum))
        .collect::<Vec<_>>();
    assert_eq!(
        choosers,
        [(crate::TargetChooser::AbilityControllerForEachPlayer, 1)]
    );
}

#[test]
fn a_permanent_reads_the_mana_spent_on_its_spell_and_marks_the_pack() {
    let text = "When this creature enters, sacrifice it unless {U} was spent to cast it.";
    let card = compiled("Creature — Spirit", text).expect(text);
    assert!(card.kinds.contains(&QueryKind::PermanentCastingMana));
    assert!(card.flags.tracks_casting_mana());
    let snow = "You gain 1 life for each {S} spent to cast this spell.";
    let card = compiled("Snow Sorcery", snow).expect(snow);
    assert!(card.kinds.contains(&QueryKind::SpellManaSpent));
    assert!(!card.flags.tracks_casting_mana());
}

#[test]
fn loyalty_own_x_and_total_of_one_object_compose_existing_reads() {
    for text in [
        "Target planeswalker you control deals damage equal to its loyalty to target creature.",
        "You gain life equal to target creature's total power and toughness.",
    ] {
        compiled("Sorcery", text).expect(text);
    }
    // Only a spell with X in its cost announces one.
    let text = "Node Probe deals X damage to any target. If X is 5 or more, you gain 5 life.";
    let mut source = probe_source("Sorcery", text);
    source.mana_cost = Some("{X}{R}".into());
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    grammar.compile(&source, &rules).expect(text);
}

#[test]
fn damage_that_a_player_was_dealt_is_a_fact_of_that_player() {
    for text in [
        "When this creature enters, draw cards equal to the number of opponents who were dealt combat damage this turn.",
        "At the beginning of your end step, put a +1/+1 counter on this creature for each opponent who was dealt damage this turn.",
    ] {
        let found = refusals("Creature — Faerie", text);
        assert!(
            found
                .iter()
                .all(|refusal| !refusal.contains("record of this event")),
            "{text}: {found:?}"
        );
    }
}

#[test]
fn an_instruction_with_no_result_gives_its_arrivals_to_this_way() {
    // The one instruction that moves something is a destroy or a sacrifice,
    // and the text names what it put into a graveyard (rule 608.2c).
    for text in [
        "{4}: Destroy up to three target creatures and/or other planeswalkers. Return each card put into a graveyard this way to the battlefield under your control.",
        "{4}: Each player sacrifices all creatures they control. Then each player returns all creature cards from their graveyard that weren't put there this way to the battlefield.",
    ] {
        compiled("Artifact", text).expect(text);
    }
    // Two such instructions leave "this way" without one record.
    let two = "{4}: Destroy all artifacts. Destroy up to three target creatures and/or other planeswalkers. Return each card put into a graveyard this way to the battlefield under your control.";
    assert!(compiled("Artifact", two).is_none());
}

#[test]
fn an_added_generic_cost_of_a_permitted_cast_is_a_cost_of_the_grant() {
    let exile = "When this creature enters, look at target opponent's hand. You may exile a nonland card from it. For as long as that card remains exiled, its owner may play it. A spell cast this way costs ";
    compiled("Creature — Cleric", &format!("{exile}{{2}} more to cast.")).expect("generic");
    // The grant holds one increase of generic mana and no other added cost.
    assert!(compiled("Creature — Cleric", &format!("{exile}{{B}} more to cast.")).is_none());
}

#[test]
fn a_repeated_process_at_the_start_counts_what_every_pass_moved() {
    let process = "Exile the top card of your library. Exile the top card of your library. Exile the top card of your library. If the last card exiled isn't a land card, repeat this process. Create a 1/1 red Warrior creature token for each nonland card exiled this way.";
    compiled("Sorcery", process).expect("process");
    // A process after another instruction does not go back to its start, so
    // no running total holds its passes alone.
    assert!(compiled("Sorcery", &format!("Draw a card. {process}")).is_none());
}

#[test]
fn an_opponent_chooses_among_cards_that_a_search_exiled() {
    let text = "Search your library for up to three monocolored cards with different names and exile them. An opponent chooses one of those cards. Shuffle that card into your library. You may cast the other cards without paying their mana costs.";
    compiled("Sorcery", text).expect("exiled cards are public");
}

#[test]
fn one_target_for_each_opponent_is_assimilated_in_one_move() {
    let text = "For each opponent, assimilate up to one target creature card from that player's graveyard that was put there from the battlefield this turn. (Put it onto the battlefield under your control with a +1/+1 counter. It's a Borg artifact creature and loses all other creature types.)";
    compiled("Instant", text).expect("assimilate");
}

#[test]
fn the_cast_spell_and_the_cards_exiled_after_it_move_as_one_set() {
    let storm = "Whenever a player casts a spell from their hand, that player exiles it, then exiles cards from the top of their library until they exile a card that shares a card type with it. That player may cast that card without paying its mana cost. Then they put all cards exiled with this enchantment on the bottom of their library in a random order.";
    compiled("Enchantment", storm).expect("the record holds the moved spell");
    // The target of a spell is not the spell of the event: what "counter it"
    // took from the stack has no record that names that origin.
    let other = "Counter target spell. Then put all cards exiled from the stack this way on the bottom of their owner's library.";
    assert!(compiled("Instant", other).is_none());
}

#[test]
fn a_look_at_hand_cards_exiled_face_down_belongs_to_the_exile() {
    let rack = "{1}, {T}: Exile any number of cards from your hand face down. Put that many cards from the top of your library into your hand. Then look at the exiled cards and put them on top of your library in any order.";
    compiled("Artifact", rack).expect("the owner saw each card as they chose it");
    // A card of a library that went face down unseen takes no such look.
    let unseen =
        "{T}: Exile the top card of your library face down. Then look at the exiled cards.";
    assert!(compiled("Artifact", unseen).is_none());
}

#[test]
fn the_mana_symbols_of_the_sacrificed_creature_are_read_as_it_last_was() {
    let one = "{2}, Sacrifice a creature: This enchantment deals damage to any target equal to the number of red mana symbols in the sacrificed creature's mana cost.";
    compiled("Enchantment", one).expect("the cost keeps the one creature");
    // Two sacrificed creatures have no one object to read.
    let two = "{2}, Sacrifice two creatures: This enchantment deals damage to any target equal to the number of red mana symbols in the sacrificed creatures' mana costs.";
    assert!(compiled("Enchantment", two).is_none());
}
