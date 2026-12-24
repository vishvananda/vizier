//! Only a possible option can be chosen (CR 608.2d): the tests of the offers
//! that a resolution makes.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};
use vizier_rules::{Operation, QueryKind, SelectorKind};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    let creature = type_line.contains("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c404",
        "name": "Choice Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": creature.then_some("1"), "toughness": creature.then_some("1")
    }))
    .unwrap()
}

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = default_ruleset().unwrap();
    OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source(type_line, text), &rules)
        .map_err(|coverage| format!("{coverage:?}"))
}

fn all(operations: &[Operation]) -> Vec<&Operation> {
    let mut found = Vec::new();
    for operation in operations {
        found.push(operation);
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            found.extend(all(then_operations));
            found.extend(all(else_operations));
        }
    }
    found
}

fn operations(card: &crate::CompiledCard) -> Vec<&Operation> {
    all(&card.abilities[0].program.operations)
}

/// An untapped permanent cannot be untapped, so the limited action is offered
/// only while the source is tapped.
#[test]
fn a_once_each_turn_untap_tests_the_source() {
    let card = compile(
        "Creature — Elf",
        "Whenever another creature you control enters, you may untap this creature. Do this only once each turn.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        operations(&card).iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::AbilityActionUntaken,
                ..
            }
        )),
        "{card:?}"
    );
}

#[test]
fn a_once_each_turn_payment_keeps_its_consequence() {
    compile(
        "Creature — Gremlin",
        "Whenever another creature you control enters, you may discard a card. If you do, draw a card. Do this only once each turn.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Every green creature can be destroyed, also when there is none, so the
/// printed list is offered whole: two modes of which one is chosen as the
/// spell resolves (rule 608.2d), not as it is cast.
#[test]
fn a_choice_between_two_destructions_offers_both() {
    let card = compile(
        "Sorcery",
        "Destroy all green creatures or all white creatures.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let spell = &card.abilities[0];
    let choice = spell.spec.mode_choice.as_ref().unwrap();
    assert!(choice.extension.choose_on_resolution);
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    let [green, white] = spell.modes.as_slice() else {
        panic!("two colors: {card:?}");
    };
    assert_ne!(green.program, white.program);
    for mode in [green, white] {
        assert!(mode.targets.is_empty());
        assert_eq!(
            all(&mode.program.operations)
                .iter()
                .filter(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::DestroyObjects,
                        ..
                    }
                ))
                .count(),
            1,
            "{card:?}"
        );
    }
}

/// A counter that is not there cannot be removed, so the list is filtered as
/// the ability resolves.
#[test]
fn a_choice_with_a_counter_removal_tests_it() {
    let card = compile(
        "Creature — Human Soldier",
        "Whenever this creature enters or attacks, put a charge counter on it or remove one from it.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        operations(&card).iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::PossibleBranchOptions,
                ..
            }
        )),
        "{card:?}"
    );
}

/// Whether a player can pay a cost inside an option has no test.
#[test]
fn an_option_without_a_test_stays_refused() {
    let found = compile(
        "Creature — Elf",
        "When this creature enters, you may discard a card or pay {2}. When you do, destroy target Room.",
    )
    .expect_err("a payment inside an option");
    assert!(found.contains("possible options"), "{found}");
}

/// "[cost A] or [cost B]" asks which of them the payer pays, among those that
/// they can pay, and whether they pay at all (CR 118.12, 608.2d).
#[test]
fn an_offer_of_mana_or_life_names_the_cost() {
    let card = compile(
        "Creature — Djinn",
        "At the beginning of each player's upkeep, that player may pay {R}{R} or 2 life. If the player does, they gain control of this creature.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        operations(&card).iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::PossibleBranchOptions,
                ..
            }
        )),
        "{card:?}"
    );
}

/// A card can exile itself from a graveyard only while it is there.
#[test]
fn an_offered_exile_of_the_source_card_from_a_graveyard_lowers() {
    compile(
        "Instant",
        "Whenever you scry, if you control an Island, you may exile this card from your graveyard. If you do, draw a card.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The controller chooses the player as the ability resolves, and "that
/// player" reads the answer (CR 608.2d).
#[test]
fn a_chosen_opponent_is_asked_and_read() {
    let card = compile(
        "Artifact Creature — Sphinx",
        "When this creature enters, choose an opponent. If that player has more cards in hand than you, draw cards equal to the difference.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        operations(&card).iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::OpponentChoiceOptions,
                ..
            }
        )),
        "{card:?}"
    );
}

