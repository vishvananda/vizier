use crate::{
    CatalogCompilationError, CatalogRulesTextPolicy, CompiledCard, compile_catalog, default_ruleset,
};
const CONTEXT: &str = include_str!("../../../fixtures/cards/registered-variable-constraints.jsonl");
fn card(kind: &str, text: &str) -> CompiledCard {
    crate::compile_oracle_fixture(
        &serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000000399", "name":"Claims probe",
            "layout":"normal", "type_line":kind, "oracle_text":text,
        })
        .to_string(),
        &default_ruleset().unwrap(),
    )
    .unwrap()
}
fn refused(card: CompiledCard) {
    let rules = default_ruleset().unwrap();
    for policy in [
        CatalogRulesTextPolicy::RequireComplete,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    ] {
        assert!(
            matches!(compile_catalog(&rules, vec![card.clone()], None, policy),
            Err(CatalogCompilationError::Compilation(errors))
                if errors.diagnostics.iter().any(|error| error.reason == crate::UnsupportedReason::InvalidSource))
        );
    }
    let parent = compile_catalog(
        &rules,
        vec![],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    assert!(matches!(
        crate::extend_catalog(&parent.catalog, &parent.ruleset, vec![card.clone()]),
        Err(CatalogCompilationError::Compilation(_))
    ));
    assert!(crate::draft_evidence(&[card]).is_err());
}
#[test]
fn owned_primary_claims_refuse_deletion_substitution_and_carrier_moves() {
    let original = card("Artifact", "{1}: Draw a card.\n{2}: You gain 1 life.");
    assert_eq!(original.abilities.len(), 2);
    for index in 0..original.abilities.len() {
        let mut missing = original.clone();
        missing.abilities.remove(index);
        refused(missing);
    }
    for mutation in 0..7 {
        let mut changed = original.clone();
        let ability = &mut changed.abilities[0];
        match mutation {
            0 => ability.source.push(' '),
            1 => ability.syntax_form.push('!'),
            2 => ability.mechanic_id.push('!'),
            3 => ability.ordinal += 1,
            4 => ability.face_index += 1,
            5 => ability.intrinsic = !ability.intrinsic,
            6 => changed.abilities.swap(0, 1),
            _ => unreachable!(),
        }
        refused(changed);
    }
    let mut missing = original;
    missing.abilities.clear();
    refused(missing);
}
#[test]
fn owned_context_claims_refuse_deletion_duplication_and_relocated_spans() {
    for line in CONTEXT.lines() {
        let original = crate::compile_oracle_fixture(line, &default_ruleset().unwrap()).unwrap();
        let index = original
            .abilities
            .iter()
            .position(|ability| !ability.context_syntax.is_empty())
            .unwrap();
        for mutation in 0..7 {
            let mut changed = original.clone();
            let contexts = &mut changed.abilities[index].context_syntax;
            match mutation {
                0 => contexts.clear(),
                1 => contexts.push(contexts[0].clone()),
                2..=5 => {
                    contexts[0] = contexts[0].clone().map(|mut source| {
                        match mutation {
                            2 => source.face_index += 1,
                            3 => source.clause_index += 1,
                            4 => source.source_start += 1,
                            5 => source.clause.push(' '),
                            _ => unreachable!(),
                        }
                        source
                    });
                }
                6 => changed.abilities[index].source.push(' '),
                _ => unreachable!(),
            }
            refused(changed);
        }
    }
}
#[test]
fn structured_and_generated_definitions_refuse_injected_printed_claims() {
    let oracle = card("Sorcery", "Draw a card.");
    let ruleset = default_ruleset().unwrap();
    let spell = crate::compile_oracle_fixture(CONTEXT.lines().next().unwrap(), &ruleset).unwrap();
    let printed_context = spell
        .abilities
        .iter()
        .flat_map(|ability| &ability.context_syntax)
        .next()
        .unwrap();
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000398", "name":"Structured probe",
        "layout":"normal", "type_line":"Sorcery",
    }))
    .unwrap();
    let structured = crate::compile_structured_card(
        source,
        &[crate::StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast: oracle.abilities[0].ast.clone(),
        }],
        &ruleset,
    )
    .unwrap();
    assert!(
        structured
            .abilities
            .iter()
            .all(|ability| ability.context_syntax.is_empty())
    );
    let admitted = compile_catalog(
        &ruleset,
        vec![structured.clone()],
        None,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap();
    assert!(admitted.ability_syntax.records.is_empty());
    let mut injected = structured;
    injected.abilities[0]
        .context_syntax
        .push(printed_context.clone());
    refused(injected);

    let generated = card(
        "Creature",
        "When this creature enters or dies, create a Food token.",
    );
    crate::draft_evidence(std::slice::from_ref(&generated)).unwrap();
    assert!(generated.tokens[0].abilities[0].context_syntax.is_empty());
    let mut injected = generated.clone();
    injected.tokens[0].abilities[0]
        .context_syntax
        .push(printed_context.clone());
    refused(injected);
    let mut missing = generated;
    missing.abilities.remove(1);
    refused(missing);
}

#[path = "compiler_ability_bodies_tests.rs"]
mod bodies;
