//! Tests for newly lowered AST forms.

use crate::gather::Gather as _;
use vizier_content_magic::{DefinitionCatalog, StaticRestriction, decode_static_restriction};
use vizier_rules::{ProhibitedAct, ProhibitedPlayers};

use super::CompilePath;

fn source(type_line: &str, text: &str) -> crate::CardSource {
    super::tests::probe_source(type_line, text)
}

fn catalog(type_line: &str, text: &str) -> DefinitionCatalog {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn restrictions(catalog: &DefinitionCatalog) -> Vec<StaticRestriction> {
    catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|program| catalog.program(*program))
        .filter_map(|program| decode_static_restriction(program).ok())
        .gather()
}

#[test]
fn draw_prohibition_binds_printed_players() {
    for (type_line, text, expected) in [
        (
            "Creature — Wizard",
            "Players can't draw cards.",
            ProhibitedPlayers::EachPlayer,
        ),
        (
            "Creature — Wizard",
            "You can't draw cards.",
            ProhibitedPlayers::Controller,
        ),
        (
            "Creature — Wizard",
            "Your opponents can't draw cards.",
            ProhibitedPlayers::Opponents,
        ),
        (
            "Enchantment — Aura",
            "Enchant player\nEnchanted player can't draw cards.",
            ProhibitedPlayers::EnchantedPlayer,
        ),
    ] {
        let found = restrictions(&catalog(type_line, text));
        assert!(
            found.contains(&StaticRestriction::Prohibition {
                act: ProhibitedAct::Draw(expected),
                predicate: None,
                words: Vec::new(),
            }),
            "{text}: {found:?}"
        );
    }
    let combo = restrictions(&catalog(
        "Enchantment",
        "Players can't draw cards or gain life.",
    ));
    assert!(
        combo.contains(&StaticRestriction::Prohibition {
            act: ProhibitedAct::Draw(ProhibitedPlayers::EachPlayer),
            predicate: None,
            words: Vec::new(),
        }),
        "draw arm: {combo:?}"
    );
    assert!(
        combo.contains(&StaticRestriction::PlayersCantGainLife),
        "life arm: {combo:?}"
    );
    // Round-trip the wire tag of Draw.
    for players in [
        ProhibitedPlayers::EachPlayer,
        ProhibitedPlayers::Controller,
        ProhibitedPlayers::Opponents,
        ProhibitedPlayers::EnchantedPlayer,
    ] {
        let (act, tag) = ProhibitedAct::Draw(players).tags();
        assert_eq!(
            ProhibitedAct::from_tags(act, tag),
            Some(ProhibitedAct::Draw(players))
        );
    }
}

#[test]
fn attach_only_to_lowers_described_hosts() {
    for text in [
        "This Equipment can be attached only to a creature with power 3 or greater.\nEquip {2}",
        "This Equipment can be attached only to a creature with toughness 4 or greater.\nEquip {3}",
        "This Equipment can be attached only to a legendary creature.\nEquip {2}",
    ] {
        let found = restrictions(&catalog("Artifact — Equipment", text));
        assert!(
            found.iter().any(|restriction| matches!(
                restriction,
                StaticRestriction::Prohibition {
                    act: ProhibitedAct::AttachOnlyTo,
                    predicate: Some(_),
                    words,
                } if words.is_empty()
            )),
            "{text}: {found:?}"
        );
    }
    let (act, tag) = ProhibitedAct::AttachOnlyTo.tags();
    assert_eq!(
        ProhibitedAct::from_tags(act, tag),
        Some(ProhibitedAct::AttachOnlyTo)
    );
}

#[test]
fn auras_that_enter_attached_to_described_hosts_need_no_test_of_their_own() {
    catalog(
        "Sorcery",
        "Return each Aura card from your graveyard to the battlefield. Only creatures can be enchanted this way.",
    );
    // Without that arrival nothing decides what an Aura could enchant.
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "You may cast Aura spells with enchant creature as though they had flash.";
    let (_, result) = compiler.compile_with_path(&source("Creature", text), &rules);
    assert!(result.is_err(), "{text}");
}
