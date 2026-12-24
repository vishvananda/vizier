//! Mechanics that need a game part of their own: what lowers, and the named
//! engine part of each refusal.

use vizier_rules::{ActionKind, Operation};

use crate::oracle_node::context::NodeCapability;
use crate::{CardSource, OracleGrammarCompiler};

fn source(type_line: &str, text: &str, keywords: &[&str]) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000b001", "name": "Node Probe",
        "layout": "normal", "mana_cost": "{1}{R}", "type_line": type_line,
        "oracle_text": text, "keywords": keywords,
    }))
    .expect("card source")
}

/// Whether the card compiles on the node path and links into a catalog.
fn links(type_line: &str, text: &str, keywords: &[&str]) -> bool {
    let compiler = OracleGrammarCompiler::shared().expect("bundled grammar");
    let rules = crate::default_ruleset().expect("ruleset");
    let Ok(card) = compiler
        .compile_with_path(&source(type_line, text, keywords), &rules)
        .1
    else {
        return false;
    };
    let linked =
        crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).expect("linked rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid catalog");
    true
}

/// The named engine gap of some refusal of this card.
fn refuses_for(type_line: &str, text: &str, gap: &'static str) {
    let audits = super::tests::audit(type_line, text);
    assert!(
        audits.iter().any(|ability| ability
            .refusals
            .iter()
            .any(|refusal| refusal.capability == NodeCapability::Engine(gap))),
        "{text}: {audits:?}"
    );
}

#[test]
fn damage_cant_be_prevented_is_one_action_of_this_turn() {
    for (type_line, text) in [
        (
            "Instant",
            "Damage can't be prevented this turn. Node Probe deals 3 damage to any target.",
        ),
        (
            "Creature — Giant",
            "When this creature enters, damage can't be prevented this turn.",
        ),
    ] {
        assert!(links(type_line, text, &[]), "{text}");
    }
    let compiler = OracleGrammarCompiler::shared().expect("bundled grammar");
    let rules = crate::default_ruleset().expect("ruleset");
    let card = compiler
        .compile_with_path(
            &source("Sorcery", "Damage can't be prevented this turn.", &[]),
            &rules,
        )
        .1
        .expect("card");
    assert!(card.abilities.iter().any(|ability| {
        ability.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ForbidDamagePreventionThisTurn,
                    ..
                }
            )
        })
    }));
}

#[test]
fn beam_me_up_is_a_graveyard_cast_that_returns_a_creature() {
    let text = "Draw a card.\nBeam me up {2}{U} (You may cast this card from your graveyard for {2}{U} if you also return a creature you control to its owner's hand. Then exile this spell.)";
    let compiler = OracleGrammarCompiler::shared().expect("bundled grammar");
    let rules = crate::default_ruleset().expect("ruleset");
    let card = compiler
        .compile_with_path(&source("Sorcery", text, &["Beam me up"]), &rules)
        .1
        .expect("card");
    let face = &card.card.faces[0];
    assert!(face.flashback_cost.is_some());
    assert_eq!(face.flashback_additional_costs.len(), 1);
    assert!(
        card.card
            .keywords
            .iter()
            .any(|keyword| keyword == "Beam me up")
    );
    assert!(links("Sorcery", text, &["Beam me up"]));
    // A permanent spell is not exiled by the keyword.
    assert!(!links("Creature — Human", text, &["Beam me up"]));
}

#[test]
fn a_game_part_the_engine_lacks_is_named() {
    refuses_for(
        "Sorcery",
        "You get a two-time boon with \"Whenever you sacrifice one or more permanents, seek a nonland card.\"\nCreate a Food token.",
        "no delayed trigger with a number of uses",
    );
    refuses_for(
        "Creature — Human Knight",
        "Whenever this creature deals combat damage to a player, that player gets a one-time boon with \"When you cast a noncreature spell, you may pay {1}. If you don't, each opponent draws a card.\"",
        "no delayed trigger that another player controls",
    );
}

#[test]
fn paradigm_adds_the_first_main_phase_cast_to_the_face() {
    let text = "Each player loses 1 life.\nParadigm (Then exile this spell. After you first resolve a spell with this name, you may cast a copy of it from exile without paying its mana cost at the beginning of each of your first main phases.)";
    let compiler = OracleGrammarCompiler::shared().expect("bundled grammar");
    let rules = crate::default_ruleset().expect("ruleset");
    let card = compiler
        .compile_with_path(&source("Sorcery", text, &["Paradigm"]), &rules)
        .1
        .expect("card");
    let companion = card
        .abilities
        .iter()
        .find(|ability| ability.ordinal == vizier_content_magic::cipher_program::PARADIGM_ORDINAL)
        .expect("paradigm ability");
    assert!(!companion.intrinsic);
    assert_eq!(
        companion.program,
        vizier_content_magic::cipher_program::cast_copy_program()
    );
    assert!(links("Sorcery", text, &["Paradigm"]));
}

#[test]
fn a_keyword_action_without_its_engine_part_is_named() {
    refuses_for(
        "Sorcery",
        "Each player loses 1 life.\nEpic",
        "no copy of a resolved spell at each upkeep",
    );
    refuses_for(
        "Creature — Squirrel",
        "When this creature enters, you may forage. If you do, draw a card.",
        "no choice between the two ways to forage",
    );
    refuses_for(
        "Creature — Drake",
        "When this creature enters, exchange control of this creature and up to one target creature an opponent controls. If you don't or can't make an exchange, sacrifice this creature. This ability still resolves if its target becomes illegal.",
        "no receipt of whether control was exchanged",
    );
    refuses_for(
        "Sorcery",
        "Open an Attraction.",
        "no attraction deck without the lit numbers of each printing",
    );
}
