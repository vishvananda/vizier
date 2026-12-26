//! Copies and new targets of stack objects: accepted readings and near misses.

use super::context::Lowering;
use super::{CompilePath, NodeAbility, frame, tests::probe_source};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, Program, ValueType, inspect_invocations};

fn lowered(type_line: &str, text: &str) -> crate::CompiledCard {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe_source(type_line, text);
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&source)
    );
    card.unwrap()
}

fn refused(type_line: &str, text: &str, gap: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let audit = format!("{:?}", compiler.audit_nodes(&probe_source(type_line, text)));
    assert!(audit.contains(gap), "{text}: {audit}");
}

/// The one program of the card that copies an observed stack object.
fn copying(card: &crate::CompiledCard) -> &Program {
    card.abilities
        .iter()
        .map(|ability| &ability.program)
        .find(|program| {
            inspect_invocations(program)
                .actions
                .iter()
                .any(|site| site.kind == ActionKind::CopyStackObject)
        })
        .expect("a copy program")
}

/// The object parameters and the number of copy sites.
fn shape(program: &Program) -> (usize, usize) {
    let objects = program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Object)
        .count();
    (objects, inspect_invocations(program).actions.len())
}

/// The most copies that one path through the operations makes.
fn most_copies(operations: &[Operation]) -> usize {
    operations
        .iter()
        .map(|operation| {
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                most_copies(then_operations).max(most_copies(else_operations))
            } else {
                usize::from(matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CopyStackObject,
                        ..
                    }
                ))
            }
        })
        .sum()
}

#[test]
fn a_cast_trigger_copies_its_own_spell_beside_no_other_effect() {
    let counted = lowered(
        "Instant",
        "When you cast this spell, copy it for each other instant and sorcery spell you've cast this turn. You may choose new targets for the copies.\nPut a +1/+1 counter on target creature. It gains vigilance until end of turn.",
    );
    assert_eq!(shape(copying(&counted)), (1, 1));
    let guarded = lowered(
        "Sorcery",
        "When you cast this spell, copy it if you control a planeswalker, Cleric, Druid, Shaman, Warlock, or Wizard.\nScry 1, then draw a card.",
    );
    // One copy site for each of the six kinds, on branches that exclude each
    // other.
    let program = copying(&guarded);
    assert_eq!(shape(program), (1, 6));
    assert_eq!(most_copies(&program.operations), 1);
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::If { .. }))
    );
    let optional = lowered(
        "Instant",
        "When you cast this spell, you may copy this spell and may choose a new target for the copy.\nDestroy target nonblack creature.",
    );
    assert!(vizier_content_magic::casualty::is_copy_program(copying(
        &optional
    )));
}

#[test]
fn a_condition_on_the_cast_trigger_keeps_the_cast_spell() {
    let doubled = lowered(
        "Sorcery",
        "Descend 8 — When you cast this spell, if there are eight or more permanent cards in your graveyard, copy this spell twice. You may choose new targets for the copies.\nReturn target permanent card from your graveyard to your hand.",
    );
    assert_eq!(shape(copying(&doubled)), (1, 1));
}

#[test]
fn each_branch_of_a_copy_reads_one_captured_spell() {
    let mut source = probe_source(
        "Creature — Human Wizard",
        "When this creature enters, you take the initiative.\nWhenever you cast your second spell each turn, copy it. If you've completed a dungeon, copy that spell twice instead. You may choose new targets for the copies.",
    );
    source.power = Some("2".into());
    source.toughness = Some("2".into());
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    // Two sites that exclude each other, and one object parameter.
    assert_eq!(shape(copying(&card.unwrap())), (1, 2));
}

#[test]
fn a_copy_beside_non_waiting_proposals_lowers() {
    for (type_line, text) in [
        (
            "Creature — Dragon",
            "Whenever you cast an instant or sorcery spell that targets an artifact or land, copy that spell. You may choose new targets for the copy. Put two +1/+1 counters on Node Probe.",
        ),
        (
            "Creature — Human Scientist",
            "Whenever you cast a creature spell with mana value equal to Node Probe's power, copy that spell, except the copy isn't legendary. Then put a +1/+1 counter on Node Probe.",
        ),
        (
            "Enchantment",
            "Whenever you cast an instant or sorcery spell, you gain 2 life, then copy that spell. You may choose new targets for the copy.",
        ),
    ] {
        let card = lowered(type_line, text);
        assert_eq!(shape(copying(&card)), (1, 1), "{text}");
    }
    refused(
        "Creature — Goblin Wizard",
        "Whenever you cast an instant or sorcery spell, flip a coin. If you lose the flip, return that spell to its owner's hand. If you win the flip, copy that spell, and you may choose new targets for the copy.",
        "a second read of the cast spell beside its copy",
    );
}

