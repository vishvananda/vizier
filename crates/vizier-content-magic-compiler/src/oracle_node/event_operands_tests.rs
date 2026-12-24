//! Each instruction of a trigger body takes the operand its event stored.
use super::CompilePath;
use vizier_content_magic::{EventRole, event_parameter};
use vizier_rules::{ActionKind, Operation, Program, ProposalKind, Register, ValueType};

/// Lower the ability of one printed text and validate its catalog.
fn lowered(type_line: &str, text: &str) -> Program {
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
    program
}

fn refused(type_line: &str, text: &str) {
    let audit = super::tests::audit(type_line, text);
    assert!(!audit[0].admitted(), "{text}");
}

/// The object parameters that an instruction takes as target values.
fn taken(program: &Program) -> usize {
    taken_by(&program.operations, &program.parameters)
}

fn taken_by(operations: &[Operation], parameters: &[Register]) -> usize {
    operations
        .iter()
        .map(|operation| {
            if let Operation::AsTarget { input, .. } = operation {
                usize::from(input.value_type == ValueType::Object && parameters.contains(input))
            } else if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                taken_by(then_operations, parameters) + taken_by(else_operations, parameters)
            } else {
                0
            }
        })
        .sum()
}

#[test]
fn each_instruction_takes_the_entering_permanent_for_itself() {
    for (text, reads) in [
        (
            "Whenever a creature you control enters, put a +1/+1 counter on that creature and draw a card.",
            1,
        ),
        (
            "Whenever a creature you control enters, you gain 1 life and that creature gets +1/+1 until end of turn.",
            1,
        ),
        (
            "Whenever a creature you control enters, put a +1/+1 counter on it. It gains haste until end of turn.",
            2,
        ),
    ] {
        let program = lowered("Enchantment", text);
        assert_eq!(taken(&program), reads, "{text}");
        // No test of the permanent encloses the other instructions.
        assert!(
            !program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::If { .. })),
            "{text}"
        );
    }
}

#[test]
fn a_permanent_operand_refuses_what_its_event_cannot_supply() {
    // Rule 701.44c: a permanent that has left still explores.
    refused(
        "Enchantment",
        "Whenever a creature you control enters, it explores.",
    );
    // An observer with a turn limit stores the permanent and not its
    // controller.
    let limited = super::tests::audit(
        "Enchantment",
        "Whenever a land an opponent controls enters, destroy that land and that player loses 1 life. This ability triggers only once each turn.",
    );
    assert!(
        limited[0].refusals.iter().any(|refusal| refusal.capability
            == super::NodeCapability::Engine("the player of this event at its observer")),
        "{limited:?}"
    );
    // A hit cannot store both its dealer and the player that it hit.
    refused(
        "Enchantment",
        "Whenever a creature you control deals combat damage to a player, put a +1/+1 counter on that creature and that player mills a card.",
    );
}

/// A hit stores its dealer, and "you" stays the controller (rule 109.5).
#[test]
fn a_hit_gives_its_dealer_beside_you() {
    let text = "Whenever a creature you control deals combat damage to a player, put a +1/+1 counter on that creature and you gain 1 life.";
    let program = lowered("Enchantment", text);
    // The hit has one permanent, and the program names it as the object of
    // the event.
    let dealer = event_parameter(&program, EventRole::Object).expect("the creature that hit");
    assert_eq!(event_parameter(&program, EventRole::Dealer), None, "{text}");
    let you = vizier_content_magic::trigger_controller_parameter(&program).expect("you");
    assert_eq!(event_parameter(&program, EventRole::Player), None, "{text}");
    assert_eq!(taken(&program), 1, "{program:?}");
    assert_ne!(dealer, you, "{program:?}");
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs,
            } if inputs.first() == Some(&you)
        )),
        "{program:?}"
    );
}

