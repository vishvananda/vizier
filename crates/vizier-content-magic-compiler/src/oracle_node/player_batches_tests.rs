//! One event of the parts of several players among other instructions (rules
//! 101.4, 608.2c and 608.2f).

use vizier_rules::{ActionKind, CombatMembershipKind, Operation, ProposalKind};

use super::{CompilePath, NodeCapability};

/// The operations of every ability of a printed card.
fn operations(type_line: &str, text: &str) -> Vec<Operation> {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let operations = card
        .abilities
        .iter()
        .flat_map(|ability| ability.program.operations.clone())
        .collect();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    operations
}

fn proposes(operations: &[Operation], wanted: ProposalKind) -> bool {
    operations.iter().any(|operation| {
        matches!(operation, Operation::ProposeEvent { kind, .. } if *kind == wanted)
            || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(|block| proposes(block, wanted))
    })
}

/// Whether one batch of the program holds proposals of this kind.
fn batched(operations: &[Operation], wanted: ProposalKind) -> bool {
    operations.iter().any(|operation| {
        if let Operation::Simultaneous { operations, .. } = operation {
            proposes(operations, wanted)
        } else {
            vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(|block| batched(block, wanted))
        }
    })
}

#[test]
fn the_life_totals_of_all_players_change_in_one_event_before_a_draw() {
    let program = operations(
        "Sorcery",
        "Each player's life total becomes 10. Draw a card.",
    );
    assert!(batched(&program, ProposalKind::LifeChange), "{program:?}");
}

#[test]
fn the_tokens_of_all_players_are_one_event_before_a_draw() {
    let program = operations(
        "Sorcery",
        "Each player creates a 1/1 white Soldier creature token. Draw a card.",
    );
    assert!(batched(&program, ProposalKind::CreateToken), "{program:?}");
}

#[test]
fn each_controller_of_a_destroyed_creature_creates_in_one_event() {
    let program = operations(
        "Sorcery",
        "Destroy all creatures. For each creature destroyed this way, its controller creates a 1/1 white Spirit creature token with flying.",
    );
    assert!(batched(&program, ProposalKind::CreateToken), "{program:?}");
}

/// The proposals of the whole program commit together, so they need no batch.
#[test]
fn a_lone_creation_for_all_players_needs_no_batch() {
    let program = operations(
        "Sorcery",
        "Each player creates a 1/1 white Soldier creature token.",
    );
    assert!(proposes(&program, ProposalKind::CreateToken), "{program:?}");
    assert!(!batched(&program, ProposalKind::CreateToken), "{program:?}");
}

/// A multi-player token copy beside other effects lowers through `ForEach`.
#[test]
fn a_token_copy_for_all_players_among_effects_lowers() {
    let program = operations(
        "Sorcery",
        "Each player creates a token that's a copy of target creature. Draw a card.",
    );
    assert!(
        proposes(&program, ProposalKind::CreateTokenCopy),
        "{program:?}"
    );
    assert!(
        !batched(&program, ProposalKind::CreateTokenCopy),
        "{program:?}"
    );
}

#[test]
fn the_controllers_of_destroyed_targets_create_in_one_event() {
    let program = operations(
        "Creature",
        "When this creature enters, destroy up to three other target nonland permanents. For each of those permanents, its controller creates a 3/3 white Angel creature token with flying.",
    );
    assert!(batched(&program, ProposalKind::CreateToken), "{program:?}");
}

#[test]
fn a_role_is_attached_to_each_creature_of_a_set() {
    let program = operations(
        "Sorcery",
        "For each creature your opponents control, create a Cursed Role token attached to that creature.",
    );
    assert!(
        program.iter().any(|operation| matches!(
            operation,
            Operation::ForEach { operations, .. }
                if operations.iter().any(|operation| matches!(
                    operation,
                    Operation::ApplyAction { kind: ActionKind::TokenCreationAttached, .. }
                ))
        )),
        "{program:?}"
    );
}

/// The set is read with the program's effects uncommitted, so a Role for each
/// object follows no other effect.
#[test]
fn a_role_for_each_creature_after_another_effect_is_refused() {
    let found = super::tests::audit(
        "Sorcery",
        "Draw a card. For each creature you control, create a Cursed Role token attached to that creature.",
    );
    assert!(
        found
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|refusal| refusal.capability == NodeCapability::Engine("steps for each object")),
        "{found:?}"
    );
}

/// One change takes every attacker of the set, also one that no creature
/// blocks (rule 509.1h).
#[test]
fn every_attacker_of_a_set_becomes_blocked() {
    let program = operations(
        "Instant",
        "Cast this spell only during the declare blockers step.\nAttacking creatures become blocked.",
    );
    assert!(
        program.iter().any(|operation| matches!(
            operation,
            Operation::ConstCombatMembership {
                value: CombatMembershipKind::BecomeBlocked,
                ..
            }
        )),
        "{program:?}"
    );
}

/// An explore can ask for a choice, and the engine cannot wait in a loop.
#[test]
fn an_explore_of_each_creature_names_the_engine_gap() {
    let found = super::tests::audit("Sorcery", "Each creature you control explores.");
    assert!(
        found
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|refusal| refusal.capability
                == NodeCapability::Engine("decision inside a loop over objects")),
        "{found:?}"
    );
}

/// A mode asks by the players' selection, which a recipient rebuilds from the
/// program of the mode that waits.
#[test]
fn a_sacrifice_of_each_player_in_a_mode_lowers() {
    let found = super::tests::audit(
        "Sorcery",
        "Choose one —\n• Each player sacrifices a creature of their choice.\n• Draw a card.",
    );
    assert!(
        found.iter().all(|ability| ability.refusals.is_empty()),
        "{found:?}"
    );
}
