//! The rules of combat: attacked defenders and the player or planeswalker
//! that an attacker attacks.
use super::CompilePath;
use vizier_content_magic::{AbilityDefinition, TriggerCapture, TriggerEventKind, TriggerSubject};
use vizier_rules::{ActionKind, Operation, Program, ProhibitedAct, QueryKind};

/// Lower the one ability of a printed text and validate its catalog.
fn lowered(type_line: &str, text: &str) -> (AbilityDefinition, Program) {
    let (mut abilities, program) = linked(type_line, text);
    (abilities.swap_remove(0), program)
}

/// Every ability of the linked card, and the program of the first one.
fn linked(type_line: &str, text: &str) -> (Vec<AbilityDefinition>, Program) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let card = super::tests::probe_source(type_line, text);
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let compiled = result.unwrap();
    let program = compiled.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    (catalog.abilities.iter().cloned().collect(), program)
}

fn refused(type_line: &str, text: &str) {
    let audit = super::tests::audit(type_line, text);
    assert!(!audit[0].admitted(), "{text}");
}

#[test]
fn an_attack_on_you_is_one_atom_of_the_described_attacker() {
    let (ability, _) = lowered(
        "Enchantment",
        "Whenever a creature attacks you, you gain 1 life.",
    );
    let trigger = ability.trigger.unwrap();
    assert_eq!(trigger.event, TriggerEventKind::AttackersDeclared);
    assert_eq!(trigger.subject, TriggerSubject::Any);
    assert!(trigger.captures.is_empty());
    assert!(trigger.condition_program.is_none());
    assert!(trigger.described_subject().is_some());
}

#[test]
fn an_attack_on_another_player_is_tested_as_the_event_happens() {
    let (ability, _) = lowered(
        "Enchantment",
        "Whenever a creature attacks one of your opponents, you gain 1 life.",
    );
    let trigger = ability.trigger.unwrap();
    assert_eq!(trigger.subject, TriggerSubject::Any);
    assert_eq!(trigger.captures, [TriggerCapture::DefendingPlayer]);
    assert!(trigger.condition_program.is_some());
    assert!(trigger.described_subject().is_some());
}

#[test]
fn an_instruction_reads_what_an_attacker_attacks() {
    let (_, program) = lowered(
        "Enchantment",
        "Whenever a creature attacks, this enchantment deals 1 damage to the player or planeswalker it's attacking.",
    );
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::AttackedRecipient,
            ..
        }
    )));
}

#[test]
fn an_attack_on_a_described_permanent_stays_refused() {
    refused(
        "Enchantment",
        "Whenever a creature attacks a planeswalker you control, you gain 1 life.",
    );
}

#[test]
fn a_rule_leaves_its_permanents_out_of_a_state_based_check() {
    for text in [
        "The \"legend rule\" doesn't apply to permanents you control.",
        "Damage isn't removed from creatures your opponents control during cleanup steps.",
    ] {
        let audit = super::tests::audit("Enchantment", text);
        assert!(audit[0].admitted(), "{text}: {:?}", audit[0].refusals);
    }
}

#[test]
fn an_exemption_that_a_resolved_effect_creates_stays_refused() {
    refused(
        "Instant",
        "The \"legend rule\" doesn't apply to permanents you control this turn.",
    );
}

#[test]
fn an_evasion_permission_is_a_fact_of_the_permanent_that_receives_it() {
    for (type_line, text) in [
        (
            "Enchantment",
            "Creatures with swampwalk can be blocked as though they didn't have swampwalk.",
        ),
        (
            "Creature — Wall",
            "This creature can block creatures with shadow as though they didn't have shadow.",
        ),
    ] {
        let audit = super::tests::audit(type_line, text);
        assert!(audit[0].admitted(), "{text}: {:?}", audit[0].refusals);
    }
}

#[test]
fn a_permission_against_described_attackers_stays_refused() {
    refused(
        "Creature — Human",
        "This creature can block Dragons as though it had reach.",
    );
}

#[test]
fn an_untap_permission_names_permanents_of_its_controller() {
    for (type_line, text) in [
        (
            "Artifact",
            "Untap all artifacts you control during each other player's untap step.",
        ),
        (
            "Artifact",
            "Untap this artifact during each other player's untap step.",
        ),
    ] {
        let audit = super::tests::audit(type_line, text);
        assert!(audit[0].admitted(), "{text}: {:?}", audit[0].refusals);
    }
}

#[test]
fn a_requirement_names_one_blocker_and_one_attacker() {
    let text = "Target creature blocks target creature this turn if able.";
    let audit = super::tests::audit("Instant", text);
    assert!(audit[0].admitted(), "{text}: {:?}", audit[0].refusals);
}

#[test]
fn an_attached_blocked_trigger_reads_the_creature_alone() {
    let text = "Enchant creature\nWhenever enchanted creature becomes blocked, it gets +4/+0 until end of turn.";
    let audit = super::tests::audit("Enchantment — Aura", text);
    assert!(
        audit.iter().all(super::AbilityAudit::admitted),
        "{text}: {audit:?}"
    );
}

