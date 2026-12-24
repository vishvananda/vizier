//! A static ability's change of power and toughness by a count.

use vizier_content_magic::{
    DefinitionCatalog, GrantedKeyword, StaticContribution, StaticObjectRelation, StaticOperation,
};
use vizier_rules::{ObjectPredicate, Operation};

use super::CompilePath;

fn catalog(type_line: &str, text: &str) -> DefinitionCatalog {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn contribution(catalog: &DefinitionCatalog) -> &StaticContribution {
    let mut contributions = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions);
    let contribution = contributions.next().expect("one contribution");
    assert!(contributions.next().is_none());
    contribution
}

fn operations(catalog: &DefinitionCatalog) -> Vec<StaticOperation> {
    let program = catalog.program(contribution(catalog).program).unwrap();
    vizier_content_magic::decode_static_operations(program).unwrap()
}

fn count_operations(catalog: &DefinitionCatalog) -> &[Operation] {
    let value = contribution(catalog).value.expect("a counted value");
    let program = catalog.program(value.program).unwrap();
    assert!(vizier_content_magic::guards_static_ability(program));
    &program.operations
}

fn refused(type_line: &str, text: &str) {
    let audits = super::tests::audit(type_line, text);
    assert!(
        audits.iter().any(|audit| !audit.refusals.is_empty()),
        "{text}: {audits:?}"
    );
}

#[test]
fn a_count_program_supplies_both_factors_for_the_source() {
    for (text, power, toughness) in [
        ("This creature gets +1/+1 for each land you control.", 1, 1),
        ("This creature gets +2/+0 for each land you control.", 2, 0),
        (
            "This creature gets -1/-1 for each other creature on the battlefield.",
            -1,
            -1,
        ),
    ] {
        let catalog = catalog("Creature", text);
        assert_eq!(
            contribution(&catalog).selector.object_relation,
            StaticObjectRelation::Source,
            "{text}"
        );
        assert_eq!(
            operations(&catalog),
            [StaticOperation::ModifyPowerToughnessByValue {
                power,
                toughness,
                fixed_power: 0,
                fixed_toughness: 0,
            }],
            "{text}"
        );
        count_operations(&catalog);
    }
}

#[test]
fn a_deployed_measure_keeps_its_program_where_it_serves_the_recipient() {
    let source = catalog(
        "Creature",
        "This creature gets +1/+1 for each creature you control.",
    );
    assert!(contribution(&source).value.is_none());
    assert!(matches!(
        operations(&source).as_slice(),
        [StaticOperation::ModifyPowerToughnessByCount { .. }]
    ));
    // No measure serves a selected set, so the count program does.
    let selected = catalog(
        "Creature",
        "Creatures you control get +1/+1 for each creature you control.",
    );
    assert!(contribution(&selected).value.is_some());
}

#[test]
fn keyword_grants_and_a_guard_stay_on_the_counted_contribution() {
    let keyword = catalog(
        "Artifact — Equipment",
        "Equipped creature gets +1/+0 for each Mountain you control and has trample.\nEquip {2}",
    );
    assert_eq!(
        operations(&keyword),
        [
            StaticOperation::ModifyPowerToughnessByValue {
                power: 1,
                toughness: 0,
                fixed_power: 0,
                fixed_toughness: 0,
            },
            StaticOperation::GrantSelectedKeyword(GrantedKeyword::Trample),
        ]
    );
    let guarded = catalog(
        "Creature",
        "As long as it's your turn, this creature gets +1/+0 for each land you control.",
    );
    assert!(contribution(&guarded).condition.is_some());
    assert!(contribution(&guarded).value.is_some());
}

#[test]
fn an_aura_counts_creatures_other_than_the_enchanted_one() {
    let catalog = catalog(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature gets +0/+2 for each other creature you control.",
    );
    assert_eq!(
        contribution(&catalog).selector.object_relation,
        StaticObjectRelation::AttachedToSource
    );
    assert_eq!(
        operations(&catalog),
        [StaticOperation::ModifyPowerToughnessByValue {
            power: 0,
            toughness: 2,
            fixed_power: 0,
            fixed_toughness: 0,
        }]
    );
    count_operations(&catalog);
}

#[test]
fn a_graveyard_card_count_leaves_tokens_out() {
    let catalog = catalog(
        "Creature",
        "This creature gets +1/+1 for each land card in your graveyard.",
    );
    let operations = count_operations(&catalog);
    assert!(operations.windows(2).any(|pair| matches!(
        pair,
        [
            Operation::Select { out, .. },
            Operation::SelectMatching {
                objects,
                predicate: ObjectPredicate::Not(token),
                ..
            },
        ] if out == objects && **token == ObjectPredicate::Token
    )));
}

#[test]
fn a_count_that_one_program_cannot_state_is_refused() {
    for text in [
        // The program reads no keyword, which layer 6 sets.
        "This creature gets +1/+1 for each creature with flying.",
        // Each affected permanent has its own count.
        "Creatures you control get +1/+1 for each +1/+1 counter on it.",
        // Power is set in the layer that the change applies in.
        "Creatures you control get +X/+X, where X is this creature's power.",
    ] {
        refused("Creature", text);
    }
}

/// One axis takes the count and the other a printed number.
#[test]
fn an_axis_without_the_count_adds_its_printed_number() {
    let catalog = catalog(
        "Artifact — Equipment",
        "Equipped creature gets +X/+1, where X is the number of artifacts you control.\nEquip {2}",
    );
    assert_eq!(
        operations(&catalog),
        [StaticOperation::ModifyPowerToughnessByValue {
            power: 1,
            toughness: 0,
            fixed_power: 0,
            fixed_toughness: 1,
        }]
    );
    count_operations(&catalog);
}