#[test]
fn a_payment_can_come_before_the_copy() {
    let paid = lowered(
        "Artifact",
        "Whenever you cast an instant or sorcery spell, you may pay {3}. If you do, copy that spell. You may choose new targets for the copy.",
    );
    assert_eq!(shape(copying(&paid)), (1, 1));
    let activation = lowered(
        "Artifact",
        "Whenever you activate an ability, if it isn't a mana ability, you may pay {2}. If you do, copy that ability. You may choose new targets for the copy.",
    );
    assert_eq!(shape(copying(&activation)), (1, 1));
}

#[test]
fn a_named_player_controls_the_copy() {
    // The controller of the target spell (rule 707.10).
    let card = lowered(
        "Creature",
        "{2}{U}, {T}: The controller of target instant or sorcery spell copies it. That player may choose new targets for the copy.",
    );
    let inputs = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .find_map(|operation| {
            if let Operation::ApplyAction {
                kind: ActionKind::CopyTargetSpell,
                inputs,
                ..
            } = operation
            {
                Some(inputs.clone())
            } else {
                None
            }
        })
        .expect("a copy of the target spell");
    assert_eq!(inputs.len(), 5);
    assert_eq!(inputs[4].value_type, ValueType::Player);
    // The player who cast the spell.
    let card = lowered(
        "Creature",
        "Whenever a player casts an instant or sorcery spell, that player copies it. The player may choose new targets for the copy.",
    );
    assert_eq!(shape(copying(&card)), (1, 1));
}

#[test]
fn the_exceptions_of_a_copy_are_one_definition() {
    // The copy lacks a supertype, so the legend rule does not apply to it
    // (rule 707.9).
    let card = lowered(
        "Creature",
        "Whenever you cast a creature spell, copy it, except the copy isn't legendary.",
    );
    let inputs = copying(&card)
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::ApplyAction {
                kind: ActionKind::CopyStackObject,
                inputs,
                ..
            } = operation
            {
                Some(inputs.clone())
            } else {
                None
            }
        })
        .expect("a copy of the observed spell");
    assert_eq!(inputs.len(), 5);
    assert_eq!(inputs[4].value_type, ValueType::Definition);
    // A copy of another type keeps the targets. The unit tests of the owner
    // state that it takes no new targets.
    let card = lowered(
        "Creature",
        "Whenever you cast a creature spell, copy it, except the copy is an artifact in addition to its other types.",
    );
    assert_eq!(shape(copying(&card)), (1, 1));
}

/// Each target of the spell can stay (rule 115.7d). A change that must be
/// made still takes a spell with a single target (rule 115.7a).
/// The rule operands of the retarget actions of the card, and whether each
/// names a new target.
fn retargets(card: &crate::CompiledCard) -> Vec<(i64, bool)> {
    card.abilities
        .iter()
        .flat_map(|ability| retarget_actions(&ability.program))
        .collect()
}

fn retarget_actions(program: &Program) -> Vec<(i64, bool)> {
    let mut found = Vec::new();
    let constant = |register: &vizier_rules::Register| {
        program.operations.iter().find_map(|operation| {
            if let Operation::ConstInt { out, value } = operation
                && out == register
            {
                Some(*value)
            } else {
                None
            }
        })
    };
    for operation in &program.operations {
        if let Operation::ApplyAction {
            kind: ActionKind::RetargetStackObject,
            inputs,
            ..
        } = operation
        {
            found.push((
                inputs.get(2).and_then(constant).expect("a rule"),
                inputs.len() == 4,
            ));
        }
    }
    found
}

