//! A contextual X clause binds the verified spell it actually constrains.
use super::*;
use crate::{
    AbilityContextSubject, CatalogRulesTextPolicy, CompiledCard, compile_catalog, default_ruleset,
};
const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/registered-variable-constraints.jsonl"
));

#[cfg(feature = "oracle-grammar")]
#[test]
fn oracle_binds_only_the_typed_x_clause_to_the_spell() {
    let ruleset = default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (index, line) in FIXTURE.lines().enumerate() {
        let compiled = grammar.compile_json_line(line, &ruleset).unwrap();
        let contexts = |card: &CompiledCard| {
            card.abilities
                .iter()
                .flat_map(|ability| ability.context_syntax.iter().cloned())
                .collect::<Vec<_>>()
        };
        let origins = contexts(&compiled);
        assert_eq!(origins.len(), 1);
        assert_eq!(origins[0].value().clause_index, usize::from(index == 0));
        let result = catalog(compiled);
        assert_eq!(
            result
                .ability_syntax
                .records
                .iter()
                .filter(|record| record.subject.context.is_some())
                .count(),
            1
        );
    }
}

fn compile(source: &str) -> CompiledCard {
    crate::compile_oracle_fixture(source, &default_ruleset().unwrap())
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
fn variable_clauses_bind_verified_carriers_and_retained_evidence() {
    let cards = FIXTURE.lines().map(compile).collect::<Vec<_>>();
    for (index, card) in cards.iter().enumerate() {
        let carriers = card
            .abilities
            .iter()
            .filter(|ability| !ability.context_syntax.is_empty())
            .collect::<Vec<_>>();
        assert_eq!(carriers.len(), 1);
        let carrier = carriers[0];
        let origin = &carrier.context_syntax[0];
        let context = origin.value();
        assert_eq!(context.face_index, carrier.face_index);
        assert_eq!(context.clause_index, usize::from(index == 0));
        let oracle = &card.card.faces[0].oracle_text;
        assert_eq!(
            &oracle[context.source_start..][..context.clause.len()],
            context.clause
        );
        assert!(context.subject.matches_spec(&carrier.spec));
        assert_eq!(
            origin.identity().fixtures,
            ["fixtures/cards/registered-variable-constraints.jsonl"]
        );
        assert_eq!(
            origin.identity().id,
            if index == 0 {
                "mtg.context.variable.maximum"
            } else {
                "mtg.context.variable.definition"
            }
        );
        assert!(
            card.abilities
                .iter()
                .filter(|ability| ability.spec.kind != crate::AbilityKind::Spell)
                .all(|ability| ability.context_syntax.is_empty())
        );
        let mut plain = card.clone();
        for ability in &mut plain.abilities {
            ability.context_syntax.clear();
        }
        assert_eq!(
            plain.structured_evidence_hash(),
            card.structured_evidence_hash()
        );
        assert!(crate::draft_evidence(&[plain.clone()]).is_err());
        crate::draft_evidence(std::slice::from_ref(card)).unwrap();
        let result = catalog(card.clone());
        let without = crate::build_catalog(vec![plain], &result.ruleset).unwrap();
        assert_eq!(result.catalog, without);
        let contexts = result
            .ability_syntax
            .records
            .iter()
            .filter(|record| record.subject.context.is_some())
            .collect::<Vec<_>>();
        assert_eq!(contexts.len(), 1);
        let record = contexts[0];
        assert_eq!(record.subject.context.as_ref(), Some(context));
        assert_eq!(record.syntax, origin.identity());
        assert!(
            context
                .subject
                .matches_definition(&record.definition.definition)
        );
        let definition = result.catalog.ability(record.subject.ability).unwrap();
        assert_eq!(definition, &record.definition.definition);
        assert_eq!(
            result
                .catalog
                .program(definition.programs.resolution.unwrap()),
            Some(&carrier.program)
        );
        assert_eq!(record.subject.ordinal, carrier.ordinal);
        assert_ne!(
            usize::try_from(record.subject.ordinal).unwrap(),
            context.clause_index
        );
    }
    let evidence = crate::draft_evidence(&cards).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(FIXTURE, &evidence).unwrap();
    assert_eq!(
        crate::encode_cardpack(&crate::load_cardpack(&bytes).unwrap()).unwrap(),
        bytes
    );
}
#[test]
fn context_bindings_refuse_changed_limits_traits_programs_and_forged_context() {
    for (index, line) in FIXTURE.lines().enumerate() {
        let result = catalog(compile(line));
        let record = result
            .ability_syntax
            .records
            .iter()
            .find(|record| record.subject.context.is_some())
            .unwrap();
        let mut changed = result.catalog.clone();
        let definition = changed
            .abilities
            .iter_mut()
            .find(|ability| ability.id == record.subject.ability)
            .unwrap();
        if index == 0 {
            definition.variable_maximum = None;
        } else {
            definition.traits.remove(
                &crate::AbilityTrait::ChosenXEqualsOpponentGraveyardArtifactOrCreatureCount,
            );
        }
        assert_eq!(result.catalog.programs, changed.programs);
        assert!(bind(vec![record.clone()], &changed).is_err());
        let mut changed = result.catalog.clone();
        changed.programs.clear();
        assert!(bind(vec![record.clone()], &changed).is_err());
        let mut wrong_face = record.clone();
        wrong_face.subject.context.as_mut().unwrap().face_index += 1;
        assert!(bind(vec![wrong_face.clone()], &result.catalog).is_err());
        wrong_face.subject.face_index += 1;
        assert!(bind(vec![wrong_face], &result.catalog).is_err());
        let mut not_intrinsic = result.catalog.clone();
        for face in &mut not_intrinsic.faces {
            face.abilities.retain(|id| *id != record.subject.ability);
        }
        assert!(bind(vec![record.clone()], &not_intrinsic).is_err());
        let mut wrong_subject = record.clone();
        wrong_subject.subject.context.as_mut().unwrap().subject = if index == 0 {
            AbilityContextSubject::VariableDefinition(
                crate::VariableDefinition::OpponentGraveyardArtifactOrCreatureCards,
            )
        } else {
            AbilityContextSubject::VariableMaximum(crate::VariableMaximum::ControlledSnowLands)
        };
        assert!(bind(vec![wrong_subject], &result.catalog).is_err());
        let mut source = compile(line);
        let carrier = source
            .abilities
            .iter_mut()
            .find(|ability| !ability.context_syntax.is_empty())
            .unwrap();
        carrier.spec.variable_maximum = None;
        carrier.spec.variable_definition = None;
        let ruleset =
            crate::ruleset_for_cards(&default_ruleset().unwrap(), std::slice::from_ref(&source))
                .unwrap();
        assert!(crate::catalog_builder::build_catalog_with_syntax(vec![source], &ruleset).is_err());
    }
}
#[test]
fn constraints_stay_on_their_source_face_and_require_a_following_spell() {
    let constraint = "X can't be greater than the number of snow lands you control.";
    let fixture: serde_json::Value = serde_json::from_str(FIXTURE.lines().next().unwrap()).unwrap();
    let spell = fixture["oracle_text"]
        .as_str()
        .unwrap()
        .split_once('\n')
        .unwrap()
        .1;
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-0000000000f2", "name": "Left // Right", "layout": "split",
        "card_faces": [
            {"name":"Left", "type_line":"Instant", "mana_cost":"{X}{U}", "oracle_text":spell},
            {"name":"Right", "type_line":"Instant", "mana_cost":"{U}", "oracle_text":"Draw a card."},
        ],
    });
    let card = compile(&source.to_string());
    // The spell can supply a nonintrinsic delayed ability. Only the
    // constrained spell on the left face owns the printed context.
    let mut spells = card
        .abilities
        .iter()
        .filter(|a| a.intrinsic && a.spec.kind == crate::AbilityKind::Spell);
    let left = spells.next().unwrap();
    let right = spells.next().unwrap();
    assert!(spells.next().is_none());
    assert_eq!((left.face_index, right.face_index), (0, 1));
    assert_eq!(left.context_syntax.len(), 1);
    assert_eq!(left.context_syntax[0].value().clause_index, 0);
    assert!(
        card.abilities
            .iter()
            .filter(|a| !a.intrinsic || a.face_index != 0)
            .all(|a| a.context_syntax.is_empty())
    );
    let result = compile_catalog(
        &default_ruleset().unwrap(),
        vec![card],
        None,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap();
    let contexts = result
        .ability_syntax
        .records
        .iter()
        .filter(|record| record.subject.context.is_some())
        .collect::<Vec<_>>();
    assert_eq!(contexts.len(), 1);
    assert_eq!(contexts[0].subject.face_index, 0);

    let mut orphan = source;
    orphan["card_faces"][0]["oracle_text"] = format!("{spell}\n{constraint}").into();
    crate::compile_oracle_fixture(&orphan.to_string(), &default_ruleset().unwrap())
        .expect_err("orphan constraint must be rejected");
}
#[test]
fn constraint_on_x_in_mana_cost_stays_on_its_face() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-0000000000f2", "name": "Left // Right", "layout": "split",
        "card_faces": [
            {"name":"Left", "type_line":"Instant", "mana_cost":"{X}{U}", "oracle_text":"X can't be greater than the number of snow lands you control.\nYou gain 1 life."},
            {"name":"Right", "type_line":"Instant", "mana_cost":"{U}", "oracle_text":"Draw a card."},
        ],
    });
    let result = compile_catalog(
        &default_ruleset().unwrap(),
        vec![compile(&source.to_string())],
        None,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap();
    let contexts = result
        .ability_syntax
        .records
        .iter()
        .filter(|record| record.subject.context.is_some())
        .collect::<Vec<_>>();
    assert_eq!(contexts.len(), 1);
    assert_eq!(contexts[0].subject.face_index, 0);
}
#[test]
fn orphan_and_invalid_constraints_are_rejected() {
    let mut source: crate::CardSource =
        serde_json::from_str(FIXTURE.lines().nth(1).unwrap()).unwrap();
    for text in [
        "X can't be greater than the number of snow lands you control.",
        "Draw a card.\nX can't be greater than the number of creatures you control.",
        "Draw a card.\nX is the number of cards in your hand as you cast this spell.",
    ] {
        source.oracle_text = Some(text.into());
        assert!(
            crate::CardCompilerInput::Oracle(source.clone())
                .compile(&default_ruleset().unwrap())
                .is_err()
        );
    }
}
