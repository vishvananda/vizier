//! Replacements that run a body in place of an event (rule 614.1a).

use super::tests::probe_source;
use crate::oracle_node::CompilePath;

/// The card compiles on the node path, keeps one rule with an event body and
/// loads in a catalog.
fn lowered_body(type_line: &str, text: &str) -> crate::CompiledAbility {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.event_body.is_some())
        .expect("event body")
        .clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    ability
}

#[test]
fn a_body_runs_in_place_of_a_game_loss() {
    for (type_line, text) in [
        (
            "Creature",
            "If you would lose the game, instead exile this creature and your life total becomes equal to your starting life total.",
        ),
        (
            "Artifact",
            "If you would lose the game, instead exile this artifact and your life total becomes 1.",
        ),
    ] {
        let ability = lowered_body(type_line, text);
        assert_eq!(
            crate::decode_static_restriction(&ability.program),
            Ok(vizier_content_magic::StaticRestriction::ReplaceGameLossWithBody),
            "{text}"
        );
        assert_eq!(
            ability.event_body.unwrap().kind,
            vizier_rules::ProgramKind::TriggerResolution,
            "{text}"
        );
    }
}

/// Another player's loss, a body with a target and a loss that a spell
/// replaces have no rule of a permanent's controller.
#[test]
fn other_loss_replacements_have_no_event_body() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "If an opponent would lose the game, instead you gain 5 life.",
        "If you would lose the game, instead exile target creature.",
    ] {
        let result = compiler.compile(&probe_source("Artifact", text), &rules);
        assert!(
            !result.is_ok_and(|card| card
                .abilities
                .iter()
                .any(|ability| ability.event_body.is_some())),
            "{text}"
        );
    }
}

/// A damage rule with a body records whether its text reads what was
/// prevented or "that many", the damage (rules 615.5 and 615.12).
#[test]
fn a_body_runs_after_prevented_damage() {
    use vizier_content_magic::StaticRestriction;
    use vizier_rules::DamageChange;

    for (text, change) in [
        (
            "If damage would be dealt to you, prevent that damage and mill twice that many cards.",
            DamageChange::PreventAllForBodyOfDamage,
        ),
        (
            "If damage would be dealt to you, prevent that damage. You gain life equal to the damage prevented this way.",
            DamageChange::PreventAllForBody,
        ),
        (
            "If a source you control would deal damage to an opponent, prevent that damage and each opponent mills that many cards.",
            DamageChange::PreventAllForBodyOfDamage,
        ),
        (
            "If damage would be dealt to this enchantment, prevent that damage and put that many +1/+1 counters on it.",
            DamageChange::PreventAllForBodyOfDamage,
        ),
        (
            "If noncombat damage would be dealt to this creature, prevent that damage. Put a +1/+1 counter on this creature for each 1 damage prevented this way.",
            DamageChange::PreventAllForBody,
        ),
    ] {
        let type_line = if text.contains("this creature") {
            "Creature"
        } else {
            "Enchantment"
        };
        let ability = lowered_body(type_line, text);
        let Ok(StaticRestriction::DamageRule(rule)) =
            crate::decode_static_restriction(&ability.program)
        else {
            panic!("{text}: no damage rule");
        };
        assert_eq!(rule.change, change, "{text}");
    }
}

/// "For each 1 damage prevented this way" counts what the effect prevented
/// (rule 615.12), so a body that runs after the prevention puts the counters.
#[test]
fn counters_for_the_prevented_damage_have_a_body() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "If damage would be dealt to this creature, prevent that damage. Put a -1/-1 counter on this creature for each 1 damage prevented this way.";
    let result = compiler.compile(&probe_source("Creature", text), &rules);
    assert!(result.is_ok_and(|card| {
        card.abilities
            .iter()
            .any(|ability| ability.event_body.is_some())
    }));
}

/// A program takes the place of a draw as an event body. A body that names the
/// drawing opponent has none, because no body binds that player.
#[test]
fn a_program_takes_the_place_of_a_draw() {
    for text in [
        "If an opponent would draw a card except the first one they draw in each of their draw steps, instead you create a Treasure token.",
        "If you would draw a card, exile the top card of your library face down instead.",
        "If you would draw a card, look at the top three cards of your library instead. Put one of those cards into your hand and the rest on the bottom of your library in any order.",
        "If an opponent would draw a card except the first one they draw in each of their draw steps, instead that player skips that draw and you draw a card.",
    ] {
        let ability = lowered_body("Creature", text);
        assert!(
            matches!(
                crate::decode_static_restriction(&ability.program),
                Ok(vizier_content_magic::StaticRestriction::DrawRule(rule))
                    if rule.steps == [vizier_rules::DrawRuleStep::EventBody]
            ),
            "{text}"
        );
    }
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "If an opponent would draw a card, instead that player exiles the top card of their library.";
    let result = compiler.compile(&probe_source("Creature", text), &rules);
    assert!(!result.is_ok_and(|card| {
        card.abilities
            .iter()
            .any(|ability| ability.event_body.is_some())
    }));
}

/// The next draw of a resolution runs the rest of its text as the event body
/// of the ability that created the replacement.
#[test]
fn the_next_draw_of_a_resolution_runs_a_body() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "{1}: The next time you would draw a card this turn, you gain 5 life instead.",
        "{1}: The next time you would draw a card this turn, create a 2/2 green Bear creature token instead.",
    ] {
        let ability = lowered_body("Enchantment", text);
        assert!(
            vizier_content_magic::is_outside_game_card_draw_replacement(&ability.program),
            "{text}"
        );
    }
    // The body can name the target of the creating ability, and another
    // player can be the one who draws.
    for text in [
        "{1}: The next time you would draw a card this turn, this enchantment deals 2 damage to any target instead.",
        "At the beginning of each opponent's upkeep, the next time they would draw a card this turn, instead they exile the top card of their library. They may play it this turn.",
    ] {
        lowered_body("Enchantment", text);
    }
    // A replacement that lasts has no lowering here.
    let text = "Until end of turn, if target player would draw a card, instead that player skips that draw and you draw a card.";
    let result = compiler.compile(&probe_source("Instant", text), &rules);
    assert!(!result.is_ok_and(|card| {
        card.abilities
            .iter()
            .any(|ability| ability.event_body.is_some())
    }));
}

/// The instructions beside an exile in place of a death are the event body of
/// the rule, which can create a reflexive trigger. A body that reads the dead
/// creature and a move from anywhere have no owner.
#[test]
fn a_body_runs_as_a_death_becomes_an_exile() {
    lowered_body(
        "Creature",
        "If a nontoken creature an opponent controls would die, instead exile that card and create a 2/2 black Zombie creature token.",
    );
    lowered_body(
        "Creature",
        "If a creature an opponent controls would die, exile it instead. When you do, create a 1/1 green Saproling creature token.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "If a creature an opponent controls would die, instead exile it and put a number of +1/+1 counters equal to that creature's power on this creature.";
    let result = compiler.compile(&probe_source("Creature", text), &rules);
    assert!(!result.is_ok_and(|card| {
        card.abilities
            .iter()
            .any(|ability| ability.event_body.is_some())
    }));
}

/// A body has no ability that could choose before its program, so a look in it
/// chooses inside the program.
#[test]
fn a_look_in_place_of_a_draw_chooses_inside_the_body() {
    let ability = lowered_body(
        "Creature",
        "If you would draw a card, look at the top three cards of your library instead. Put one of those cards into your hand and the rest on the bottom of your library in any order.",
    );
    assert!(ability.spec.resolution_object_choice.is_none());
}
