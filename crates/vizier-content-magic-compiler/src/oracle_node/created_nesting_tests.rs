//! A created ability that creates one of its own, and what one creation keeps.
use crate::oracle_node::{CompilePath, tests::probe_source};
use vizier_rules::{
    ActionKind, CaptureKind, DurationKind, DurationPlayer, DurationStep, Operation,
    SCHEDULED_REFERENCE_CAPTURE,
};

/// The card of an accepted text, which the catalog takes.
fn compiled(type_line: &str, text: &str) -> crate::CompiledCard {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    let audit = || format!("{text}: {:?}", compiler.audit_nodes(&source));
    assert_eq!(path, CompilePath::Node, "{}", audit());
    let card = result.unwrap_or_else(|_| panic!("{}", audit()));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    crate::oracle_node::tests::audit(type_line, text)
        .iter()
        .flat_map(|ability| &ability.refusals)
        .map(|refusal| format!("{:?}", refusal.capability))
        .collect()
}

/// The number of operands of each creation, and its index if it has one.
fn creations(operations: &[Operation]) -> Vec<(usize, Option<i64>)> {
    let mut found = Vec::new();
    let mut constants = std::collections::BTreeMap::new();
    for operation in operations {
        if let Operation::ConstInt { out, value } = operation {
            constants.insert(out.index, *value);
        }
        if let Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs,
            ..
        } = operation
        {
            let index = inputs.get(3).map(|index| constants[&index.index]);
            found.push((inputs.len(), index));
        }
        for block in vizier_rules::register_flow::blocks(operation) {
            found.extend(creations(block));
        }
    }
    found
}

#[test]
fn a_created_ability_creates_in_a_group_of_its_own() {
    for (type_line, text) in [
        (
            "Land",
            "{2}{W}, {T}: Whenever you attack this turn, create two 1/1 red Warrior creature \
             tokens that are tapped and attacking. Sacrifice them at the beginning of the next \
             end step.",
        ),
        (
            "Artifact",
            "At the beginning of combat on your turn, you may pay {1}. When you do, create a 1/1 \
             red Goblin creature token. Sacrifice it at the beginning of the next end step.",
        ),
    ] {
        let card = compiled(type_line, text);
        let links = card
            .abilities
            .iter()
            .map(|ability| ability.link.expect("a linked ability"))
            .collect::<Vec<_>>();
        let [printed, created, nested] = links.as_slice() else {
            panic!("three abilities: {links:?}");
        };
        assert!(printed.creates(*created), "{links:?}");
        assert!(created.creates(*nested), "{links:?}");
        assert!(!printed.creates(*nested), "{links:?}");
    }
}

/// A created ability that would cloak a card needs a companion that no
/// registration has.
#[test]
fn another_companion_of_a_created_ability_is_refused() {
    assert_eq!(
        refusals(
            "Sorcery",
            "Whenever you attack this turn, cloak the top card of your library.",
        ),
        ["Engine(\"created trigger body ability\")"],
    );
}

/// The creation beside a target of an earlier instruction has the index of
/// its payload, and takes no value of that instruction (rule 608.2b).
#[test]
fn a_creation_beside_other_targets_names_its_payload() {
    let card = compiled(
        "Sorcery",
        "Target creature you control deals damage equal to its power to target creature or \
         planeswalker you don't control. When the permanent you don't control dies this turn, \
         you gain 2 life.",
    );
    assert_eq!(
        creations(&card.abilities[0].program.operations),
        [(4, Some(0))]
    );
    let card = compiled(
        "Sorcery",
        "Tap target creature. When that creature dies this turn, you gain 2 life.",
    );
    assert_eq!(
        creations(&card.abilities[0].program.operations),
        [(3, None)]
    );
}

/// "Up to one target" creates at most one watcher: one for each member that
/// is still legal, and none without a target.
#[test]
fn an_empty_target_group_creates_no_watcher() {
    let card = compiled(
        "Sorcery",
        "Tap up to one target creature. When that creature dies this turn, you gain 1 life.",
    );
    let operations = &card.abilities[0].program.operations;
    assert!(!creations(operations).is_empty());
    assert!(operations.iter().all(|operation| {
        matches!(operation, Operation::ForEach { .. })
            || creations(std::slice::from_ref(operation)).is_empty()
    }));
}

/// The clause belongs to the created ability, not to its creation (603.4).
#[test]
fn the_clause_of_a_created_ability_is_its_own() {
    let card = compiled(
        "Sorcery",
        "Tap target creature. When that creature dies this turn, if you control an artifact, you \
         gain 1 life.",
    );
    let [creator, child] = card.abilities.as_slice() else {
        panic!("two abilities");
    };
    assert!(creator.condition_program.is_none());
    assert!(child.condition_program.is_some());
}

/// The creation keeps the attacked player, whose next turn ends the duration.
#[test]
fn the_watched_player_is_kept_with_the_creation() {
    let card = compiled(
        "Artifact — Equipment",
        "Whenever equipped creature attacks, until the end of defending player's next turn, that \
         player gets two rad counters whenever they cast a spell.\nEquip {2}",
    );
    let creator = &card.abilities[0].program;
    assert!(creator.captures.iter().any(|capture| {
        capture.tag == SCHEDULED_REFERENCE_CAPTURE && capture.kind == CaptureKind::LockedTarget
    }));
    assert!(creator.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstDuration {
            value: DurationKind::UntilNextStep {
                player: DurationPlayer::PermittedPlayer,
                step: DurationStep::Cleanup,
            },
            ..
        }
    )));
}