/// "You may choose new targets for target instant or sorcery spell." This text
/// has two readings in the grammar, so the test states the instructions of the
/// reading that keeps each target (rule 115.7d).
fn optional_new_targets() -> Program {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Spell","args":{
            "announcement":{"modes":null,"targets":[{
                "slot":0,
                "kind":{"Object":{"kind":"Spell","zones":["Stack"]}},
                "count":{"Exactly":{"kind":"Constant","args":1}},
                "filter":{"kind":"AnyOf","args":[
                    {"kind":"CardType","args":"Instant"},{"kind":"CardType","args":"Sorcery"}]},
                "players":null,"distribute":null,"constraints":[],"chooser":null}]},
            "body":{"instructions":[{"kind":"Optional","args":{
                "decider":{"kind":"AbilityController"},
                "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Retarget","args":{
                    "actor":{"kind":"One","args":{"kind":"AbilityController"}},
                    "object":{"kind":"Target","args":{"index":0,"slot":0}},
                    "targets":"May","suppress_triggers":null}}}}]}}}]}}
    }))
    .unwrap();
    let node = frame::lower_ability(&mut Lowering::default(), &ability).unwrap();
    let NodeAbility::Spell(body) = node else {
        panic!("a spell")
    };
    body.program
}

#[test]
fn new_targets_follow_the_change_that_the_effect_allows() {
    // Each target can stay.
    assert_eq!(retarget_actions(&optional_new_targets()), vec![(8, false)]);
    // One target changes, or none.
    let card = lowered(
        "Instant",
        "Change the target of target spell or ability with a single target.",
    );
    assert_eq!(retargets(&card), vec![(1, false)]);
    // One target changes to the permanent of the ability.
    let card = lowered(
        "Artifact Creature",
        "{T}: Change a target of target spell or ability to this creature.",
    );
    assert_eq!(retargets(&card), vec![(2, true)]);
    let card = lowered(
        "Instant",
        "Change the target of target spell that targets only a player. \
         The new target must be a player.",
    );
    assert_eq!(retargets(&card), vec![(5, false)]);
}

#[test]
fn a_change_of_several_targets_is_one_action() {
    // "The targets" and "any targets" read the same (rule 115.7d).
    for (type_line, text) in [
        (
            "Creature",
            "Sacrifice this creature: You may change the targets of target instant or sorcery spell.",
        ),
        (
            "Instant",
            "You may change any targets of target Arcane spell.",
        ),
    ] {
        let card = lowered(type_line, text);
        assert_eq!(retargets(&card).len(), 1, "{text}");
    }
}

#[test]
fn a_copy_for_each_new_target_is_one_action() {
    let cards = [
        lowered(
            "Legendary Creature",
            "Whenever you cast an instant or sorcery spell that targets only this creature, \
             copy that spell for each other creature you control that the spell could \
             target. Each copy targets a different one of those creatures.",
        ),
        lowered(
            "Instant",
            "Choose target instant or sorcery spell that targets only a single permanent \
             or player. Copy that spell for each other permanent or player the spell could \
             target. Each copy targets a different one of those permanents and players.",
        ),
    ];
    for card in cards {
        let sites: Vec<_> = card
            .abilities
            .iter()
            .flat_map(|ability| inspect_invocations(&ability.program).actions)
            .filter(|site| site.kind == ActionKind::CopyStackObjectForEach)
            .collect();
        assert_eq!(sites.len(), 1);
    }
}

#[test]
fn a_target_stack_ability_can_be_copied_and_countered_by_its_controller() {
    let cases = [
        (
            "{1}, {T}: Copy target activated or triggered ability you control from a creature \
             source. You may choose new targets for the copy.",
            ActionKind::CopyStackObject,
        ),
        (
            "{1}, {T}: Counter target activated or triggered ability you don't control.",
            ActionKind::CounterStackObject,
        ),
    ];
    for (text, kind) in cases {
        let card = lowered("Creature", text);
        let sites: Vec<_> = card
            .abilities
            .iter()
            .flat_map(|ability| inspect_invocations(&ability.program).actions)
            .filter(|site| site.kind == kind)
            .collect();
        assert_eq!(sites.len(), 1, "{text}");
    }
}

#[test]
fn a_resolving_spell_can_copy_itself_for_another_player() {
    let card = lowered(
        "Sorcery",
        "Destroy target noncreature permanent. Then that permanent's controller may copy this \
         spell and may choose a new target for that copy.",
    );
    let sites: Vec<_> = card
        .abilities
        .iter()
        .flat_map(|ability| inspect_invocations(&ability.program).actions)
        .filter(|site| site.kind == ActionKind::CopyResolvingSpell)
        .collect();
    assert_eq!(sites.len(), 1);
}

