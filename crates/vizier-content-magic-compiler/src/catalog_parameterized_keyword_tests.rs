//! Parameterized keyword programs and printed flags bind through the Oracle AST.
use super::*;
use crate::{CatalogRulesTextPolicy, compile_catalog, compile_oracle_fixture, default_ruleset};
const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/registered-parameterized-keywords.jsonl"
));
fn compile(source: &str) -> CompiledCard {
    compile_oracle_fixture(source, &default_ruleset().unwrap())
        .unwrap_or_else(|error| panic!("{source}: {error:?}"))
}
fn catalog(card: CompiledCard) -> crate::CompiledCatalog {
    compile_catalog(
        &default_ruleset().unwrap(),
        vec![card],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
}
#[test]
fn parameterized_keyword_sources_keep_typed_programs_and_runtime_bytes() {
    crate::compiler_amplify::tests::numeric_amplify_is_typed_rendered_and_round_tripped();
    crate::compiler_amplify::tests::amplify_near_misses_and_missing_numeric_text_are_refused();
    crate::compiler_tribute::tests::tribute_compiles_renders_and_round_trips();
    crate::compiler_dredge::tests::numeric_dredge_is_graveyard_only_typed_and_rendered();
    crate::compiler_dredge::tests::malformed_dredge_and_corrupted_programs_are_refused();
    crate::compiler_riot::tests::riot_compiles_renders_and_round_trips_from_oracle();
    crate::compiler_devour::tests::numeric_devour_is_typed_rendered_and_round_tripped();
    crate::compiler_devour::tests::devour_near_misses_and_missing_numeric_text_are_refused();
    let cards = FIXTURE.lines().map(compile).collect::<Vec<_>>();
    assert_eq!(cards.len(), 13);
    for card in &cards {
        assert!(
            card.frame_syntax
                .iter()
                .all(|origin| { matches!(origin.value().subject, FrameSyntaxSubject::Keyword(_)) })
        );
        assert!(!card.abilities.is_empty(), "{}", card.card.name);
        let mut missing = card.clone();
        missing.abilities.remove(0);
        assert!(missing.validate_sources().is_err(), "{}", card.card.name);
    }
    let evidence = crate::draft_evidence(&cards).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(FIXTURE, &evidence).unwrap();
    assert_eq!(
        crate::encode_cardpack(&crate::load_cardpack(&bytes).unwrap()).unwrap(),
        bytes
    );
}
#[test]
fn parameterized_membership_and_behavior_are_independently_bound() {
    let line = FIXTURE.lines().nth(5).unwrap();
    let card = compile(line);
    let result = catalog(card.clone());
    let mut missing = result.catalog.clone();
    missing.cards[0].keywords.clear();
    assert!(bind(prepare(std::slice::from_ref(&card)).unwrap(), &missing).is_err());
    let changed = compile(&line.replace("toxic 2", "toxic 3"));
    assert!(
        bind(
            prepare(std::slice::from_ref(&card)).unwrap(),
            &catalog(changed.clone()).catalog
        )
        .is_ok()
    );
    assert!(matches!(
        crate::decode_static_operation(&changed.abilities[0].program),
        Ok(crate::StaticOperation::Toxic { amount: 3 })
    ));
    let mut stale = card;
    stale.abilities = changed.abilities;
    assert!(stale.validate_sources().is_err());
}
#[test]
fn parameterized_transform_programs_bind_to_their_printed_faces() {
    let card = compile(FIXTURE.lines().last().unwrap());
    let result = catalog(card.clone());
    assert!(
        result
            .catalog
            .faces
            .iter()
            .all(|face| face.keywords.is_empty())
    );
    let [front, back] = result.catalog.cards[0].faces.as_slice() else {
        panic!("printed transform faces");
    };
    assert_eq!(card.abilities.len(), 2);
    for (&face, compiled) in [front, back].into_iter().zip(&card.abilities) {
        let definition = result.catalog.face(face).unwrap();
        let [ability] = definition.abilities.as_slice() else {
            panic!("exactly one ability per face");
        };
        let ability = result.catalog.ability(*ability).unwrap();
        assert_eq!(ability.owner, crate::AbilityOwner::Face(face));
        let program = ability
            .programs
            .resolution
            .or_else(|| ability.programs.continuous.first().copied())
            .unwrap();
        assert_eq!(result.catalog.program(program), Some(&compiled.program));
    }
    let mut wrong = card;
    wrong.abilities[0].face_index = 1;
    assert!(wrong.validate_sources().is_err());
}
#[test]
fn unprinted_and_structured_metadata_do_not_claim_parameterized_origins() {
    let line = FIXTURE.lines().next().unwrap();
    for text in ["Toxic", "Toxic nope", "Toxic -1"] {
        assert!(
            compile_oracle_fixture(&line.replace("Toxic 2", text), &default_ruleset().unwrap())
                .is_err()
        );
    }
    let repeated = compile(&line.replace("Toxic 2", "Toxic 2\\nToxic 2"));
    assert_eq!(
        repeated
            .abilities
            .iter()
            .map(|ability| ability.ordinal)
            .collect::<Vec<_>>(),
        [0, 1]
    );
    assert!(repeated.frame_syntax.is_empty());
    assert_eq!(catalog(repeated).catalog.abilities.len(), 2);
    let mut source: crate::CardSource =
        serde_json::from_str(FIXTURE.lines().nth(3).unwrap()).unwrap();
    source.oracle_text = None;
    let structured =
        crate::compile_structured_card(source, &[], &default_ruleset().unwrap()).unwrap();
    assert!(structured.frame_syntax.is_empty());
    // Existing Toxic grammar accepts an amount without a supplied metadata label.
    let mut source: serde_json::Value = serde_json::from_str(line).unwrap();
    source["keywords"] = serde_json::json!([]);
    let parsed = compile(&source.to_string());
    assert!(parsed.frame_syntax.is_empty());
    assert_eq!(parsed.abilities.len(), 1);
}
