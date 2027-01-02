//! "When you do" after the creation of a token (rules 111.1 and 603.12).
use crate::oracle_node::{CompilePath, tests::probe_source};
use vizier_rules::{ActionKind, CaptureKind, Operation, REFLEXIVE_OBJECT_CAPTURE, ValueType};

const UPKEEP: &str = "At the beginning of your upkeep, ";

fn compiled(text: &str) -> crate::CompiledCard {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source("Enchantment", text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    let audit = || format!("{text}: {:?}", compiler.audit_nodes(&source));
    assert_eq!(path, CompilePath::Node, "{}", audit());
    let card = result.unwrap_or_else(|_| panic!("{}", audit()));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

fn creates(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                ..
            }
        )
    })
}

/// Whether the creator visits each token, and whether it keeps that token.
fn visits(card: &crate::CompiledCard) -> (bool, bool) {
    let program = &card.abilities[0].program;
    let visited = program.operations.iter().any(|operation| {
        if let Operation::ForEach {
            collection,
            operations,
            ..
        } = operation
        {
            let filtered = program.operations.iter().any(
                |other| matches!(other, Operation::SelectMatching { out, .. } if out == collection),
            );
            assert!(filtered, "the tokens of the description");
            creates(operations)
        } else {
            false
        }
    });
    let kept = program.captures.iter().any(|capture| {
        capture.tag == REFLEXIVE_OBJECT_CAPTURE && capture.kind == CaptureKind::LastKnownReference
    });
    let reads = card.abilities[1]
        .program
        .parameters
        .iter()
        .any(|parameter| parameter.value_type == ValueType::Object);
    assert_eq!(kept, reads);
    (visited, kept)
}

#[test]
fn one_described_token_is_one_event() {
    for (text, kept) in [
        (
            "create a 1/1 white Soldier creature token. When you do, this enchantment deals 1 \
             damage to any target.",
            false,
        ),
        (
            "create a 1/1 white Soldier creature token. When you do, return target Equipment \
             card from your graveyard to the battlefield, then attach it to that token.",
            true,
        ),
        (
            "create a 1/1 white Soldier creature token. When you do, return up to one target \
             Aura or Equipment card from your graveyard to the battlefield attached to that \
             token.",
            true,
        ),
        (
            "create a 1/1 white Soldier creature token. When you do, put a +1/+1 counter on \
             that token.",
            true,
        ),
        (
            "create a colorless Equipment artifact token named Axe with \"Equipped creature \
             gets +1/+0\" and equip {2}. When you do, attach it to target creature you control.",
            true,
        ),
    ] {
        let card = compiled(&format!("{UPKEEP}{text}"));
        assert_eq!(visits(&card), (true, kept), "{text}");
    }
}

/// The instruction to create two tokens is done once.
#[test]
fn a_group_of_tokens_is_one_event() {
    let card = compiled(&format!(
        "{UPKEEP}create two 1/1 white Soldier creature tokens. When you do, this enchantment \
         deals 1 damage to any target."
    ));
    let operations = &card.abilities[0].program.operations;
    assert!(creates(operations));
    assert!(
        !operations
            .iter()
            .any(|operation| matches!(operation, Operation::ForEach { .. }))
    );
}

/// "Those tokens" of an instruction that is one event name no single token.
#[test]
fn a_group_gives_its_ability_no_token() {
    for text in [
        "those tokens gain flying until end of turn.",
        "tap those tokens.",
    ] {
        let text =
            format!("{UPKEEP}create two 1/1 white Soldier creature tokens. When you do, {text}");
        let refusals = crate::oracle_node::tests::audit("Enchantment", &text)
            .iter()
            .flat_map(|ability| &ability.refusals)
            .map(|refusal| format!("{:?}", refusal.capability))
            .collect::<Vec<_>>();
        assert!(
            refusals
                .iter()
                .any(|refusal| refusal.contains("no record of the created tokens")),
            "{refusals:?}"
        );
    }
}