/// An ordinary entry observer stores both operands, and the program names
/// each by its role: "that player" controls the land as it enters (rules
/// 603.2 and 608.2h).
#[test]
fn an_entry_gives_its_permanent_and_its_controller_by_role() {
    let text = "Whenever a land an opponent controls enters, destroy that land and that player loses 1 life.";
    let program = lowered("Enchantment", text);
    let land = event_parameter(&program, EventRole::Object).expect("the entering land");
    let player = event_parameter(&program, EventRole::Player).expect("its controller");
    // "You" stays the controller: the program captures it, so the engine
    // does not give that input the player of the event (rule 109.5).
    let you = vizier_content_magic::trigger_controller_parameter(&program).expect("you");
    assert_ne!(you, player, "{program:?}");
    assert_eq!(program.parameters.len(), 3, "{program:?}");
    let target = program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::AsTarget { out, input } = operation
                && *input == land
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("a fresh value of the land");
    let actions: Vec<&Operation> = program
        .operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::ApplyAction { .. } | Operation::ProposeEvent { .. }
            )
        })
        .collect();
    let [
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: destroyed,
            ..
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: lost,
        },
    ] = actions.as_slice()
    else {
        panic!("{program:?}")
    };
    assert_eq!(destroyed.first(), Some(&target), "{program:?}");
    let [loser, amount] = lost.as_slice() else {
        panic!("{program:?}")
    };
    assert_eq!(*loser, player, "{program:?}");
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ConstInt { out, value: -1 } if out == amount
        )),
        "{program:?}"
    );
}

#[test]
fn an_offer_resumes_the_body_with_the_same_permanent() {
    for (type_line, text) in [
        (
            "Enchantment",
            "Whenever a creature you control enters, you may pay {1}. If you do, put a +1/+1 counter on that creature.",
        ),
        (
            "Enchantment",
            "When a nonblack creature enters, sacrifice this enchantment. If you do, destroy that creature.",
        ),
        (
            "Creature",
            "Whenever another creature you control enters, you may discard a card. If you do, put a +1/+1 counter on that creature.",
        ),
    ] {
        let program = lowered(type_line, text);
        assert_eq!(taken(&program), 1, "{text}");
    }
    // A reflexive trigger takes only numbers from its creator (603.12).
    refused(
        "Creature",
        "Whenever a creature attacks, you may pay {3}. When you do, put a +1/+1 counter on that creature.",
    );
}

#[test]
fn a_damage_event_stores_the_side_that_the_body_names() {
    for (type_line, text, role) in [
        (
            "Enchantment",
            "Whenever a creature you control is dealt damage, put a +1/+1 counter on it.",
            EventRole::Object,
        ),
        (
            "Creature",
            "Whenever a Sliver deals combat damage to a player, its controller may draw a card.",
            EventRole::Dealer,
        ),
    ] {
        let program = lowered(type_line, text);
        for other in [EventRole::Object, EventRole::Dealer] {
            assert_eq!(
                event_parameter(&program, other).is_some(),
                other == role,
                "{text}"
            );
        }
    }
}

#[test]
fn a_damaged_host_deals_damage_to_an_announced_target() {
    let program = lowered(
        "Artifact — Equipment",
        "Whenever equipped creature is dealt damage, it deals that much damage to any target.",
    );
    assert_eq!(program.parameters.len(), 3, "{program:?}");
}

#[test]
fn a_damaged_host_supplies_its_power_after_it_leaves() {
    let program = lowered(
        "Artifact — Equipment",
        "Whenever equipped creature is dealt damage, it deals damage equal to its power to target player or planeswalker.",
    );
    assert_eq!(program.parameters.len(), 2, "{program:?}");
}

#[test]
fn a_life_change_or_activation_stores_the_player_that_the_body_names() {
    for (type_line, text) in [
        (
            "Enchantment",
            "Whenever an opponent loses life, that player mills that many cards.",
        ),
        (
            "Enchantment",
            "Whenever an opponent loses life, that player discards a card.",
        ),
        (
            "Creature",
            "Whenever an opponent activates an ability that isn't a mana ability, this creature deals 1 damage to that player.",
        ),
    ] {
        let program = lowered(type_line, text);
        assert!(
            event_parameter(&program, EventRole::Player).is_some(),
            "{text}"
        );
    }
}
