//! Conditions of static abilities that the catalog states as one program.

use crate::gather::Gather as _;
use vizier_content_magic::{DefinitionCatalog, PermanentSetQuantifier, ProgramId};
use vizier_rules::{Operation, ProgramKind, QueryKind, ValueType};

use super::CompilePath;

fn compile(text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source("Creature", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

fn catalog(text: &str) -> DefinitionCatalog {
    let card = compile(text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn guards(catalog: &DefinitionCatalog) -> Vec<ProgramId> {
    catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter_map(|contribution| {
            let condition = contribution.condition.as_ref()?;
            let PermanentSetQuantifier::Program(program) = condition.quantifier else {
                return None;
            };
            assert!(!condition.negated);
            Some(program)
        })
        .gather()
}

#[test]
fn a_general_condition_guards_every_change_of_its_ability() {
    for (text, changes) in [
        (
            "As long as an opponent has 10 or less life, this creature gets +2/+1 and has intimidate.",
            1,
        ),
        (
            "As long as you control another multicolored permanent, this creature gets +1/+1 and has first strike.",
            1,
        ),
        (
            "As long as you have exactly 5 life, this creature gets +1/+1.",
            1,
        ),
        (
            "As long as you have exactly two cards in hand, this creature gets +1/+1.",
            1,
        ),
        (
            "This creature gets +2/+1 as long as you control no untapped lands.",
            1,
        ),
        (
            "This creature has lifelink as long as you control a Desert or there is a Desert card in your graveyard.",
            1,
        ),
        (
            "As long as you have 30 or more life and an opponent has 10 or less life, this creature gets +6/+6 and has flying.",
            1,
        ),
    ] {
        let catalog = catalog(text);
        let guards = guards(&catalog);
        assert!(guards.len() >= changes, "{text}: {guards:?}");
        for guard in guards {
            let program = catalog.program(guard).unwrap();
            assert_eq!(program.kind, ProgramKind::TriggerCondition, "{text}");
            assert!(
                vizier_content_magic::guards_static_ability(program),
                "{text}"
            );
            assert!(
                program.parameters.iter().all(|parameter| matches!(
                    parameter.value_type,
                    ValueType::Object | ValueType::Player
                )),
                "{text}"
            );
        }
    }
}

/// These forms had a direct catalog condition before the program existed.
#[test]
fn a_condition_with_a_catalog_form_keeps_it() {
    for text in [
        "This creature has vigilance as long as you control a Gate.",
        "As long as it's your turn, this creature has first strike.",
    ] {
        assert!(guards(&catalog(text)).is_empty(), "{text}");
    }
}

/// A guard can neither read a later layer nor hold a change of an earlier one.
#[test]
fn a_condition_that_could_read_its_own_change_refuses() {
    for text in [
        "This creature gets +1/+1 as long as you control another creature with power 4 or greater.",
        "This creature has haste as long as you control another creature with flying.",
        "As long as an opponent has 10 or less life, this creature is an artifact in addition to its other types.",
    ] {
        assert!(compile(text).is_err(), "{text}");
    }
}

#[test]
fn a_program_that_reads_power_or_keywords_is_not_a_guard() {
    let catalog = catalog(
        "As long as an opponent has 10 or less life, this creature gets +2/+1 and has intimidate.",
    );
    let guard = guards(&catalog)[0];
    let mut program = catalog.program(guard).unwrap().clone();
    assert!(vizier_content_magic::guards_static_ability(&program));
    let object = vizier_rules::Register::new(0, ValueType::Object);
    let out = vizier_rules::Register::new(200, ValueType::Int);
    program.operations.insert(
        0,
        Operation::Query {
            out,
            kind: QueryKind::ObjectPower,
            inputs: vec![object],
        },
    );
    assert!(!vizier_content_magic::guards_static_ability(&program));
}