#[test]
fn a_copy_of_a_permanent_spell_can_take_exceptions() {
    // Rules 707.9a and 707.10f.
    let card = lowered(
        "Creature — Demon",
        "Whenever you cast a spell from exile, copy it. You may choose new targets for the copy. If it's a permanent spell, the copy gains haste and \"At the beginning of the end step, sacrifice this permanent.\"",
    );
    let inputs = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .find_map(|operation| {
            if let Operation::ApplyAction {
                kind: ActionKind::CopyStackObject,
                inputs,
                ..
            } = operation
            {
                Some(inputs.len())
            } else {
                None
            }
        });
    assert_eq!(inputs, Some(6));
}

/// Chain of Acid: the other player answers "may", and the copy is the last
/// effect. The engine asks for the targets of the copy at that effect, while
/// the spell still resolves (rule 707.10c).
#[test]
fn the_targets_of_a_copy_of_the_resolving_spell_are_asked_at_the_copy() {
    let card = lowered(
        "Sorcery",
        "Destroy target noncreature permanent. Then that permanent's controller may copy this spell and may choose a new target for that copy.",
    );
    let program = card
        .abilities
        .iter()
        .map(|ability| &ability.program)
        .find(|program| {
            inspect_invocations(program)
                .actions
                .iter()
                .any(|site| site.kind == ActionKind::CopyResolvingSpell)
        })
        .expect("a copy of the resolving spell");
    let mut order = Vec::new();
    in_order(&program.operations, &mut order);
    let copy = order
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CopyResolvingSpell,
                    ..
                }
            )
        })
        .unwrap();
    assert!(
        order[..copy]
            .iter()
            .any(|operation| matches!(operation, Operation::Choose { .. }))
    );
    assert!(
        order[copy + 1..]
            .iter()
            .all(|operation| matches!(operation, Operation::Return))
    );
}

/// Every operation in program order, each block after the operation that has it.
fn in_order<'a>(operations: &'a [Operation], found: &mut Vec<&'a Operation>) {
    for operation in operations {
        found.push(operation);
        for block in vizier_rules::register_flow::blocks(operation) {
            in_order(block, found);
        }
    }
}

#[test]
fn a_reflexive_trigger_reads_the_entering_object_and_the_paid_x() {
    lowered(
        "Creature — Human Archer",
        "Whenever another creature you control enters, you may pay {2}. When you do, that creature deals damage equal to its power to target creature.",
    );
    lowered(
        "Creature — Human",
        "Whenever another creature you control enters, you may pay {X}. When you do, put X +1/+1 counters on this creature.",
    );
}

#[test]
fn a_counter_removal_before_a_reflexive_trigger_is_a_cost() {
    lowered(
        "Creature — Warrior",
        "Whenever this creature attacks, you may remove two oil counters from it. When you do, target creature can't block this turn.",
    );
    lowered(
        "Creature — Goblin Warrior",
        "At the beginning of combat on your turn, you may blight 1. When you do, target creature gains haste until end of turn.",
    );
}

#[test]
fn a_target_changes_to_another_creature_or_to_the_entering_source() {
    lowered(
        "Instant",
        "If target spell has only one target and that target is a creature, change that spell's target to another creature.",
    );
    lowered(
        "Creature — Horror",
        "When this creature enters, change the target of target spell that targets only a single creature to this creature.",
    );
}

#[test]
fn a_delayed_body_reads_its_source_and_the_event_object() {
    lowered(
        "Enchantment — Aura",
        "Enchant creature\nWhen enchanted creature attacks, return it and this Aura to their owners' hands at end of combat.",
    );
}

/// Rules 608.2c and 707.10c: a copy waits for its new targets as an ordinary
/// step, also beside a tap payment and inside a player loop.
#[test]
fn a_copy_is_a_step_of_a_sequence() {
    lowered(
        "Creature — Human",
        "Whenever you cast an instant or sorcery spell, you may tap three untapped creatures you control. If you do, copy that spell. You may choose new targets for the copy.",
    );
    lowered(
        "Enchantment — Aura Curse",
        "Enchant player\nWhenever enchanted player casts an instant or sorcery spell, each other player may copy that spell and may choose new targets for the copy they control.",
    );
    refused(
        "Enchantment",
        "Whenever you cast a spell that targets only a single creature you control, create a 1/1 red Soldier creature token with haste, then copy that spell. The copy targets that token.",
        "another effect beside a copy for each new target",
    );
    refused(
        "Enchantment",
        "Whenever you cast an instant or sorcery spell, you may pay {2}. If you do, draw a card and copy that spell. You may choose new targets for the copy.",
        "another effect beside a copy after a payment",
    );
}
