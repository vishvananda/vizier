use super::*;
use crate::{CatalogRulesTextPolicy, compile_catalog, default_ruleset};
const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/registered-frame-costs.jsonl"
));
fn cards() -> Vec<CompiledCard> {
    FIXTURE
        .lines()
        .map(|line| crate::compile_oracle_fixture(line, &default_ruleset().unwrap()).unwrap())
        .collect()
}
#[test]
fn frame_bindings_follow_catalog_sorting_and_pin_actual_graph_identity() {
    let mut input = cards();
    input.reverse();
    let expected = input
        .iter()
        .flat_map(|card| {
            card.frame_syntax
                .iter()
                .map(move |syntax| (card.card.oracle_id.clone(), syntax.clone()))
        })
        .collect::<Vec<_>>();
    let supplied_hash = Hash256([9; 32]);
    let result = compile_catalog(
        &default_ruleset().unwrap(),
        input,
        Some(supplied_hash),
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    assert_eq!(result.canonical_hash, supplied_hash);
    assert_eq!(
        result.frame_syntax.catalog_hash,
        result.catalog.canonical_hash()
    );
    assert_ne!(result.frame_syntax.catalog_hash, supplied_hash);
    assert_eq!(result.frame_syntax.records.len(), 10);
    for (record, (oracle, source)) in result.frame_syntax.records.iter().zip(expected) {
        assert_eq!(
            result.catalog.card(record.subject.card).unwrap().oracle_id,
            oracle
        );
        assert_eq!(record.subject.source, *source.value());
        assert_eq!(record.syntax, source.identity());
        assert_eq!(
            Some(record.definition.clone()),
            project(&result.catalog, &record.subject)
        );
    }
}
#[test]
fn binding_refuses_missing_cost_changed_cost_or_permission() {
    let input = cards();
    let ruleset = crate::ruleset_for_cards(&default_ruleset().unwrap(), &input).unwrap();
    let admitted = crate::build_catalog(input.clone(), &ruleset).unwrap();
    for mutate in [0, 1, 2, 3] {
        let mut changed = admitted.clone();
        let face = &mut changed.faces[0];
        match mutate {
            0 => face.bestow_cost = None,
            1 => changed.costs
                [usize::try_from(vizier_core::DenseId::index(face.bestow_cost.unwrap())).unwrap()]
            .symbols
            .clear(),
            2 => {
                changed
                    .faces
                    .iter_mut()
                    .find(|face| face.mutate.is_some())
                    .unwrap()
                    .mutate
                    .as_mut()
                    .unwrap()
                    .from_graveyard = false;
            }
            3 => {
                changed
                    .faces
                    .iter_mut()
                    .find(|face| face.graveyard_discard_permission)
                    .unwrap()
                    .graveyard_discard_permission = false;
            }
            _ => unreachable!(),
        }
        assert!(bind(prepare(&input).unwrap(), &changed).is_err());
    }
    let mut missing = input;
    missing[0].card.faces[0].bestow_cost = None;
    assert!(prepare(&missing).is_err());
}
#[test]
fn frame_binding_preserves_nonmana_buyback_and_escape_counts() {
    let input = FIXTURE.replace("Buyback {2}", "Buyback—Pay 3 life.");
    let cards = input
        .lines()
        .map(|line| crate::compile_oracle_fixture(line, &default_ruleset().unwrap()).unwrap())
        .collect();
    let result = compile_catalog(
        &default_ruleset().unwrap(),
        cards,
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let buyback = result
        .frame_syntax
        .records
        .iter()
        .find(|record| record.subject.source.subject == FrameSyntaxSubject::BuybackCost)
        .unwrap();
    assert!(
        matches!(&buyback.definition, FrameDefinition::Buyback { additional, .. } if additional == &[AdditionalCostDefinition::PayLife(crate::NumberExpr::Constant(3))])
    );
    let escape = result
        .frame_syntax
        .records
        .iter()
        .find(|record| record.subject.source.subject == FrameSyntaxSubject::EscapeCost)
        .unwrap();
    assert!(matches!(
        escape.definition,
        FrameDefinition::Escape { exile_count: 3, .. }
    ));
    let mut changed = result.catalog.clone();
    changed
        .faces
        .iter_mut()
        .find_map(|face| face.escape.as_mut())
        .unwrap()
        .exile_count += 1;
    let original = input
        .lines()
        .map(|line| crate::compile_oracle_fixture(line, &default_ruleset().unwrap()).unwrap())
        .collect::<Vec<_>>();
    assert!(bind(prepare(&original).unwrap(), &changed).is_err());
}

#[test]
fn frame_bindings_keep_local_identity_and_distinct_split_faces() {
    let mut source = serde_json::json!({
        "oracle_id": "", "local_id": {
            "namespace": "00000000-0000-4000-8000-0000000000c0",
            "card": "00000000-0000-4000-8000-0000000000c1", "revision": 1,
        },
        "name": "Local Left // Local Right", "layout": "split",
        "card_faces": [
            {"name": "Local Left", "type_line": "Sorcery", "mana_cost": "{U}", "oracle_text": "Kicker {2}\nDraw a card."},
            {"name": "Local Right", "type_line": "Sorcery", "mana_cost": "{U}", "oracle_text": "Draw a card.\nFlashback {3}{U}"},
        ],
    });
    let ruleset = default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
    let result = compile_catalog(
        &ruleset,
        vec![card],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let records = &result.frame_syntax.records;
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].subject.card, records[1].subject.card);
    assert_ne!(records[0].subject.face, records[1].subject.face);
    assert_eq!(records[0].subject.source.face_index, 0);
    assert_eq!(records[1].subject.source.face_index, 1);
    assert!(
        result
            .catalog
            .card(records[0].subject.card)
            .unwrap()
            .local_id
            .is_some()
    );
    source["card_faces"][0]["oracle_text"] = "Kicker {3}\nDraw a card.".into();
    let changed = compile_catalog(
        &ruleset,
        vec![crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    assert_ne!(
        result.frame_syntax.catalog_hash,
        changed.frame_syntax.catalog_hash
    );
    assert_ne!(
        records[0].definition,
        changed.frame_syntax.records[0].definition
    );
    assert_eq!(records[1], changed.frame_syntax.records[1]);
}

#[test]
#[cfg(feature = "oracle-grammar")]
fn supported_corpus_binds_frames_without_changing_runtime_catalog() {
    let base_ruleset = default_ruleset().unwrap();
    let input = crate::published_test_sources::compile(
        crate::published_test_sources::SUPPORTED,
        &base_ruleset,
    );
    // Build the expected complete graph directly from the ordinary sources
    // and printed diagrams, independently of implicit dependency expansion.
    let mut diagram_rules = base_ruleset.to_builder();
    diagram_rules.provide_capability(vizier_rules::Capability::CoreAction(
        vizier_rules::ActionKind::RevealedDraw,
    ));
    let diagram_rules = diagram_rules.freeze().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let diagrams = crate::compiler_dungeon::BUNDLED_SOURCES
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| crate::compiler_dungeon::compile_bundled_source(line, &diagram_rules).unwrap())
        .chain(
            include_str!("../../../fixtures/cards/undercity.jsonl")
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(|line| grammar.compile_json_line(line, &diagram_rules).unwrap()),
        )
        .collect::<Vec<_>>();
    let diagram_count = diagrams.len();
    // An emblem template is no source of its own: its creator holds it.
    let mut cards =
        crate::compiler_emblem::with_dependencies(input.clone(), &base_ruleset, None).unwrap();
    cards.extend(diagrams);
    let ability_count = cards
        .iter()
        .flat_map(|card| &card.abilities)
        .map(|ability| usize::from(ability.syntax_origin.is_some()) + ability.context_syntax.len())
        .sum::<usize>();
    assert!(
        cards
            .iter()
            .flat_map(|card| &card.tokens)
            .flat_map(|token| &token.abilities)
            .all(|ability| ability.syntax_origin.is_none())
    );
    let count = cards
        .iter()
        .map(|card| card.frame_syntax.len())
        .sum::<usize>();
    assert!(count > 0);
    let ruleset = crate::ruleset_for_cards(&base_ruleset, &cards).unwrap();
    let expected = crate::build_catalog(cards.clone(), &ruleset).unwrap();
    let compiled = compile_catalog(
        &base_ruleset,
        input,
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    assert_eq!(compiled.catalog.dungeons.len(), diagram_count);
    assert_eq!(compiled.frame_syntax.records.len(), count);
    assert_eq!(compiled.ability_syntax.records.len(), ability_count);
    assert_eq!(compiled.syntax_evidence.uses().len(), count + ability_count);
    let catalog_hash = compiled.catalog.canonical_hash();
    assert!(
        compiled
            .syntax_evidence
            .uses()
            .values()
            .all(|receipt| receipt.carrier_hash == catalog_hash)
    );
    eprintln!(
        "Magic syntax inventory: {} registrations, {} used, {} abilities, {} frames",
        compiled.syntax_evidence.forms().len(),
        compiled.syntax_evidence.used_forms().len(),
        ability_count,
        count
    );

    assert_eq!(
        compiled.ability_syntax.catalog_hash,
        expected.canonical_hash()
    );
    assert_eq!(compiled.catalog, expected);
    assert_eq!(
        compiled.frame_syntax.catalog_hash,
        expected.canonical_hash()
    );
}
