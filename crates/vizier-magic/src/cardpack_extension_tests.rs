use super::*;
use vizier_content_magic_compiler::{CardCompilerInput, CardSource, CatalogCompiler};

#[path = "cardpack_extension_invocation_tests.rs"]
mod invocations;

const CARD: &str = r#"{"oracle_id":"10000000-0000-4000-8000-000000001001","name":"Original Guide","layout":"normal","mana_cost":"{W}","type_line":"Creature — Bird","oracle_text":"Creatures you control get +1/+1.","power":"1","toughness":"1"}"#;

fn extension() -> (CardPack, vizier_content_magic_compiler::CompiledCatalog) {
    let parent = CardPack::from_json_lines(CARD).unwrap();
    let mut source: CardSource = serde_json::from_str(CARD).unwrap();
    source.oracle_id = "10000000-0000-4000-8000-000000001002".into();
    source.name = "Additional Guide".into();
    let compiled = CatalogCompiler::append_to_catalog(
        parent.catalog(),
        parent.ruleset(),
        &[CardCompilerInput::Oracle(source)],
        None,
    )
    .unwrap();
    (parent, compiled)
}

#[test]
fn appended_runtime_admission_matches_full_and_verifies_only_new_programs() {
    let (parent, compiled) = extension();
    let expected = CardPack::from_compiled_catalog(
        compiled.catalog.clone(),
        compiled.ruleset.clone(),
        compiled.canonical_hash,
    )
    .unwrap();
    let appended = compiled.catalog.programs.len() - parent.catalog.programs.len();
    let new_abilities = compiled.catalog.abilities.len() - parent.catalog.abilities.len();
    assert!(appended > 0);
    crate::state::profile::begin_transition_counts();
    let actual = CardPack::from_compiled_catalog_extending(
        &parent,
        compiled.catalog,
        compiled.ruleset,
        compiled.canonical_hash,
    )
    .unwrap();
    let counts = crate::state::profile::finish_transition_counts();
    assert_eq!(actual, expected);
    assert_eq!(counts.programs_verified_at_load, appended);
    assert_eq!(counts.resolution_abilities_verified_at_load, new_abilities);
    assert!(parent.id_for_name("Additional Guide").is_none());
}

#[test]
fn changed_prefix_or_verifier_inputs_take_full_admission() {
    let (parent, compiled) = extension();
    let mut changed = compiled.catalog.clone();
    changed.programs[0].operations.clear();
    let expected = CardPack::from_compiled_catalog(
        changed.clone(),
        compiled.ruleset.clone(),
        compiled.canonical_hash,
    );
    assert!(expected.is_err());
    assert_eq!(
        CardPack::from_compiled_catalog_extending(
            &parent,
            changed,
            compiled.ruleset,
            compiled.canonical_hash,
        ),
        expected
    );
    let ruleset = vizier_rules::RulesetBuilder::default().freeze().unwrap();
    let expected = CardPack::from_compiled_catalog(
        compiled.catalog.clone(),
        ruleset.clone(),
        compiled.canonical_hash,
    );
    // A static contribution needs no native calls. The smaller verifier may
    // still admit it, but must verify the complete prefix again.
    assert!(expected.is_ok());
    let total = compiled.catalog.programs.len();
    let total_abilities = compiled.catalog.abilities.len();
    crate::state::profile::begin_transition_counts();
    assert_eq!(
        CardPack::from_compiled_catalog_extending(
            &parent,
            compiled.catalog,
            ruleset,
            compiled.canonical_hash,
        ),
        expected
    );
    let counts = crate::state::profile::finish_transition_counts();
    assert_eq!(counts.programs_verified_at_load, total);
    assert_eq!(
        counts.resolution_abilities_verified_at_load,
        total_abilities
    );
}
