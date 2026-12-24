//! Keywords that an ability grants, and the abilities of tokens: each test
//! states the accepted readings and a near reading that still refuses.
use super::context::Lowering;
use super::tests::audit;
use oracle_ir_grammar::model::ir;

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

fn refuses(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        audits.iter().any(|audit| audit.lowered.is_none()),
        "{text} must refuse"
    );
}

#[test]
fn flash_and_changeling_are_runtime_markers() {
    lowers(
        "Creature \u{2014} Elemental",
        "Whenever you cast a spell with flash, you gain 1 life.",
    );
    lowers("Instant", "Target creature gains flash until end of turn.");
    // No printed card gives changeling to another object, so the grant owner
    // reads the node.
    let mut lowering = Lowering::default();
    let changeling = ir::Ability::Keyword(ir::Keyword::Changeling);
    assert_eq!(
        super::continuous::granted_keyword_ability(&mut lowering, &changeling).unwrap(),
        crate::GrantedKeyword::Changeling
    );
}

#[test]
fn a_temporary_effect_grants_ward_with_its_trigger() {
    lowers(
        "Instant",
        "Target creature gains ward {2} until end of turn.",
    );
}

#[test]
fn a_permanent_grants_spell_abilities_to_your_spells() {
    for text in [
        "Artifact creature spells you cast have affinity for artifacts.",
        "Spells you cast have affinity for Goats.",
        "The first historic spell you cast each turn has convoke.",
        "Noncreature spells you cast have improvise.",
        "Instant and sorcery spells you cast have storm.",
    ] {
        lowers("Artifact", text);
    }
}

#[test]
fn a_predefined_token_has_the_ability_of_its_name() {
    for text in [
        "Create a Junk token.",
        "Create a Shard token.",
        "Create two 3/3 green Centaur creature tokens with protection from black.",
    ] {
        lowers("Sorcery", text);
    }
    refuses(
        "Sorcery",
        "Create a 3/3 green Centaur creature token with protection from creatures.",
    );
}

#[test]
fn a_loss_of_hexproof_includes_every_hexproof_from() {
    lowers(
        "Artifact",
        "{1}: Permanents your opponents control lose hexproof and indestructible until end of turn.",
    );
    // The words of Shay Cormac: protection and ward are families of
    // abilities that no marker removes.
    refuses(
        "Artifact",
        "{1}: Permanents your opponents control lose hexproof, indestructible, protection, shroud, and ward until end of turn.",
    );
}

#[test]
fn undaunted_is_a_keyword_of_the_spell() {
    lowers("Sorcery", "Undaunted\nDestroy all creatures.");
}

#[test]
fn recover_pays_to_return_the_card_or_exiles_it() {
    lowers("Instant", "You gain 4 life.\nRecover {1}{W}");
    refuses(
        "Instant",
        "You gain 4 life.\nRecover\u{2014}Pay half your life, rounded up.",
    );
}

/// A source that lists the keyword, as card metadata does, compiles too.
#[test]
fn a_listed_keyword_is_carried_by_its_ability() {
    for (keyword, text) in [
        ("Undaunted", "Undaunted\nDestroy all creatures."),
        ("Recover", "You gain 4 life.\nRecover {1}{W}"),
    ] {
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f4a1",
            "name": "Keyword Probe",
            "layout": "normal",
            "mana_cost": "{3}{W}",
            "type_line": "Sorcery",
            "oracle_text": text,
            "keywords": [keyword],
        }))
        .expect("card source");
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (_, result) = compiler.compile_with_path(&source, &rules);
        assert!(result.is_ok(), "{text}: {result:?}");
    }
}

#[test]
fn a_keyword_number_that_the_card_defines_is_read() {
    lowers(
        "Creature \u{2014} Human Warrior",
        "Firebending X, where X is the number of creatures you control.",
    );
    lowers(
        "Creature \u{2014} Ogre Shaman",
        "Devour X, where X is the number of creatures devoured this way",
    );
    lowers(
        "Creature \u{2014} Human Samurai",
        "This creature has bushido X, where X is the number of attacking creatures.",
    );
}

#[test]
fn counters_go_on_as_a_permanent_turns_face_up() {
    lowers(
        "Creature \u{2014} Fish",
        "As this creature is turned face up, put four +1/+1 counters on it.",
    );
}

#[test]
fn transfigure_and_fortify_are_sorcery_activations() {
    lowers("Creature \u{2014} Zombie", "Transfigure {1}{B}{B}");
    lowers("Artifact \u{2014} Fortification", "Fortify {3}");
}

#[test]
fn devour_names_what_it_sacrifices() {
    for text in ["Devour artifact 1", "Devour land 3", "Devour Food 3"] {
        lowers("Creature — Hydra", text);
    }
}
