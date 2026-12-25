//! Values that compare or count the distinct properties of objects.

use crate::{CardSource, CompiledCard};
use vizier_rules::{
    HistoryEvent, ObjectMeasure, ObjectPredicate, ObjectQuality, ObjectReduction, Operation,
    Program, SharedQuality, SharedWith,
};

fn source(name: &str, type_line: &str, mana_cost: &str, text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000d157",
        "name": name,
        "layout": "normal",
        "mana_cost": mana_cost,
        "type_line": type_line,
        "oracle_text": text,
    }))
    .expect("card source")
}

fn compile(source: &CardSource) -> CompiledCard {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile_with_path(source, &ruleset);
    assert_eq!(path, super::CompilePath::Node, "{card:?}");
    let card = card.expect("node lowering");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked rules");
    let catalog = crate::build_catalog(vec![card.clone()], &linked).expect("catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid catalog");
    card
}

fn refusals(source: &CardSource) -> Vec<String> {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let (_, card) = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile_with_path(source, &ruleset);
    card.expect_err("a refusal")
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.detail.clone())
        .collect()
}

/// Every selection predicate of the card, in program order.
fn predicates(card: &CompiledCard) -> Vec<ObjectPredicate> {
    fn read(operations: &[Operation], out: &mut Vec<ObjectPredicate>) {
        for operation in operations {
            if let Operation::SelectMatching { predicate, .. } = operation {
                out.push(predicate.clone());
            } else if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                read(then_operations, out);
                read(else_operations, out);
            } else if let Operation::ForEach { operations, .. } = operation {
                read(operations, out);
            }
        }
    }
    let mut out = Vec::new();
    for ability in &card.abilities {
        read(&ability.program.operations, &mut out);
    }
    out
}

fn compares_names(card: &CompiledCard) -> bool {
    predicates(card).iter().any(|predicate| {
        let mut found = false;
        predicate.visit(&mut |atom| {
            found |= matches!(
                atom,
                ObjectPredicate::Shares {
                    quality: SharedQuality::Of(ObjectQuality::Name),
                    with: SharedWith::Object,
                    ..
                }
            );
        });
        found
    })
}

#[test]
fn the_same_name_is_read_from_a_target_and_the_source() {
    for (name, type_line, mana_cost, text) in [
        (
            "Target Probe",
            "Sorcery",
            "{1}{B}{G}",
            "Destroy target nonland permanent and all other permanents with the same name as that permanent.",
        ),
        (
            "Source Probe",
            "Creature — Elf",
            "{1}{G}",
            "{R}{G}{W}: This creature and each other creature with the same name as it get +3/+3 until end of turn.",
        ),
        (
            "Graveyard Probe",
            "Sorcery",
            "{B}",
            "Return target creature card and all other cards with the same name as that card from your graveyard to your hand.",
        ),
    ] {
        let card = compile(&source(name, type_line, mana_cost, text));
        assert!(compares_names(&card), "{text}");
    }
}

/// Rule 603.2: the cast trigger names its spell and its caster by their
/// event roles. The mana spent on that spell has no record beside them.
#[test]
fn a_cast_stores_its_spell_beside_its_caster() {
    let card = compile(&source(
        "Event Probe",
        "Enchantment",
        "{1}{W}{W}",
        "Whenever a player casts a spell, that player gains X life, where X is the number of cards in all graveyards with the same name as that spell.",
    ));
    assert!(compares_names(&card));
    for role in [
        vizier_content_magic::EventRole::Player,
        vizier_content_magic::EventRole::Object,
    ] {
        assert!(
            vizier_content_magic::event_parameter(&card.abilities[0].program, role).is_some(),
            "{role:?}"
        );
    }
    let refused = refusals(&source(
        "Event Probe",
        "Enchantment",
        "{1}{W}{W}",
        "Whenever a player casts a spell, that player gains life equal to the amount of mana spent to cast it.",
    ));
    assert!(
        refused.iter().any(|detail| detail.contains("event player")),
        "{refused:?}"
    );
}

