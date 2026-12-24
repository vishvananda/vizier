//! Token copies of the source and of a target.

use vizier_rules::{Operation, ProposalKind, ValueType};

use super::NodeAbility;
use super::tests::audit;

fn accepted(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        !audits.is_empty()
            && audits
                .iter()
                .all(|ability| ability.lowered.is_some() && ability.refusals.is_empty()),
        "{text}: {audits:?}"
    );
}

#[test]
fn source_copy_reads_the_source_object() {
    let audits = audit(
        "Creature — Dinosaur",
        "Whenever this creature is dealt damage, create a token that's a copy of this creature.",
    );
    let Some(NodeAbility::Triggered(node)) = &audits[0].lowered else {
        panic!("source copy did not lower: {audits:?}");
    };
    let program = &node.body.program;
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation,
                Operation::ProposeEvent { kind: ProposalKind::CreateTokenCopy, inputs }
                if inputs.len() == 4
                    && inputs[0].value_type == ValueType::Object
                    && program.parameters.contains(&inputs[0])
            ))
    );
    assert_eq!(node.body.tokens.len(), 1);
    assert!(node.body.tokens[0].copy_target);
}

#[test]
fn targets_that_need_no_host_choice_lower() {
    for text in [
        "Create a token that's a copy of target artifact.",
        "Create a token that's a copy of target land.",
        "Create a token that's a copy of target artifact or creature.",
        "Create a token that's a copy of target artifact, creature, or land.",
        "Create a token that's a copy of target artifact creature you control.",
        "Create a token that's a copy of target nonartifact creature you control.",
        "Target opponent creates a token that's a copy of target creature.",
        "Create a token that's a copy of target creature, except it isn't legendary.",
        "Create two tokens that are copies of target creature.",
    ] {
        accepted("Sorcery", text);
    }
}

#[test]
fn possible_auras_are_copied_and_take_their_host_as_they_enter() {
    // The engine asks for the host of an Aura token as it enters (rule
    // 303.4f), so a copy no longer needs a proof that it is no Aura.
    for (type_line, text) in [
        (
            "Sorcery",
            "Create a token that's a copy of target permanent.",
        ),
        (
            "Sorcery",
            "Create a token that's a copy of target nonland permanent.",
        ),
        (
            "Sorcery",
            "Create a token that's a copy of target enchantment.",
        ),
        (
            "Sorcery",
            "Create a token that's a copy of target artifact or enchantment.",
        ),
        (
            "Sorcery",
            "Create a token that's a copy of target token you control.",
        ),
        (
            "Artifact",
            "At the beginning of your upkeep, create a token that's a copy of this artifact.",
        ),
        (
            "Enchantment",
            "At the beginning of your upkeep, create a token that's a copy of this enchantment.",
        ),
    ] {
        let audits = audit(type_line, text);
        let [ability] = audits.as_slice() else {
            panic!("{text}: one ability: {audits:?}");
        };
        assert!(ability.refusals.is_empty(), "{text}: {audits:?}");
        let body = match &ability.lowered {
            Some(NodeAbility::Spell(body)) => body,
            Some(NodeAbility::Triggered(node)) => &node.body,
            _ => panic!("{text}: {audits:?}"),
        };
        assert!(
            body.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateTokenCopy,
                    ..
                }
            )),
            "{text}: {audits:?}"
        );
        assert_eq!(body.tokens.len(), 1, "{text}");
        assert!(body.tokens[0].copy_target, "{text}");
    }
}
