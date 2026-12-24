//! The affected sets of static abilities that need the shared predicate
//! (rules 611.3a, 613.6 and 613.8).

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::{CardType, SuperType};
use vizier_rules::ObjectPredicate;

use super::NodeAbility;
use super::context::Lowering;
use super::rule_change;
use super::static_ability::lower_static;
use crate::{StaticControllerScope, StaticObjectRelation, StaticPermanentSelector};

fn creatures_that(atoms: Vec<ir::ObjectFilter>, change: ir::Change) -> ir::Ability {
    let mut parts = vec![ir::ObjectFilter::CardType(CardType::Creature)];
    parts.extend(atoms);
    ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::AllOf(parts),
        }),
        changes: vec![change],
    }
}

fn selected(ability: &ir::Ability) -> Option<StaticPermanentSelector> {
    let Ok(NodeAbility::Static(node)) = lower_static(&mut Lowering::default(), ability, None)
    else {
        return None;
    };
    node.contribution
        .map(|contribution| contribution.selector)
        .or_else(|| {
            node.effects
                .iter()
                .find_map(|effect| effect.static_selector().cloned())
        })
}

fn pump() -> ir::Change {
    ir::Change::Pump {
        power: ir::Expr::Constant(1),
        toughness: ir::Expr::Constant(1),
    }
}

fn without(filter: ir::ObjectFilter) -> ir::ObjectFilter {
    ir::ObjectFilter::Not(Box::new(filter))
}

#[test]
fn colorless_creatures_keep_their_other_atoms_beside_the_predicate() {
    let ability = creatures_that(
        vec![
            ir::ObjectFilter::Colorless,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            without(ir::ObjectFilter::SameObject(ir::ObjectRef::Source)),
        ],
        pump(),
    );
    let selector = selected(&ability).unwrap();
    assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::OtherThanSource
    );
    assert_eq!(
        selector.predicate.unwrap().predicate,
        ObjectPredicate::Colorless
    );
}

#[test]
fn a_negated_supertype_and_keyword_become_the_predicate() {
    for atom in [
        ir::ObjectFilter::Supertype(SuperType::Legendary),
        ir::ObjectFilter::HasKeyword(ir::Keyword::Flying),
    ] {
        let selector = selected(&creatures_that(vec![without(atom)], pump())).unwrap();
        let predicate = selector.predicate.unwrap().predicate;
        assert!(
            matches!(predicate, ObjectPredicate::Not(_)),
            "{predicate:?}"
        );
    }
}

/// A set that the fields of the selector state keeps its earlier form.
#[test]
fn a_set_of_plain_atoms_has_no_predicate() {
    let ability = creatures_that(
        vec![ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
            ir::PlayerRef::AbilityController,
        ))],
        pump(),
    );
    assert!(selected(&ability).unwrap().predicate.is_none());
}

/// Layer 6 cannot select by the keywords that it sets, and layer 2 cannot
/// select by the color that layer 5 sets (rule 613.8).
#[test]
fn a_change_cannot_read_a_fact_of_its_own_or_a_later_layer() {
    let keyword = creatures_that(
        vec![without(ir::ObjectFilter::HasKeyword(ir::Keyword::Flying))],
        ir::Change::GrantKeyword(ir::Keyword::Reach),
    );
    assert!(selected(&keyword).is_none());
    let control = creatures_that(
        vec![ir::ObjectFilter::Colorless],
        ir::Change::SetController(ir::PlayerRef::AbilityController),
    );
    assert!(selected(&control).is_none());
    let color = creatures_that(
        vec![ir::ObjectFilter::Colorless],
        ir::Change::GrantKeyword(ir::Keyword::Reach),
    );
    assert!(selected(&color).unwrap().predicate.is_some());
}

/// No bound of the engine stops the circle of two related objects.
#[test]
fn a_related_object_is_refused() {
    let attached = ir::ObjectFilter::HasAttached(Box::new(ir::ObjectFilter::Any));
    assert!(selected(&creatures_that(vec![attached], pump())).is_none());
}

fn prohibited(program: &vizier_rules::Program) -> Option<vizier_rules::ProhibitedAct> {
    program.operations.iter().find_map(|operation| {
        if let vizier_rules::Operation::EmitProhibition { act, .. } = operation {
            Some(*act)
        } else {
            None
        }
    })
}

fn nonbasic_lands() -> Vec<ir::ObjectFilter> {
    vec![
        ir::ObjectFilter::CardType(CardType::Land),
        without(ir::ObjectFilter::Supertype(SuperType::Basic)),
    ]
}

/// "Your opponents control" names the act, and the type line stays in the
/// predicate (rule 614.12).
#[test]
fn described_entering_permanents_state_an_entry_prohibition() {
    let mut parts = nonbasic_lands();
    parts.push(ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
        ir::PlayerRef::AbilityController,
    )));
    let program =
        rule_change::described_entry(&mut Lowering::default(), &ir::ObjectFilter::AllOf(parts))
            .unwrap();
    assert_eq!(
        prohibited(&program),
        Some(vizier_rules::ProhibitedAct::EntersUntappedUnderOpponent)
    );
    // A color is a characteristic of the permanent as it would exist, and
    // an attached object is not one yet.
    assert!(
        rule_change::described_entry(&mut Lowering::default(), &ir::ObjectFilter::Colorless)
            .is_ok()
    );
    let attached = ir::ObjectFilter::HasAttached(Box::new(ir::ObjectFilter::Any));
    assert!(rule_change::described_entry(&mut Lowering::default(), &attached).is_err());
}

#[test]
fn described_permanents_state_an_untap_prohibition() {
    let program = rule_change::described_untap(
        &mut Lowering::default(),
        &ir::ObjectFilter::AllOf(nonbasic_lands()),
    )
    .unwrap();
    assert_eq!(
        prohibited(&program),
        Some(vizier_rules::ProhibitedAct::UntapStep)
    );
}