/// The chooser of a prepared selection names the objects, and the operation
/// that reads them acts on that set (CR 608.2d).
#[test]
fn a_prepared_selection_of_any_number_is_one_choice() {
    compile(
        "Creature — Human Werewolf",
        "At the beginning of your upkeep, transform any number of Human Werewolves you control.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A condition on the whole set is a test of the selection's answer.
#[test]
fn a_condition_on_a_prepared_set_is_tested_by_the_selection() {
    compile(
        "Sorcery",
        "Return any number of permanent cards with different names from your graveyard to the battlefield.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A card name chosen as the permanent enters is one stored entry value, and
/// a filter of the same face reads it (CR 201.3 and 607.2d).
#[test]
fn a_name_chosen_at_entry_is_read_by_a_rule_of_the_face() {
    for text in [
        "As this enchantment enters, choose a card name.\nSpells with the chosen name can't be cast.",
        "As this enchantment enters, choose a nonland card name.\nSpells with the chosen name can't be cast.",
        "As this enchantment enters, choose a noncreature, nonland card name.\nSpells with the chosen name can't be cast.",
    ] {
        compile("Enchantment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// A delayed ability does not fizzle when its creature left, so the required
/// return is paid only while that object is there (rules 400.7 and 608.2d).
#[test]
fn a_delayed_return_tests_that_the_creature_is_there() {
    let card = compile(
        "Creature — Human Rogue",
        "Whenever you attack, target attacking creature can't be blocked this turn. At the beginning of the next end step, return that creature to its owner's hand. If you do, each opponent loses 2 life.",
    );
    assert!(card.is_ok(), "{card:?}");
}

/// Payments that a part without a reader refused: the top creature card of a
/// graveyard, every land at once, a shown top card, and actions that create,
/// draw or proliferate (CR 118.12 and 608.2d).
#[test]
fn further_payment_parts_and_once_each_turn_actions_lower() {
    for (type_line, text) in [
        (
            "Creature — Zombie",
            "At the beginning of your upkeep, sacrifice this creature unless you exile the top creature card of your graveyard.",
        ),
        (
            "Creature — Human Scientist",
            "At the beginning of your end step, you may untap all lands you control. If you do, you can't cast spells until your next turn.",
        ),
        (
            "Creature — Human Soldier",
            "Whenever one or more creatures you control with counters on them deal combat damage to a player, you may draw a card and proliferate. Do this only once each turn.",
        ),
        (
            "Enchantment",
            "At the beginning of your upkeep, look at the top card of your library. You may reveal it if it's a land card. Create a 1/1 blue Fish creature token if you revealed it this way. Then draw a card.",
        ),
        (
            "Creature — Insect",
            "Whenever one or more cards leave your graveyard, you may create a 1/1 black and green Insect creature token, then put a +1/+1 counter on it. Do this only once each turn.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// A cost paid any number of times is one payment, and "one or more" energy is
/// one number of at least one (CR 118.3 and 118.12).
#[test]
fn payments_of_a_chosen_number_lower() {
    for (type_line, text) in [
        (
            "Creature — Zombie",
            "When this creature enters, you may pay {2}{B} any number of times. When you pay this cost one or more times, put that many +1/+1 counters on this creature, then create twice that many 2/2 black Zombie creature tokens with decayed.",
        ),
        (
            "Creature — Elemental",
            "When this creature dies, you may pay any amount of {R}. When you do, it deals that much damage to any target.",
        ),
        (
            "Creature — Human",
            "At the beginning of your end step, you may pay one or more {E}. If you do, create an X/X colorless Vehicle artifact token named Nalaar Aetherjet with flying and crew 2, where X is the amount of {E} paid this way.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// "Remove up to three counters" asks the number, then one kind before each
/// removal (CR 122.1 and 608.2d).
#[test]
fn unnamed_counters_are_chosen_one_kind_at_a_time() {
    let card = compile(
        "Sorcery",
        "Remove up to three counters from target permanent.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let kinds = operations(&card)
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::Select {
                    selector: SelectorKind::CounterKindsToRemove,
                    ..
                }
            )
        })
        .count();
    assert_eq!(kinds, 3);
}

/// A payment removes a counter from a permanent that the payer chooses, and
/// is offered only when one holds such a counter (CR 118.12).
#[test]
fn a_payment_removes_a_counter_from_a_chosen_permanent() {
    for text in [
        "At the beginning of your upkeep, you may remove a +1/+1 counter from a creature you control. If you do, draw a card.",
        "At the beginning of your upkeep, sacrifice this creature unless you remove a counter from a permanent you control.",
    ] {
        compile("Creature — Elf", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// A villainous choice can name an option that cannot be done (CR 701.55b),
/// so its options need no test.
#[test]
fn a_villainous_option_can_wait_for_objects() {
    compile(
        "Instant",
        "Target creature's owner shuffles it into their library, then faces a villainous choice \u{2014} They lose 5 life, or they shuffle another creature they own into their library.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A choice among listed types stores a value of the list's kind, which the
/// later abilities of the permanent read (CR 607.2d).
#[test]
fn a_listed_type_choice_lowers_with_its_reads() {
    for (type_line, text) in [
        (
            "Land",
            "As this land enters, choose Elemental, Elf, Faerie, Giant, Goblin, Kithkin, Merfolk, or Treefolk.\n{T}: Add one mana of any color. Spend this mana only to cast a spell of the chosen type or activate an ability of a source of the chosen type.",
        ),
        (
            "Artifact",
            "As this artifact enters, choose artifact, creature, enchantment, instant, or sorcery.\nSpells you cast of the chosen type cost {1} less to cast.",
        ),
        (
            "Creature — Elephant",
            "As this creature enters, choose artifact, enchantment, instant, sorcery, or planeswalker.\nPlayers can't cast spells of the chosen type.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}