#[test]
fn a_pair_trigger_at_end_of_combat_keeps_the_other_creature() {
    for text in [
        "Whenever this creature blocks a creature, return that creature to its owner's hand at end of combat.",
        "Whenever this creature blocks or becomes blocked by a creature, this creature deals 1 damage to that creature at end of combat.",
    ] {
        let audit = super::tests::audit("Creature — Wall", text);
        assert!(audit[0].admitted(), "{text}: {:?}", audit[0].refusals);
    }
}

#[test]
fn a_block_rule_names_what_it_reads_from_its_source() {
    use vizier_content_magic::{RuleOperand, StaticOperation, decode_static_operation};
    for (type_line, text, expected) in [
        (
            "Creature",
            "This creature can't block creatures with power greater than this creature's power.",
            RuleOperand::SourcePower,
        ),
        (
            "Enchantment \u{2014} Aura",
            "Enchant creature\nEnchanted creature can't block creatures with power equal to or greater than the enchanted creature's toughness.",
            RuleOperand::HostToughness,
        ),
        (
            "Enchantment",
            "Creatures with flying can't block creatures you control.",
            RuleOperand::You,
        ),
    ] {
        let card = super::tests::probe_source(type_line, text);
        let rules = crate::default_ruleset().unwrap();
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let compiled = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let found = catalog
            .abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .filter_map(|part| catalog.program(part.program))
            .any(|program| {
                matches!(
                    decode_static_operation(program),
                    Ok(StaticOperation::CantBlockDescribed { operands, .. })
                        if operands.contains(&expected)
                )
            });
        assert!(found, "{text}");
    }
}

#[test]
fn a_block_requirement_names_the_creatures_that_it_is_about() {
    use vizier_content_magic::{StaticOperation, decode_static_operation};
    for (type_line, text, expected) in [
        (
            "Creature",
            "All Walls able to block this creature do so.",
            true,
        ),
        (
            "Artifact \u{2014} Equipment",
            "Equipped creature gets +3/+1 and must be blocked by an Eldrazi if able.\nEquip {4}",
            false,
        ),
    ] {
        let card = super::tests::probe_source(type_line, text);
        let rules = crate::default_ruleset().unwrap();
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let compiled = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let found = catalog
            .abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .filter_map(|part| catalog.program(part.program))
            .any(|program| {
                matches!(
                    decode_static_operation(program),
                    Ok(StaticOperation::RequiredBlockers { each, .. }) if each == expected
                )
            });
        assert!(found, "{text}");
    }
}

#[test]
fn a_rule_about_what_a_player_controls_states_the_counted_permanents() {
    use vizier_content_magic::{StaticOperation, decode_static_operation};
    use vizier_rules::PlayerCombatRule as R;
    for (text, expected) in [
        (
            "This creature can't attack unless defending player controls a blue permanent.",
            R::AttackUnlessControls,
        ),
        (
            "This creature can't attack if defending player controls an untapped land.",
            R::AttackIfControls,
        ),
        (
            "This creature can't attack unless you control more creatures than defending player.",
            R::AttackUnlessMore,
        ),
        (
            "This creature can't block unless you control more creatures than attacking player.",
            R::BlockUnlessMore,
        ),
        (
            "This creature can't attack unless defending player is the monarch.",
            R::AttackUnlessMonarch,
        ),
    ] {
        let card = super::tests::probe_source("Creature", text);
        let rules = crate::default_ruleset().unwrap();
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let compiled = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let found = catalog
            .abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .filter_map(|part| catalog.program(part.program))
            .any(|program| {
                matches!(
                    decode_static_operation(program),
                    Ok(StaticOperation::ByPlayer { rule, .. }) if rule == expected
                )
            });
        assert!(found, "{text}");
    }
}

/// Each of these rules lowers to one prohibition that the catalog admits.
#[test]
fn a_targeting_transform_or_counted_cost_rule_is_admitted() {
    for (type_line, text) in [
        (
            "Creature — Giant",
            "This creature can't be the target of blue or black spells.",
        ),
        (
            "Creature — Human",
            "This creature can't be the target of abilities your opponents control.",
        ),
        (
            "Enchantment",
            "Non-Human Werewolves you control can't transform.",
        ),
        (
            "Creature — Ox",
            "This creature crews Vehicles using its toughness rather than its power.",
        ),
        (
            "Creature — Giant",
            "This creature must be blocked by two or more creatures if able.",
        ),
        (
            "Sorcery",
            "All creatures your opponents control able to block target creature this turn do so.",
        ),
        (
            "Creature — Octopus",
            "This creature can't attack unless defending player controls an enchantment or an enchanted permanent.",
        ),
        (
            "Creature — Gargoyle",
            "This creature can't attack unless defending player has seven or more cards in their graveyard.",
        ),
        (
            "Enchantment",
            "Creatures can't attack you or planeswalkers you control unless their controller pays {X} for each of those creatures, where X is the number of enchantments you control.",
        ),
        (
            "Creature — Human",
            "Creatures with power less than this creature's power can't block creatures you control.",
        ),
    ] {
        lowered(type_line, text);
    }
}

