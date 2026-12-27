//! Cost lists: each part lowers by itself, and the list lowers when one payment
//! can fill it.
use super::context::NodeCapability;
use super::tests::audit;
use crate::{AdditionalCostExtension, AdditionalCostSpec};

fn lowers(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

fn refuses(type_line: &str, text: &str, capability: NodeCapability) {
    let audits = audit(type_line, text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability == capability),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

#[test]
fn parts_over_different_pools_share_one_payment() {
    lowers(
        "Enchantment",
        "{B}{B}, Pay 2 life, Sacrifice a Swamp: Return target creature card from your graveyard to the battlefield.",
    );
    lowers(
        "Artifact",
        "{T}, Pay 2 life, Discard a card, Sacrifice a creature: Create a 5/5 black Demon creature token with flying.",
    );
}

#[test]
fn counters_and_the_source_leave_in_one_payment() {
    lowers(
        "Enchantment",
        "Remove three quest counters from this enchantment and sacrifice it: Draw two cards.",
    );
}

#[test]
fn a_part_with_its_own_choice_does_not_join_a_list() {
    refuses(
        "Creature — Ooze",
        "Remove a +1/+1 counter from a creature you control, Sacrifice a creature: Draw a card.",
        super::casting::components::UNPAYABLE_LIST,
    );
}

#[test]
fn ward_takes_a_list_of_cost_parts() {
    for (type_line, text) in [
        ("Creature — Human Rogue", "Ward—Sacrifice a creature."),
        (
            "Creature — Eldrazi",
            "Ward—Sacrifice a permanent with mana value 1 or greater.",
        ),
        ("Creature — Human Pirate", "Ward—{2}, Pay 2 life."),
        ("Creature — Goblin Warlock", "Ward—Blight 2."),
        ("Creature — Human Knight", "Ward—Discard a card at random."),
    ] {
        lowers(type_line, text);
    }
}

#[test]
fn ward_names_the_part_that_no_payment_has() {
    refuses(
        "Legendary Creature — Human Snake Villain",
        "Deathtouch\nWard—Get five poison counters. (A player with ten or more poison counters loses the game.)\nWhenever another creature you control with deathtouch dies, each opponent sacrifices a nontoken creature of their choice.",
        NodeCapability::Engine("a cost part that gives the payer counters"),
    );
    refuses(
        "Artifact Creature — Phyrexian Wurm",
        "Ward—Pay life equal to this creature's toughness.",
        NodeCapability::Engine("a cost amount that reads the source's power"),
    );
}

#[test]
fn an_alternative_cost_takes_two_different_cards() {
    lowers(
        "Instant",
        "You may discard an Island card and another card rather than pay this spell's mana cost.\nCounter target spell.",
    );
}

#[test]
fn a_flashback_cost_names_the_part_that_no_payment_has() {
    // One number cannot be both the {X} of the mana and the count.
    refuses(
        "Sorcery",
        "Draw a card.\nFlashback\u{2014}{X}{R}, Sacrifice X Mountains.",
        NodeCapability::Engine("an X object count in a flashback cost"),
    );
}

#[test]
fn a_flashback_cost_takes_parts_beside_its_mana() {
    for text in [
        "Draw two cards.\nFlashback\u{2014}{1}{U}, Pay 3 life.",
        "Draw a card.\nFlashback\u{2014}Sacrifice a Mountain.",
        "Draw a card.\nFlashback\u{2014}Sacrifice three creatures.",
        "Draw a card.\nFlashback\u{2014}Tap three untapped creatures you control.",
        "Draw a card.\nFlashback\u{2014}{1}{U/R}{U/R}, Discard a card.",
    ] {
        lowers("Sorcery", text);
    }
}

#[test]
fn a_cost_names_the_operand_that_no_payment_states() {
    for (text, gap) in [
        (
            "Pay half your life, rounded down: You gain 1 life.",
            "a cost amount that reads the game state",
        ),
        // The activator announces this X, but a mana ability asks for no
        // number.
        (
            "{T}, Tap X untapped artifacts you control: Add {C}.",
            "a cost with a number that the payer fixes in a mana ability",
        ),
    ] {
        refuses("Artifact", text, NodeCapability::Engine(gap));
    }
    lowers(
        "Artifact",
        "{B}, Sacrifice two Blood tokens: You gain 1 life.",
    );
    lowers("Artifact", "Mill a card: You gain 1 life.");
    // The activator announces this X as the number sacrificed (rule 107.3a).
    lowers("Artifact", "{T}, Sacrifice X lands: You gain 1 life.");
    lowers(
        "Artifact",
        "{T}, Tap X untapped artifacts you control: You gain 1 life.",
    );
    lowers(
        "Artifact",
        "{2}, Exile the top card of your library: You gain 1 life.",
    );
}

/// "Half your life, rounded up" is a number that the game fixes, so the part
/// is one point of life, counted.
#[test]
fn half_your_life_is_a_counted_life_payment() {
    let source = super::tests::probe_source(
        "Artifact",
        "Pay half your life, rounded up: You gain 1 life.",
    );
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile_with_path(&source, &crate::default_ruleset().expect("ruleset"));
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.expect("half life cost");
    let costs = &card.abilities[0].spec.additional_costs;
    assert!(
        matches!(
            costs.as_slice(),
            [AdditionalCostSpec::Extension(AdditionalCostExtension::Counted {
                each,
                amount: vizier_content_magic::CostAmount::HalfLife,
                reduces: 0,
            })] if matches!(
                each.as_ref(),
                AdditionalCostSpec::PayLife(crate::NumberExpr::Constant(1))
            )
        ),
        "{costs:?}"
    );
}

/// The face holds these parts, so the pack must register the names that only
/// they read: no ability of the card names a Mountain.
#[test]
fn a_flashback_part_that_names_a_subtype_packs_and_loads() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007235","name":"Generic Dart","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Generic Dart deals 1 damage to any target.\nFlashback\u2014Sacrifice a Mountain.","keywords":["Flashback"]}"#;
    let compiled = crate::compile_json_line(source, &ruleset).expect("flashback compiles");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let pack = crate::compile_cardpack_artifact(source, &evidence).expect("cardpack");
    let loaded = crate::load_cardpack(&pack).expect("load cardpack");
    assert_eq!(loaded.catalog.faces[0].flashback_additional_costs.len(), 1);
}

#[test]
fn an_optional_casting_cost_is_a_list_of_parts() {
    lowers(
        "Instant",
        "Buyback\u{2014}Discard two cards.\nCounter target spell.",
    );
    lowers(
        "Instant \u{2014} Arcane",
        "Target creature gets +1/+0 and gains first strike until end of turn.\nSplice onto Arcane\u{2014}Tap an untapped white creature you control.",
    );
}

#[test]
fn a_counted_untap_and_a_counted_return_read_their_pools() {
    lowers(
        "Artifact",
        "{W}, {T}, Untap a tapped creature you control: Create a 1/1 green and white Citizen creature token.",
    );
    lowers(
        "Creature \u{2014} Kraken",
        "Return three snow lands you control to their owner's hand: Return this creature to its owner's hand.",
    );
    refuses(
        "Creature \u{2014} Merfolk",
        "{T}, Untap a tapped land an opponent controls: Add one mana of any type that land could produce.",
        NodeCapability::Engine("an untap of a permanent that another player controls"),
    );
}

#[test]
fn a_part_that_the_engine_pays_in_another_form_lowers() {
    // Blight is this counter placement; crew is this total-power tap.
    lowers(
        "Creature",
        "{2}{R}, {T}, Put a -1/-1 counter on a creature you control: This creature deals 2 damage to any target.",
    );
    lowers(
        "Creature",
        "Tap any number of untapped creatures you control other than this creature with total power 10 or greater: This creature gets +20/+20 until end of turn.",
    );
    lowers("Creature", "Waterbend {3}, {T}: Draw a card.");
}
