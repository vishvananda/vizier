//! A resolving spell gives an object a whole triggered ability for a turn.
use crate::oracle_node::CompilePath;
use crate::oracle_node::attachment::companion_ordinal;
use vizier_content_magic::StaticOperation;

fn compile(text: &str) -> (CompilePath, Option<crate::CompiledCard>) {
    compile_as("Instant", text)
}

fn compile_as(type_line: &str, text: &str) -> (CompilePath, Option<crate::CompiledCard>) {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f001",
        "name":"Granted Trigger Probe", "layout":"normal", "mana_cost":"{B}",
        "type_line":type_line, "oracle_text":text
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    (path, result.ok())
}

/// The spell and its companion, which the spell grants by ordinal.
fn assert_grants_one_trigger(text: &str) {
    assert_grants_one_trigger_as("Instant", text);
}

fn assert_grants_one_trigger_as(type_line: &str, text: &str) {
    let (path, card) = compile_as(type_line, text);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.expect(text);
    assert_eq!(card.abilities.len(), 2, "{text}");
    let granted = card
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .expect(text);
    assert!(!granted.intrinsic);
    assert_eq!(granted.ordinal, companion_ordinal(0));
    assert!(card.abilities[0].continuous_programs.iter().any(|program| matches!(
        vizier_content_magic::decode_static_operation(program),
        Ok(StaticOperation::GrantAbility { ordinal, independent: true, only_if_no_rampage: false })
            if ordinal == granted.ordinal
    )));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_death_trigger_is_a_linked_ability_of_the_spell() {
    assert_grants_one_trigger(
        "Until end of turn, target creature gets +2/+0 and gains \"When this creature dies, return it to the battlefield tapped under its owner's control.\"",
    );
}

#[test]
fn each_of_two_targets_gains_a_combat_damage_trigger() {
    assert_grants_one_trigger(
        "Until end of turn, up to two target creatures you control each gain \"Whenever this creature deals combat damage to a player, draw a card.\"",
    );
}

#[test]
fn a_fixed_set_gains_an_attack_trigger() {
    assert_grants_one_trigger(
        "Until end of turn, creatures you control get +2/+2 and gain menace and \"Whenever this creature attacks, you gain 1 life.\"",
    );
}

#[test]
fn a_trigger_granted_with_no_end_is_the_same_linked_ability() {
    assert_grants_one_trigger_as(
        "Snow Creature — Spirit",
        "{S}{S}{S}{S}: If this creature is an Angel, put two +1/+1 counters on it and it gains \"Whenever this creature deals combat damage to a player, draw a card.\"",
    );
}

#[test]
fn a_granted_trigger_takes_each_duration() {
    assert_grants_one_trigger(
        "Until your next turn, target creature gains \"When this creature dies, draw a card.\"",
    );
}

#[test]
fn two_quoted_abilities_are_two_companions_of_one_spell() {
    let text = "Until end of turn, target creature gains \"When this creature dies, draw a card.\" and \"Whenever this creature attacks, you gain 1 life.\"";
    let (path, card) = compile(text);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.expect(text);
    assert_eq!(card.abilities.len(), 3, "{text}");
    for ordinal in [
        companion_ordinal(0),
        crate::compiler_ability_grant::grant_ordinal(0, 1),
    ] {
        assert!(card.abilities.iter().any(|ability| {
            ability.ordinal == ordinal && ability.spec.trigger.is_some() && !ability.intrinsic
        }));
        assert!(card.abilities[0].continuous_programs.iter().any(|program| matches!(
            vizier_content_magic::decode_static_operation(program),
            Ok(StaticOperation::GrantAbility { ordinal: granted, independent: true, only_if_no_rampage: false })
                if granted == ordinal
        )));
    }
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn grants_that_the_engine_cannot_hold_exactly_stay_refused() {
    for text in [
        // The granted ability names the player who cast the spell.
        "Until end of turn, permanents your opponents control gain \"When this permanent deals damage to the player who cast Granted Trigger Probe, sacrifice this permanent. You lose 2 life.\"",
        // A limit that a resolution grant does not count.
        "Until end of turn, target creature gains \"Whenever this creature attacks, you gain 1 life. This ability triggers only once each turn.\"",
        // The limit stays refused beside a second granted ability.
        "Until end of turn, target creature gains \"When this creature dies, draw a card.\" and \"Whenever this creature attacks, you gain 1 life. This ability triggers only once each turn.\"",
    ] {
        assert!(compile(text).1.is_none(), "{text}");
    }
}

/// Rule 702.96a: the overloaded spell has no target and gives the ability to
/// each creature that its controller controls. Both forms grant the one
/// companion.
#[test]
fn both_forms_of_an_overload_spell_grant_the_companion() {
    let text = "Until end of turn, target creature you control gains \"When this creature dies, draw a card.\"\nOverload {2}{B}{B}";
    let (path, card) = compile(text);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.expect(text);
    assert_eq!(card.abilities.len(), 2, "{text}");
    let [normal, overloaded] = card.abilities[0].modes.as_slice() else {
        panic!("{:?}", card.abilities[0].modes)
    };
    assert_eq!((normal.targets.len(), overloaded.targets.len()), (1, 0));
    for mode in [normal, overloaded] {
        assert!(mode.continuous_programs.iter().any(|program| matches!(
            vizier_content_magic::decode_static_operation(program),
            Ok(StaticOperation::GrantAbility { ordinal, independent: true, only_if_no_rampage: false })
                if ordinal == companion_ordinal(0)
        )));
    }
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_resolved_grant_reads_the_events_that_a_static_grant_reads() {
    for text in [
        "Until end of turn, target creature gains \"Whenever you cast a spell, you gain 1 life.\"",
        "Until end of turn, another target creature you control gains \"When this creature deals combat damage, sacrifice it.\"",
    ] {
        assert_grants_one_trigger(text);
    }
}

#[test]
fn toxic_is_granted_as_the_ability_it_is() {
    let (_, compiled) = compile("Until end of turn, target creature gets +1/+3 and gains toxic 1.");
    assert!(compiled.is_some());
}

#[test]
fn a_fixed_set_gains_protection_as_one_ability_each() {
    let (_, compiled) = compile(
        "Creatures you control gain protection from non-Human creatures until end of turn.",
    );
    assert!(compiled.is_some());
}