/// "No more than N creatures can attack you" is one prohibition of the
/// recipient, and a named defender is one of the same kind.
#[test]
fn a_limit_on_attackers_is_a_prohibition_of_its_recipient() {
    for (type_line, text) in [
        (
            "Artifact",
            "No more than two creatures can attack you each combat.",
        ),
        (
            "Creature — Rhino",
            "No more than one creature can attack this creature each combat.",
        ),
        (
            "Creature — Human",
            "You may exert this creature as it attacks.",
        ),
        (
            "Enchantment",
            "No more than one creature can attack each combat.\nNo more than one creature can block each combat.",
        ),
    ] {
        lowered(type_line, text);
    }
}

#[test]
fn the_attacked_player_of_an_attack_group_is_named_by_the_instruction() {
    let (ability, _) = lowered(
        "Creature — Human",
        "Whenever you attack a player, create a 1/1 white Glimmer enchantment creature token that's tapped and attacking that player.",
    );
    let trigger = ability.trigger.unwrap();
    assert_eq!(trigger.captures, [TriggerCapture::DefendingPlayer]);
}

fn applies(operation: &Operation, wanted: ActionKind) -> bool {
    matches!(operation, Operation::ApplyAction { kind, .. } if *kind == wanted)
        || vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .any(|block| block.iter().any(|operation| applies(operation, wanted)))
}

#[test]
fn a_card_that_enters_attacking_that_player_asks_no_defender() {
    let (_, program) = lowered(
        "Creature — Human",
        "Whenever Node Probe attacks an opponent, you may put an Angel, Demon, or Dragon creature card from your hand onto the battlefield tapped and attacking that opponent.",
    );
    assert!(
        program
            .operations
            .iter()
            .any(|operation| applies(operation, ActionKind::PutAttackingPlayer))
    );
}

/// Rules 509.1c and 611.3a: a requirement to be blocked can stand under a
/// condition on permanents. The read at the declaration of blockers asks it.
#[test]
fn a_block_requirement_under_a_permanent_condition_is_admitted() {
    for (type_line, text) in [
        (
            "Creature — Basilisk",
            "As long as you control a Forest, all creatures able to block this creature do so.",
        ),
        (
            "Creature — Beast",
            "Threshold — As long as there are seven or more cards in your graveyard, all creatures able to block this creature do so.",
        ),
        (
            "Enchantment — Aura",
            "Enchant creature\nAs long as enchanted creature is green, it gets +1/+1 and all creatures able to block it do so.",
        ),
    ] {
        // An Aura announces its spell before the static ability.
        let (abilities, _) = linked(type_line, text);
        let statics = abilities
            .iter()
            .filter(|ability| ability.kind == vizier_content_magic::AbilityKind::Static)
            .count();
        assert!(statics > 0, "{text}: {abilities:?}");
    }
}

/// Rule 701.15b: goad is read when an instruction asks for the goaded
/// creatures. A static ability can goad, so a static selector cannot ask it.
#[test]
fn the_goaded_creatures_are_an_instruction_predicate_only() {
    let (ability, _) = lowered("Sorcery", "Destroy all goaded creatures.");
    assert_eq!(ability.kind, vizier_content_magic::AbilityKind::Spell);
    refused("Enchantment", "Goaded creatures get +1/+0.");
}

fn prohibits(program: &Program, wanted: ProhibitedAct) -> bool {
    program.operations.iter().any(
        |operation| matches!(operation, Operation::EmitProhibition { act, .. } if *act == wanted),
    )
}

/// Rule 509.1c: the source and its host are a described set, so each of them
/// takes its own requirement.
#[test]
fn a_block_requirement_of_a_source_and_its_host_is_one_for_each() {
    let (ability, program) = lowered(
        "Enchantment Creature — Unicorn",
        "All creatures able to block this creature or enchanted creature do so.",
    );
    assert_eq!(ability.kind, vizier_content_magic::AbilityKind::Static);
    assert!(prohibits(
        &program,
        ProhibitedAct::RequireBlockBy { each: true }
    ));
}

/// Rule 508.1d: a requirement of a player to attack with some creature is one
/// requirement, not one for each creature.
#[test]
fn a_demand_to_attack_is_a_rule_of_its_permanent() {
    let (_, program) = lowered(
        "Enchantment",
        "Each opponent must attack with at least one creature each combat if able.",
    );
    assert!(prohibits(
        &program,
        ProhibitedAct::DemandsAttack {
            of_controller: false
        }
    ));
}
