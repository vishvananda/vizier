//! The last rare reads: numbers that a pure function states, the number of
//! kinds among a set, and facts that the shared predicate states.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_rules::{
    BlockRole, IntegerFunction, ObjectPredicate, ObjectQuality, Operation, ProgramKind,
    SharedQuality, SharedWith,
};

use super::bindings::Scope;
use super::context::Lowering;
use super::filter::{self, Reads};
use super::values;

fn operations(expr: &ir::Expr) -> Option<Vec<Operation>> {
    let mut scope = Scope::default();
    values::lower_int(&mut Lowering::default(), &mut scope, expr).ok()?;
    Some(scope.emitter.finish(ProgramKind::Resolution).operations)
}

fn functions(operations: &[Operation]) -> Vec<IntegerFunction> {
    operations
        .iter()
        .filter_map(|operation| {
            if let Operation::IntegerFunction { function, .. } = operation {
                Some(*function)
            } else {
                None
            }
        })
        .collect()
}

fn constant(value: i64) -> Box<ir::Expr> {
    Box::new(ir::Expr::Constant(value))
}

fn your_permanents() -> Box<ir::ObjectSet> {
    Box::new(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
            ir::PlayerRef::AbilityController,
        )),
    })
}

#[test]
fn a_power_and_a_selected_number_are_pure_functions() {
    let power = ir::Expr::Exponentiate(constant(2), constant(3));
    let lowered = operations(&power).expect("an integer power");
    assert_eq!(functions(&lowered), [IntegerFunction::Power]);

    let choice = ir::Expr::Conditional {
        condition: Box::new(ir::Condition::Compare {
            left: ir::Expr::Constant(6),
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(6),
            },
        }),
        then: constant(2),
        otherwise: constant(1),
    };
    let lowered = operations(&choice).expect("a number selected by a condition");
    assert_eq!(functions(&lowered), [IntegerFunction::Choose]);
}

#[test]
fn a_selected_number_with_an_unread_condition_is_refused() {
    let choice = ir::Expr::Conditional {
        condition: Box::new(ir::Condition::EventWasSacrifice),
        then: constant(2),
        otherwise: constant(1),
    };
    assert!(operations(&choice).is_none());
}

#[test]
fn each_permanent_type_and_color_pair_is_counted_once() {
    let types = ir::Expr::CountDistinct {
        objects: your_permanents(),
        property: ir::DistinctProperty::PermanentTypes,
    };
    let lowered = operations(&types).expect("permanent types among permanents");
    let selections = |lowered: &[Operation]| {
        lowered
            .iter()
            .filter(|operation| matches!(operation, Operation::SelectMatching { .. }))
            .count()
    };
    assert!(selections(&lowered) >= 6);

    let pairs = ir::Expr::CountDistinct {
        objects: your_permanents(),
        property: ir::DistinctProperty::ColorPairs,
    };
    assert!(selections(&operations(&pairs).expect("color pairs")) >= 10);

    let costs = ir::Expr::CountDistinct {
        objects: your_permanents(),
        property: ir::DistinctProperty::UnlockedDoorNames,
    };
    assert!(operations(&costs).is_none());
}

#[test]
fn abilities_among_objects_count_only_listed_keywords() {
    let listed = |forms: &[&str]| ir::Expr::AbilitiesAmong {
        abilities: Box::new(ir::Operand::List(
            forms
                .iter()
                .map(|form| ir::Operand::Term {
                    family: "CheckHasable".to_owned(),
                    form: (*form).to_owned(),
                    operands: Vec::new(),
                })
                .collect(),
        )),
        objects: your_permanents(),
    };
    assert!(operations(&listed(&["Flying", "AnyHexproof", "Trample"])).is_some());
    assert!(operations(&listed(&["Flying", "AnyLandwalk"])).is_none());
}

#[test]
fn a_basic_land_type_is_one_atom_and_no_subtype_word() {
    let lowered = filter::lower_reading(
        &mut Lowering::default(),
        &mut Scope::default(),
        Reads::default(),
        &ir::ObjectFilter::HasBasicLandType,
    )
    .expect("a fixed rules category");
    assert_eq!(lowered.predicate, Some(ObjectPredicate::HasBasicLandType));
    assert!(lowered.inputs.is_empty());
}

#[test]
fn the_most_common_creature_type_is_read_where_a_set_can_be_computed() {
    let filter = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::MostCommonCreatureTypeIn(ir::PlayerRef::AbilityController),
    ]);
    // The cards of a library are counted only as an object resolves (rules
    // 401.2 and 608.2h).
    let read = |computed| {
        filter::lower_reading(
            &mut Lowering::default(),
            &mut Scope {
                resolution: super::bindings::Resolution::Spell,
                ..Scope::default()
            },
            Reads {
                source: true,
                computed,
                ..Reads::default()
            },
            &filter,
        )
        .ok()
    };
    assert!(read(false).is_none());
    let predicate = read(true)
        .expect("a computed set")
        .predicate
        .expect("atoms");
    let mut most_common = false;
    predicate.visit(&mut |node| {
        most_common |= matches!(
            node,
            ObjectPredicate::Shares {
                quality: SharedQuality::Of(ObjectQuality::CreatureType),
                with: SharedWith::MostCommonOf,
                ..
            }
        );
    });
    assert!(most_common);
}

fn compiled(type_line: &str, text: &str) -> crate::CompiledCard {
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&super::tests::probe_source(type_line, text), &rules);
    assert_eq!(path, super::CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

#[test]
fn each_main_phase_is_one_trigger_step() {
    let card = compiled(
        "Enchantment",
        "At the beginning of each of your main phases, add {G}{G}.",
    );
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.step, Some(crate::TriggerStep::MainPhase));
}

#[test]
fn the_first_draw_of_a_draw_step_is_excepted_at_the_observer() {
    let card = compiled(
        "Creature",
        "Whenever an opponent draws a card except the first one they draw in each of their draw steps, put a +1/+1 counter on this creature.",
    );
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.observation_condition,
        Some(crate::TriggerObservationCondition::ExceptFirstDrawOfDrawStep)
    );
}

#[test]
fn a_block_or_a_pairing_with_a_described_creature_is_one_atom() {
    let goblin = Box::new(ir::ObjectFilter::CardType(CardType::Creature));
    let read = |filter: &ir::ObjectFilter, computed| {
        filter::lower_reading(
            &mut Lowering::default(),
            &mut Scope::default(),
            Reads {
                computed,
                ..Reads::default()
            },
            filter,
        )
        .ok()
        .and_then(|lowered| lowered.predicate)
    };
    for (filter, role) in [
        (
            ir::ObjectFilter::BlockingAny(goblin.clone()),
            BlockRole::Blocker,
        ),
        (
            ir::ObjectFilter::BlockedByAny(goblin.clone()),
            BlockRole::Blocked,
        ),
    ] {
        assert!(matches!(
            read(&filter, true),
            Some(ObjectPredicate::InBlockWith { role: own, .. }) if own == role
        ));
        // A departed candidate keeps its opponents and not the side.
        assert!(read(&filter, false).is_none());
    }
    assert!(matches!(
        read(&ir::ObjectFilter::PairedWith(goblin), true),
        Some(ObjectPredicate::PairedWith(_))
    ));
}
