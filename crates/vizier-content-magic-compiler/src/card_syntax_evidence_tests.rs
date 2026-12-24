use super::{CardKey, Error, draft};
use crate::compiler::compile_oracle_fixture;
use crate::{
    CatalogCompilationError, CatalogError, CatalogRulesTextPolicy, CompiledCard, LocalCardId,
    compile_catalog, default_ruleset,
};
#[cfg(feature = "oracle-grammar")]
use std::collections::BTreeMap;
use vizier_core::Hash256;
use vizier_rules::Ruleset;
const PROBE: &str = "00000000-0000-4000-8000-0000000000b2";
fn card(id: &str, name: &str, kind: &str, text: &str) -> CompiledCard {
    compile_oracle_fixture(
        &serde_json::json!({
            "oracle_id":id, "name":name, "layout":"normal", "type_line":kind,
            "oracle_text":text,
        })
        .to_string(),
        &default_ruleset().unwrap(),
    )
    .unwrap()
}
fn composite(text: &str) -> CompiledCard {
    card(PROBE, "Evidence Probe", "Creature", text)
}
fn base() -> Ruleset {
    crate::compiler_ruleset::stable_base_ruleset().unwrap()
}
fn printed_receipts(card: &CompiledCard) -> usize {
    card.frame_syntax.len()
        + card
            .abilities
            .iter()
            .map(|ability| {
                usize::from(ability.syntax_origin.is_some()) + ability.context_syntax.len()
            })
            .sum::<usize>()
}
#[test]
fn card_local_evidence_survives_unrelated_additions_removals_and_order() {
    let probe = composite("Flying\nWhen this creature enters or dies, create a Food token.");
    let unrelated = card(
        "00000000-0000-4000-8000-0000000000a1",
        "Earlier Card",
        "Creature — Bird",
        "{1}: Draw a card.",
    );
    let single = draft(std::slice::from_ref(&probe), &base()).unwrap();
    let combined = draft(&[probe.clone(), unrelated.clone()], &base()).unwrap();
    let reversed = draft(&[unrelated.clone(), probe.clone()], &base()).unwrap();
    assert_eq!(combined, reversed);
    let key = CardKey::Oracle(PROBE.into());
    assert_eq!(single[&key], combined[&key]);
    let aggregate = compile_catalog(
        &base(),
        vec![unrelated, probe],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    assert_ne!(
        single[&key].catalog_hash,
        aggregate.catalog.canonical_hash()
    );
    let changed = composite(
        "Flying\nWhen this creature enters or dies, create a Food token.\n{1}: Draw a card.",
    );
    let changed = draft(&[changed], &base()).unwrap();
    assert_ne!(single[&key].catalog_hash, changed[&key].catalog_hash);
    let venture = composite("When this creature enters, venture into the dungeon.");
    let unrelated = card(
        "00000000-0000-4000-8000-0000000000a1",
        "Earlier Card",
        "Sorcery",
        "Draw a card.",
    );
    let single = draft(std::slice::from_ref(&venture), &base()).unwrap();
    let combined = draft(&[venture.clone(), unrelated.clone()], &base()).unwrap();
    let reversed = draft(&[unrelated, venture.clone()], &base()).unwrap();
    assert_eq!(combined, reversed);
    assert_eq!(single[&key], combined[&key]);
    let carrier = compile_catalog(
        &base(),
        vec![venture],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    assert_eq!(carrier.catalog.dungeons.len(), 3);
    assert_eq!(single[&key].catalog_hash, carrier.catalog.canonical_hash());
}
#[test]
fn card_local_carriers_cover_composites_and_cards_without_printed_origins() {
    let input = composite("Flying\nWhen this creature enters or dies, create a Food token.");
    assert_eq!(input.abilities.len(), 2);
    let drafts = draft(std::slice::from_ref(&input), &base()).unwrap();
    let receipt = &drafts[&CardKey::Oracle(PROBE.into())];
    let isolated = compile_catalog(
        &base(),
        vec![input],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    assert_eq!(isolated.catalog.canonical_hash(), receipt.catalog_hash);
    assert_eq!(isolated.ruleset.hash(), receipt.ruleset_hash);
    assert!(
        receipt
            .syntax
            .uses()
            .values()
            .all(|r| r.carrier_hash == receipt.catalog_hash)
    );
    let forest = card(PROBE, "Forest", "Basic Land — Forest", "");
    let forest = draft(&[forest], &base()).unwrap();
    let forest = &forest[&CardKey::Oracle(PROBE.into())];
    assert!(forest.syntax.uses().is_empty());
    assert_ne!(forest.catalog_hash, Hash256::ZERO);
    assert_eq!(forest.syntax.forms(), receipt.syntax.forms());
}
#[test]
fn card_local_admission_refuses_duplicates_unsupported_and_forged_programs() {
    let input = card(PROBE, "Evidence Probe", "Artifact", "{2}: Draw a card.");
    assert!(matches!(
        draft(&[input.clone(), input.clone()], &base()),
        Err(Error::Compilation(CatalogCompilationError::Catalog(
            CatalogError::DuplicateOracleId
        )))
    ));
    let mut unsupported = input.clone();
    unsupported.coverage.status = crate::CoverageStatus::Unsupported;
    assert!(matches!(
        draft(&[unsupported], &base()),
        Err(Error::Compilation(CatalogCompilationError::Compilation(_)))
    ));
    let mut invalid = input.clone();
    invalid.abilities[0].program.version = u16::MAX;
    assert!(matches!(
        draft(&[invalid], &base()),
        Err(Error::CardCompilation {
            error: CatalogCompilationError::Compilation(_),
            ..
        })
    ));
    let mut invalid = input;
    invalid.abilities[0].source = "{2}: Draw two cards.".to_owned();
    assert!(draft(&[invalid], &base()).is_err());
}
#[test]
#[cfg(feature = "oracle-grammar")]
fn every_supported_card_has_an_independently_admitted_complete_carrier() {
    let rules = default_ruleset().unwrap();
    let cards = crate::published_test_sources::supported();
    let started = std::time::Instant::now();
    // A venture carrier includes the printed diagrams as dependencies.
    // Validate the diagrams' Oracle AST bindings independently of the legacy
    // syntax-origin receipts carried by individual programs.
    let mut diagram_rules = rules.to_builder();
    diagram_rules.provide_capability(vizier_rules::Capability::CoreAction(
        vizier_rules::ActionKind::RevealedDraw,
    ));
    let diagram_rules = diagram_rules.freeze().unwrap();
    let diagram_receipts = crate::compiler_dungeon::BUNDLED_SOURCES
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let dungeon =
                crate::compiler_dungeon::compile_bundled_source(line, &diagram_rules).unwrap();
            dungeon.validate_sources().unwrap();
            assert!(!dungeon.abilities.is_empty());
            assert_eq!(
                dungeon.abilities.len(),
                dungeon.card.dungeon.as_ref().unwrap().rooms.len()
            );
            printed_receipts(&dungeon)
        })
        .sum::<usize>();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let initiative_receipts = include_str!("../../../fixtures/cards/undercity.jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let dungeon = grammar.compile_json_line(line, &diagram_rules).unwrap();
            dungeon.validate_sources().unwrap();
            assert_eq!(
                dungeon.abilities.len(),
                dungeon.card.dungeon.as_ref().unwrap().rooms.len()
            );
            printed_receipts(&dungeon)
        })
        .sum::<usize>();
    let rules = base();
    let mut records = BTreeMap::new();
    let mut errors = Vec::new();
    let mut expected_receipts = 0;
    for card in cards {
        // A card that conjures another card by name carries that card.
        let graph = CompiledCard::with_named_conjure_dependencies(vec![card.clone()], |name| {
            cards
                .iter()
                .find(|card| card.card.name == name)
                .cloned()
                .ok_or_else(|| name.to_owned())
        })
        .expect("published conjured card");
        let venture =
            vizier_rules::Capability::CoreAction(vizier_rules::ActionKind::VentureIntoDungeon);
        let expected = graph.iter().map(printed_receipts).sum::<usize>()
            + if card.card.dungeon.is_none()
                && card
                    .all_abilities()
                    .any(|ability| ability.program.required_capabilities.contains(&venture))
            {
                diagram_receipts
            } else {
                0
            };
        let expected = expected
            + if card.card.dungeon.is_none()
                && card.all_abilities().any(|ability| {
                    ability.program.required_capabilities.contains(
                        &vizier_rules::Capability::CoreAction(
                            vizier_rules::ActionKind::TakeExclusiveDesignation,
                        ),
                    )
                })
            {
                initiative_receipts
            } else {
                0
            };
        expected_receipts += expected;
        match draft(&graph, &rules) {
            Ok(mut card_records) => {
                assert_eq!(card_records.len(), graph.len());
                let key = CardKey::Oracle(card.card.oracle_id.clone());
                let record = card_records.remove(&key).expect("record of the card");
                assert_eq!(record.syntax.uses().len(), expected, "{}", card.card.name);
                records.insert(key, record);
            }
            Err(error) => errors.push(format!("{}: {error}", card.card.name)),
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    assert_eq!(records.len(), cards.len());
    let roots = records
        .values()
        .map(|r| r.syntax.uses().len())
        .sum::<usize>();
    assert_eq!(roots, expected_receipts);
    for (key, record) in &records {
        assert!(matches!(key, CardKey::Oracle(_)));
        assert!(
            record
                .syntax
                .uses()
                .values()
                .all(|r| r.carrier_hash == record.catalog_hash)
        );
    }
    eprintln!(
        "independent card carriers: {} cards, {roots} syntax receipts, {:?}",
        records.len(),
        started.elapsed()
    );
}

#[test]
fn card_local_evidence_keeps_local_identity_namespaces_and_revisions() {
    let local = LocalCardId {
        namespace: "00000000-0000-4000-8000-0000000000c0".into(),
        card: PROBE.into(),
        revision: 1,
    };
    let source = serde_json::json!({
        "oracle_id":"", "local_id":local,
        "name":"Local Probe", "layout":"normal", "type_line":"Artifact",
        "oracle_text":"{2}: Draw a card.",
    });
    let ruleset = default_ruleset().unwrap();
    let compile = |id: &LocalCardId| {
        let mut source = source.clone();
        source["local_id"] = serde_json::to_value(id).unwrap();
        compile_oracle_fixture(&source.to_string(), &ruleset).unwrap()
    };
    let input = compile(&local);
    let first = draft(std::slice::from_ref(&input), &base()).unwrap();
    assert!(first.contains_key(&CardKey::Local(local.clone())));
    assert!(matches!(
        draft(&[input.clone(), input.clone()], &base()),
        Err(Error::Compilation(CatalogCompilationError::Catalog(
            CatalogError::DuplicateLocalCardId
        )))
    ));
    let mut tampered = input.clone();
    tampered.card.local_id.as_mut().unwrap().revision += 1;
    assert!(draft(&[tampered], &base()).is_err());
    let revised = compile(&LocalCardId {
        revision: 2,
        ..local.clone()
    });
    let namespaced = compile(&LocalCardId {
        namespace: "00000000-0000-4000-8000-0000000000c2".into(),
        ..local.clone()
    });
    let records = draft(&[input, revised, namespaced], &base()).unwrap();
    assert_eq!(records.len(), 3);
    assert_eq!(
        records[&CardKey::Local(local.clone())],
        first[&CardKey::Local(local)]
    );
    assert!(records.keys().all(|key| matches!(key, CardKey::Local(_))));
    assert_eq!(
        records
            .values()
            .map(|r| r.catalog_hash)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
}
