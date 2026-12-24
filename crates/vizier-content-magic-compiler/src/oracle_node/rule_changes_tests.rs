//! A static rule that a resolving effect keeps for a duration, and the rules
//! of one sentence (rules 508.1c, 509.1b and 611.2a).
use super::context::NodeCapability;
use crate::oracle_node::CompilePath;

fn source(type_line: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000cc01","name":"Rule Change Witness","layout":"normal","mana_cost":"{0}","type_line":type_line,"power":"2","toughness":"4","oracle_text":text})).unwrap()
}

fn timed_rules(type_line: &str, text: &str) -> Vec<vizier_content_magic::StaticRestriction> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
        .programs
        .iter()
        .filter_map(vizier_content_magic::decode_timed_object_rule)
        .map(|(_, restriction)| restriction)
        .collect()
}

fn refused(type_line: &str, text: &str, capability: NodeCapability) {
    let audits = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&source(type_line, text))
        .unwrap();
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability == capability),
        "{text}: {audits:?}"
    );
}

#[test]
fn block_capacity_for_a_turn_is_the_static_restriction() {
    use vizier_content_magic::StaticRestriction as Restriction;
    assert_eq!(
        timed_rules(
            "Creature — Chimera",
            "{1}{W}: This creature can block an additional creature this turn.",
        ),
        vec![Restriction::AdditionalBlockCapacity { additional: 1 }]
    );
    assert_eq!(
        timed_rules(
            "Instant",
            "Target creature can block any number of creatures this turn.",
        ),
        vec![Restriction::CanBlockAnyNumber]
    );
    assert_eq!(
        timed_rules(
            "Instant",
            "Target creature gets +2/+6 until end of turn and can block any number of creatures this turn.",
        ),
        vec![Restriction::CanBlockAnyNumber]
    );
}

#[test]
fn combat_damage_rules_for_a_turn_are_static_restrictions() {
    use vizier_content_magic::StaticRestriction as Restriction;
    assert_eq!(
        timed_rules(
            "Creature — Elemental",
            "{W/U}: Target creature you control assigns combat damage equal to its toughness rather than its power this turn.",
        ),
        vec![Restriction::AssignCombatDamageUsingToughness]
    );
    // The player chooses as the ability resolves (rule 608.2d), and the
    // effect then assigns the damage in every case. The engine only offers
    // that assignment as a choice.
    refused(
        "Creature — Wurm",
        "{G}{G}, Discard a card: You may have this creature assign its combat damage this turn as though it weren't blocked.",
        NodeCapability::Engine("mandatory combat damage assignment as though unblocked"),
    );
}

#[test]
fn two_rules_of_one_sentence_are_two_rule_effects() {
    assert!(
        timed_rules(
            "Instant",
            "Target creature can't attack or block this turn."
        )
        .is_empty()
    );
}

