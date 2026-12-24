//! "The Ring tempts you", its triggers and its emblem (rule 701.54).

use vizier_content_magic::{AbilityTrait, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation};

use super::CompilePath;
use crate::{CardSource, CompiledCard, OracleGrammarCompiler, PlayerAction, TriggerEventKind};

fn source(kind: &str, text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000070154", "name": "Ring Probe",
        "layout": "normal", "mana_cost": "{0}", "type_line": kind,
        "power": kind.contains("Creature").then_some("1"),
        "toughness": kind.contains("Creature").then_some("1"),
        "oracle_text": text, "keywords": [],
    }))
    .unwrap()
}

fn compile(kind: &str, text: &str) -> CompiledCard {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source(kind, text), &ruleset);
    assert_eq!(path, CompilePath::Node, "{text}");
    card.unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

fn refused(kind: &str, text: &str) {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (_, card) = compiler.compile_with_path(&source(kind, text), &ruleset);
    assert!(card.is_err(), "{text}");
}

/// The catalog of the card and the definitions that it needs.
fn catalog(card: CompiledCard) -> DefinitionCatalog {
    let ruleset = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let cards = crate::compiler_dungeon::with_dependencies(vec![card], &linked, None).unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, &cards).unwrap();
    crate::build_catalog(cards, &linked).unwrap_or_else(|error| panic!("{error:?}"))
}

fn actions(card: &CompiledCard) -> Vec<ActionKind> {
    card.abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| {
            if let Operation::ApplyAction { kind, .. } = operation {
                Some(*kind)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn a_temptation_is_one_choice_and_one_action() {
    let card = compile("Sorcery", "Draw a card. The Ring tempts you.");
    let actions = actions(&card);
    let choice = actions
        .iter()
        .position(|kind| *kind == ActionKind::PlayersObjectSelection)
        .expect("choice of a Ring-bearer");
    assert_eq!(actions.get(choice + 1), Some(&ActionKind::RingTemptation));
}

#[test]
fn a_catalog_that_can_tempt_holds_the_emblem_with_its_levels() {
    let catalog = catalog(compile("Sorcery", "The Ring tempts you."));
    let identity = vizier_content_magic::ring_emblem_identity();
    let emblem = catalog.id_for_local(&identity).expect("Ring emblem");
    assert!(vizier_content_magic::is_ring_emblem(&catalog, emblem));
    let face = vizier_content_magic::emblem_ability_face(&catalog, emblem).unwrap();
    let mut levels = face
        .abilities
        .iter()
        .map(|id| {
            let ability = catalog.ability(*id).unwrap();
            ability
                .traits
                .iter()
                .find_map(|value| {
                    if let AbilityTrait::ClassLevel(level) = value {
                        Some(*level)
                    } else {
                        None
                    }
                })
                .unwrap_or(1)
        })
        .collect::<Vec<_>>();
    levels.sort_unstable();
    assert_eq!(levels, [1, 2, 3, 4]);
    assert!(vizier_content_magic::contains_only_official_and_embedded_definitions(&catalog));
}

#[test]
fn a_catalog_without_a_temptation_has_no_emblem() {
    let catalog = catalog(compile("Sorcery", "Draw a card."));
    let identity = vizier_content_magic::ring_emblem_identity();
    assert!(catalog.id_for_local(&identity).is_none());
}

#[test]
fn the_temptation_and_the_choice_are_events_of_a_player() {
    for (text, action) in [
        (
            "Whenever the Ring tempts you, draw a card.",
            PlayerAction::RingTempts,
        ),
        (
            "Whenever you choose a creature as your Ring-bearer, draw a card.",
            PlayerAction::ChooseRingBearer,
        ),
    ] {
        let card = compile("Enchantment", text);
        assert!(
            card.abilities.iter().any(|ability| ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == TriggerEventKind::PlayerAction(action))),
            "{text}"
        );
    }
}

/// The choice is a fact of the temptation (rule 701.54a): the condition is
/// tested once, as the event happens, on the current Ring-bearer.
#[test]
fn the_choice_of_a_temptation_is_tested_as_the_ring_tempts() {
    let card = compile(
        "Creature \u{2014} Human",
        "Whenever the Ring tempts you, if you chose a creature other than Ring Probe as your \
         Ring-bearer, draw a card.",
    );
    assert_eq!(card.abilities.len(), 1);
    let condition = card.abilities[0]
        .condition_program
        .as_ref()
        .expect("an intervening condition");
    assert_eq!(
        condition.kind,
        vizier_rules::ProgramKind::TriggerEventCondition
    );
    // An instruction that reads the choice has no record of it.
    refused(
        "Creature \u{2014} Human",
        "Whenever the Ring tempts you, draw a card if you chose a creature other than Ring Probe \
         as your Ring-bearer.",
    );
}
