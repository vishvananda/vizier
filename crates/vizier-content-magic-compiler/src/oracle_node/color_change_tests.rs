//! Color changes of resolving abilities, and counted static conditions.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{StaticOperation, decode_static_operation};
use vizier_rules::{Operation, QueryKind};

use super::CompilePath;
use super::condition_frame::unread_count;

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

fn color_masks(type_line: &str, text: &str) -> Vec<u8> {
    let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let masks = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.continuous_programs)
        .filter_map(|program| {
            if let Ok(StaticOperation::SetColorSet(mask)) = decode_static_operation(program) {
                Some(mask)
            } else {
                None
            }
        })
        .gather();
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    masks
}

#[test]
fn an_activated_ability_sets_none_to_five_colors() {
    for (type_line, text, mask) in [
        (
            "Creature",
            "{2}: This creature becomes colorless until end of turn.",
            0,
        ),
        (
            "Creature",
            "{1}: This creature becomes all colors until end of turn.",
            0b1_1111,
        ),
        (
            "Artifact",
            "{G}{U}: This artifact becomes a 2/3 green and blue Crab artifact creature with hexproof until end of turn.",
            0b1_0010,
        ),
        (
            "Land",
            "{1}{U}{B}: Until end of turn, this land becomes a 3/2 blue and black Elemental creature. It's still a land. It can't be blocked this turn.",
            0b0_0110,
        ),
    ] {
        assert_eq!(color_masks(type_line, text), [mask], "{text}");
    }
}

#[test]
fn a_triggered_ability_holds_color_words_and_a_delayed_one_does_not() {
    let text = "Whenever this creature attacks, it becomes blue and red until end of turn.";
    compile("Creature", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    // The grammar reads a fresh target after the time as a delayed trigger
    // that announces it, and also reads one that waits for an event.
    for text in [
        "At the beginning of the next end step, target creature becomes blue until end of turn.",
        "Whenever a creature blocks this turn, it becomes blue until end of turn.",
    ] {
        let error = compile("Instant", text).expect_err(text);
        assert!(
            error.contains("[engine:color word snapshot of a delayed or reflexive trigger]"),
            "{text}: {error}"
        );
    }
}

#[test]
fn a_static_condition_reads_the_recorded_deaths_of_its_controller() {
    let text = "As long as a creature died under your control this turn, this creature gets +2/+0.";
    let card = compile("Creature", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let reads_deaths = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter_map(|contribution| {
            let condition = contribution.condition.as_ref()?;
            let vizier_content_magic::PermanentSetQuantifier::Program(program) =
                condition.quantifier
            else {
                return None;
            };
            catalog.program(program)
        })
        .any(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::FilteredCreatureDeathsThisTurn,
                        ..
                    }
                )
            })
        });
    assert!(reads_deaths);
}

#[test]
fn a_count_without_a_live_read_is_refused_by_name() {
    let compare = |left| ir::Condition::Compare {
        left,
        test: ir::NumberTest::compare(ir::Comparison::GreaterOrEqual, ir::Expr::Constant(1)),
    };
    assert_eq!(
        unread_count(&compare(ir::Expr::PlayerNumber {
            player: ir::PlayerRef::AbilityController,
            number: ir::PlayerNumber::UnspentMana,
        })),
        Some("no live count of unspent mana")
    );
    assert_eq!(unread_count(&compare(ir::Expr::Constant(1))), None);
}