/// The restrictions that the programs of the compiled card state.
fn stated(type_line: &str, text: &str) -> Vec<vizier_rules::RestrictionKind> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
        .programs
        .iter()
        .flat_map(|program| program.operations.iter())
        .filter_map(|operation| {
            if let vizier_rules::Operation::EmitRestriction { kind, .. } = operation {
                Some(*kind)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn a_static_combat_requirement_is_a_contribution() {
    use vizier_rules::RestrictionKind as Kind;
    let goaded = stated(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature gets +2/+2 and is goaded.\nWhenever enchanted creature attacks, you scry 2.",
    );
    assert!(goaded.contains(&Kind::Goaded), "{goaded:?}");
    let blocks = stated(
        "Artifact Creature — Wall",
        "Defender\nThis creature blocks each combat if able.",
    );
    assert!(blocks.contains(&Kind::BlocksEachCombatIfAble), "{blocks:?}");
    let both = stated(
        "Artifact Creature — Golem",
        "Vigilance\nThis creature attacks or blocks each combat if able.",
    );
    assert!(
        both.contains(&Kind::AttacksEachCombatIfAble)
            && both.contains(&Kind::BlocksEachCombatIfAble),
        "{both:?}"
    );
    let group = stated(
        "Enchantment",
        "All creatures attack each combat if able.\nAll creatures block each combat if able.",
    );
    assert!(
        group.contains(&Kind::AttacksEachCombatIfAble)
            && group.contains(&Kind::BlocksEachCombatIfAble),
        "{group:?}"
    );
}

/// Rule 509.1c. One creature that the words describe blocks the equipped
/// creature if one can.
#[test]
fn a_block_requirement_by_described_creatures_is_stated() {
    use vizier_content_magic::{RuleOperand, StaticOperation};
    let text = "Equipped creature gets +3/+1 and must be blocked by an Eldrazi if able.\nEquip {4}";
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source("Artifact — Equipment", text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let required: Vec<_> = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter_map(|part| catalog.program(part.program))
        .filter_map(|program| {
            if let Ok(StaticOperation::RequiredBlockers { each, operands, .. }) =
                vizier_content_magic::decode_static_operation(program)
            {
                Some((each, operands))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        required,
        [(false, vec![RuleOperand::Word("Eldrazi".into())])]
    );
}

#[test]
fn a_requirement_or_limit_that_no_declaration_reads_is_refused() {
    // The blockers are a test of a value that no rule operand states.
    refused(
        "Artifact — Equipment",
        "Equipped creature gets +3/+1 and must be blocked by a creature with power equal to this Equipment's mana value if able.",
        NodeCapability::Engine("block requirement by described creatures"),
    );
    refused(
        "Creature — Cat",
        "This creature can't attack unless a black or green creature also attacks.",
        NodeCapability::Engine("companion requirement over described creatures"),
    );
}

#[test]
fn a_targeted_exert_callback_is_the_exert_trigger() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "Flying, haste\nYou may exert this creature as it attacks. When you do, it deals 4 damage to target non-Dragon creature an opponent controls.";
    let (path, card) = grammar.compile_with_path(&source("Creature — Dragon", text), &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let exerted = catalog.abilities.iter().any(|ability| {
        ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == vizier_content_magic::TriggerEventKind::ExertedAsAttacker
        })
    });
    assert!(exerted);
}

#[test]
fn a_rule_that_no_reader_states_names_the_engine_part() {
    refused(
        "Creature — Human",
        "This creature can't have counters put on it.",
        NodeCapability::Engine("prohibition on placing counters"),
    );
}

#[test]
fn a_rule_that_no_contribution_holds_stands_beside_the_others() {
    for (type_line, text) in [
        (
            "Artifact",
            "{1}, {T}: Until your next turn, target creature can't attack or block and its activated abilities can't be activated.",
        ),
        (
            "Sorcery",
            "Target creature gets +5/+5 until end of turn and must be blocked this turn if able.",
        ),
        (
            "Creature — Beast",
            "Whenever this creature attacks, target creature defending player controls blocks it this combat if able.",
        ),
        (
            "Artifact",
            "{3}{W}, {T}: For as long as this artifact remains tapped, another target permanent loses all abilities and can't attack or block.",
        ),
    ] {
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = grammar.compile_with_path(&source(type_line, text), &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn an_attack_ban_that_names_planeswalkers_keeps_them() {
    use vizier_content_magic::StaticOperation as Operation;
    for (type_line, text) in [
        (
            "Creature — Human Knight",
            "Survivors your opponents control can't block, and they can't attack you or planeswalkers you control.",
        ),
        (
            "Enchantment — Aura",
            "Enchant creature\nEnchanted creature gets +2/+2, has vigilance, and can't attack you or planeswalkers you control.",
        ),
    ] {
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = grammar.compile_with_path(&source(type_line, text), &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let operations = card
            .abilities
            .iter()
            .filter_map(|ability| {
                vizier_content_magic::decode_static_operations(&ability.program).ok()
            })
            .flatten()
            .collect::<Vec<_>>();
        assert!(
            operations.contains(&Operation::CantAttackSourceControllerOrPlaneswalkers),
            "{text}: {operations:?}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn an_untap_ban_keeps_the_duration_of_its_sentence() {
    use vizier_rules::{DurationKind, Operation};
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "Flying\nWhen this creature enters, tap target creature an opponent controls. That creature doesn't untap during its controller's untap step for as long as you control this creature.";
    let (path, card) = grammar.compile_with_path(&source("Creature — Spirit", text), &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let lasting = card.abilities.iter().any(|ability| {
        ability.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ConstDuration {
                    value: DurationKind::WhileConditions(_),
                    ..
                }
            )
        })
    });
    assert!(lasting, "{card:?}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// Rules 508.5 and 509.1b: a declaration reads the limit on all of it.
#[test]
fn a_limit_on_a_whole_declaration_lowers() {
    let text = "No more than one creature can attack each combat.\nNo more than one creature can block each combat.";
    let audits = super::tests::audit("Artifact Creature — Construct", text);
    assert!(
        audits.iter().all(super::AbilityAudit::admitted),
        "{text}: {audits:?}"
    );
}