#[test]
fn a_linked_exiled_card_has_no_reference_yet() {
    let refused = refusals(&source(
        "Linked Probe",
        "Artifact — Equipment",
        "{3}",
        "Imprint — When this Equipment enters, search your library for a land card, exile it, then shuffle.\nEquipped creature gets +1/+1 for each land on the battlefield with the same name as the exiled card.\nEquip {3}",
    ));
    assert!(
        refused
            .iter()
            .any(|detail| detail.contains("a static value cannot read this while layers apply")),
        "{refused:?}"
    );
}

/// Whether a program of the card counts the different values of one quality.
fn counts(card: &CompiledCard, wanted: ObjectQuality) -> bool {
    fn read(operations: &[Operation], wanted: ObjectQuality) -> bool {
        operations.iter().any(|operation| {
            if let Operation::AggregateObjects {
                measure, reduction, ..
            } = operation
            {
                *measure == ObjectMeasure::Quality(wanted)
                    && *reduction == ObjectReduction::CountDistinct
            } else if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                read(then_operations, wanted) || read(else_operations, wanted)
            } else {
                false
            }
        })
    }
    let program = |program: &Program| read(&program.operations, wanted);
    card.abilities.iter().any(|ability| {
        program(&ability.program) || ability.condition_program.as_ref().is_some_and(program)
    })
}

#[test]
fn one_reduction_counts_each_quality_of_a_selection() {
    for (quality, type_line, text) in [
        (
            ObjectQuality::Name,
            "Sorcery",
            "You gain life equal to the number of differently named lands you control.",
        ),
        (
            ObjectQuality::Name,
            "Enchantment",
            "At the beginning of your upkeep, if you control four or more Demons with different names, you win the game.",
        ),
        (
            ObjectQuality::CardType,
            "Sorcery",
            "Discard your hand. Then draw X cards, where X is the number of card types among cards in your graveyard.",
        ),
        (
            ObjectQuality::CreatureType,
            "Sorcery",
            "You gain life equal to the number of creature types among creatures you control.",
        ),
        (
            ObjectQuality::Color,
            "Sorcery",
            "You gain life equal to the number of colors among creatures you control.",
        ),
    ] {
        let card = compile(&source("Counting Probe", type_line, "{2}{G}", text));
        assert!(counts(&card, quality), "{text}");
    }
}

#[test]
fn a_battlefield_count_after_a_removal_waits_for_the_removal() {
    let card = compile(&source(
        "Late Probe",
        "Sorcery",
        "{2}{G}",
        "Destroy all artifacts. You gain life equal to the number of differently named lands you control.",
    ));
    // The instruction evaluator counts the lands after the destruction.
    let program = &card.abilities[0].program;
    assert!(
        vizier_rules::choice_prefix::reads_set_after_other_change(program),
        "{program:?}"
    );
}

#[test]
fn a_sacrifice_of_any_kind_is_read_from_the_recorded_departure() {
    for condition in [
        "you sacrificed three or more Clues this turn",
        "you sacrificed a Food this turn",
        "you've sacrificed an artifact this turn",
    ] {
        let text = format!("At the beginning of your end step, if {condition}, draw a card.");
        let card = compile(&source("Clue Probe", "Enchantment", "{1}{W}", &text));
        let found = card
            .abilities
            .iter()
            .filter_map(|ability| ability.condition_program.as_ref())
            .flat_map(|program| &program.operations)
            .any(|operation| {
                matches!(operation, Operation::CountMoves { moves, predicate: Some(_), .. }
                    if moves.event == HistoryEvent::Sacrifice)
            });
        assert!(found, "{condition}: {:?}", card.abilities);
    }
}

#[test]
fn damage_is_read_after_a_discard_and_not_after_damage() {
    compile(&source(
        "Hoard Probe",
        "Enchantment",
        "{5}{R}{R}",
        "When this enchantment enters, you may discard your hand and draw cards equal to the damage dealt to target opponent this turn.",
    ));
    let details = refusals(&source(
        "Sting Probe",
        "Sorcery",
        "{2}{R}",
        "Sting Probe deals 2 damage to each opponent. Draw cards equal to the damage dealt to you this turn.",
    ));
    assert!(!details.is_empty());
}
