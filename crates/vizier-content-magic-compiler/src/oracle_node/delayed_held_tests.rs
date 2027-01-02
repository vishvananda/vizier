use super::CompilePath;
use super::tests::probe_source;
use crate::AbilityZone;
use vizier_rules::{
    ActionKind, CaptureKind, DurationKind, Operation, ScheduleBoundaryKind, ScheduleStep,
};

/// The card of these sentences, with a catalog that the engine admits.
fn catalog(line: &str, text: &str) -> vizier_content_magic::DefinitionCatalog {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn refused(line: &str, text: &str, gap: &str) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (_, result) = grammar.compile_with_path(&probe_source(line, text), &rules);
    let reason = format!("{:?}", result.unwrap_err());
    assert!(reason.contains(gap), "{text}: {reason}");
}

#[test]
fn a_delayed_trigger_keeps_its_source_after_an_earlier_move() {
    let catalog = catalog(
        "Land",
        "{1}, {T}: Search your library for a basic land card, put that card onto the battlefield tapped, then shuffle. Return this land to its owner's hand at the beginning of the next cleanup step.",
    );
    let kept = catalog
        .programs
        .iter()
        .flat_map(|program| &program.captures)
        .filter(|capture| capture.kind == CaptureKind::SourceAtCreation)
        .count();
    assert_eq!(kept, 1);
}

#[test]
fn another_object_is_not_kept_after_an_earlier_move() {
    refused(
        "Artifact",
        "{1}, {T}: Exile target creature. At the beginning of the next end step, that creature's controller draws a card.",
        "delayed trigger of an object after a move",
    );
}

#[test]
fn a_creature_that_a_payment_put_onto_the_battlefield_attacking_is_kept() {
    for end in [
        "Return that creature to your hand",
        "Sacrifice that creature",
    ] {
        catalog(
            "Creature — Boar",
            &format!(
                "Whenever this creature attacks, you may put a creature card from your hand onto the battlefield tapped and attacking. {end} at the beginning of the next end step."
            ),
        );
    }
}

#[test]
fn the_next_combat_this_turn_is_a_watcher_that_ends_with_the_turn() {
    let catalog = catalog(
        "Enchantment — Saga",
        "I — This Saga deals 4 damage to target creature an opponent controls. At the beginning of the next combat this turn, gain control of that creature until end of turn. Untap it. It gains haste until end of turn.",
    );
    let arms = |program: &vizier_rules::Program| {
        program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateDelayedTriggeredAbility,
                    ..
                }
            )
        })
    };
    let creator = catalog
        .programs
        .iter()
        .find(|program| arms(program))
        .unwrap();
    assert!(creator.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstDuration {
            value: DurationKind::UntilEndOfTurn,
            ..
        }
    )));
}

#[test]
fn the_clause_of_one_watched_death_is_tested() {
    for (line, text) in [
        (
            "Instant",
            "When target creature dies this turn, if it had a +1/+1 counter on it, draw a card.",
        ),
        (
            "Creature — Insect",
            "Whenever this creature attacks, put an egg counter on another target creature without an egg counter on it. When that creature dies, if it has an egg counter on it, draw a card and create a 1/1 black Insect creature token with flying.",
        ),
    ] {
        let catalog = catalog(line, text);
        // The clause is a word about the one creature that departs. Nothing
        // else describes it, because the creation records it.
        let watcher = catalog
            .abilities
            .iter()
            .find_map(|ability| {
                ability
                    .trigger
                    .as_ref()
                    .filter(|trigger| trigger.from_zone == Some(AbilityZone::Battlefield))
            })
            .unwrap();
        let described = watcher.object_filter.as_ref().unwrap();
        assert!(
            format!("{described:?}").contains("Counter"),
            "{text}: {described:?}"
        );
    }
    let catalog = catalog(
        "Instant",
        "When target creature dies this turn, draw a card.",
    );
    assert!(catalog.abilities.iter().all(|ability| {
        ability
            .trigger
            .as_ref()
            .is_none_or(|trigger| trigger.object_filter.is_none())
    }));
}

/// The boundaries that the programs of these sentences wait for.
fn boundaries(catalog: &vizier_content_magic::DefinitionCatalog) -> Vec<ScheduleBoundaryKind> {
    catalog
        .programs
        .iter()
        .flat_map(|program| &program.operations)
        .filter_map(|operation| {
            if let Operation::ConstScheduleBoundary { value, .. } = operation {
                Some(*value)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn the_step_of_another_player_is_kept_with_that_player() {
    for (line, text, step) in [
        (
            "Creature — Plant",
            "When this creature dies, return it to the battlefield tapped under its owner's control at the beginning of their next upkeep.",
            ScheduleStep::Upkeep,
        ),
        (
            "Creature — Human",
            "At the beginning of your end step, choose an opponent. At the beginning of that player's next end step, you draw a card if they didn't attack you that turn. Otherwise, create three 1/1 white Human Soldier creature tokens.",
            ScheduleStep::End,
        ),
    ] {
        let catalog = catalog(line, text);
        assert_eq!(
            boundaries(&catalog),
            [ScheduleBoundaryKind::captured_player(step)],
            "{text}"
        );
    }
    // "Your" step belongs to the controller of the ability and keeps nobody.
    let own = catalog(
        "Creature — Plant",
        "When this creature dies, return it to the battlefield tapped under its owner's control at the beginning of your next upkeep.",
    );
    assert_eq!(
        boundaries(&own),
        [ScheduleBoundaryKind::controller(ScheduleStep::Upkeep)]
    );
}

#[test]
fn a_damaged_player_can_cancel_the_trigger_of_the_next_upkeep() {
    let catalog = catalog(
        "Creature — Snake",
        "Whenever this creature deals damage to a player, that player gets a poison counter. The player gets another poison counter at the beginning of their next upkeep unless they pay {2} before that step.",
    );
    assert_eq!(
        boundaries(&catalog),
        [ScheduleBoundaryKind::controller(ScheduleStep::Upkeep)]
    );
}
