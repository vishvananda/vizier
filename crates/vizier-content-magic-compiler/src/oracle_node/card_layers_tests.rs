//! Affected sets that name objects outside the battlefield (rules 113.6 and
//! 613.1).

use vizier_content_magic::{StaticObjectRelation, StaticZoneSubject, StaticZones};

use super::CompilePath;

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

/// The zone domains of the card, with its catalog validated.
fn domains(type_line: &str, text: &str) -> Vec<(u8, StaticZoneSubject)> {
    let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let domains = card
        .abilities
        .iter()
        .filter_map(|ability| ability.static_selector.as_ref())
        .filter_map(|selector| selector.object_relation.zone_domain())
        .map(|domain| (domain.zones.bits(), domain.subject))
        .collect::<Vec<_>>();
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    domains
}

#[test]
fn creature_spells_and_owned_cards_take_their_own_domains() {
    let text = "Creatures you control are artifacts in addition to their other types. The same is true for creature spells you control and creature cards you own that aren't on the battlefield.";
    let found = domains("Enchantment", text);
    assert!(
        found.contains(&(StaticZones::STACK.bits(), StaticZoneSubject::Objects)),
        "{found:?}"
    );
    assert!(
        found.contains(&(
            StaticZones::OFF_BATTLEFIELD.bits(),
            StaticZoneSubject::Cards
        )),
        "{found:?}"
    );
}

#[test]
fn a_change_of_cards_that_no_layer_carries_is_refused() {
    // A power change of cards is no characteristic that a card defines.
    let text = "Creature cards you own that aren't on the battlefield get +1/+1.";
    assert!(compile("Enchantment", text).is_err(), "{text}");
}

#[test]
fn a_permanent_selection_keeps_its_own_relation() {
    let card = compile(
        "Artifact",
        "All permanents are artifacts in addition to their other types.",
    )
    .unwrap();
    assert!(card.abilities.iter().any(|ability| {
        ability
            .static_selector
            .as_ref()
            .is_some_and(|selector| selector.object_relation == StaticObjectRelation::Any)
    }));
}

#[test]
fn a_rule_that_gives_spells_cascade_links_its_trigger() {
    for text in [
        "Enchantment spells you cast from your hand have cascade.",
        "The first spell you cast each turn has cascade.",
        "Spells you cast with mana value 6 or greater have cascade.",
        "Colorless spells you cast from your hand with mana value 7 or greater have \"Cascade, cascade.\"",
    ] {
        let card = compile("Enchantment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let triggers = card
            .abilities
            .iter()
            .filter(|ability| {
                ability
                    .link
                    .is_some_and(|link| link.role == vizier_content_magic::GRANTED_SPELL_LINK_ROLE)
            })
            .count();
        assert_eq!(triggers, 1, "{text}");
        let rules = crate::default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn a_card_of_a_hand_or_a_graveyard_takes_an_activated_ability() {
    // The grant is a rule about the cards of the zone, so no layer selects
    // them. The cases of Sedris, the Traitor King play such a grant.
    for text in [
        "Each creature card in your hand has cycling {1}{U}.",
        "Each Sliver creature card in your graveyard has unearth {2}.",
    ] {
        assert_eq!(domains("Enchantment", text), vec![], "{text}");
    }
    // A card there has no use for a static or a triggered ability.
    assert!(compile("Enchantment", "Each creature card in your hand has flying.").is_err());
}

#[test]
fn a_card_filter_reads_the_printed_keywords() {
    let text = "Return up to two creature cards with flying from your graveyard to your hand.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    // A card outside the battlefield is not tapped.
    let text = "Return up to two tapped creature cards from your graveyard to your hand.";
    assert!(compile("Sorcery", text).is_err(), "{text}");
}
