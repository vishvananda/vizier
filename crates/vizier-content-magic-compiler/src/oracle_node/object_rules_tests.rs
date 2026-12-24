//! Prohibitions, exemptions and permissions about permanents and cards: the
//! accepted readings and their near misses.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_rules::{Operation, Program, ProhibitedAct, TargetedBy};

use super::context::Lowering;
use super::rule_change;

fn act(program: &Program) -> Option<ProhibitedAct> {
    program.operations.iter().find_map(|operation| {
        if let Operation::EmitProhibition { act, .. } = operation {
            Some(*act)
        } else {
            None
        }
    })
}

fn creature() -> ir::ObjectFilter {
    ir::ObjectFilter::CardType(CardType::Creature)
}

fn not(filter: ir::ObjectFilter) -> ir::ObjectFilter {
    ir::ObjectFilter::Not(Box::new(filter))
}

fn mine() -> ir::ObjectFilter {
    ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
}

fn theirs() -> ir::ObjectFilter {
    ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
}

/// Rules 614.1d and 614.12: whose control binds is the act, and every
/// characteristic of the permanent as it would exist is in the predicate.
#[test]
fn an_entry_rule_keeps_the_controller_in_its_act() {
    let other = not(ir::ObjectFilter::SameObject(ir::ObjectRef::Source));
    for (controller, expected) in [
        (mine(), ProhibitedAct::EntersUntappedUnderController),
        (theirs(), ProhibitedAct::EntersUntappedUnderOpponent),
    ] {
        let filter = ir::ObjectFilter::AllOf(vec![creature(), other.clone(), controller]);
        let program = rule_change::described_entry(&mut Lowering::default(), &filter).unwrap();
        assert_eq!(act(&program), Some(expected));
    }
    let attached = ir::ObjectFilter::HasAttached(Box::new(ir::ObjectFilter::Any));
    assert!(rule_change::described_entry(&mut Lowering::default(), &attached).is_err());
}

fn untargetable(filter: ir::ObjectFilter) -> ir::RuleChange {
    ir::RuleChange::Prohibit(ir::ObjectAction::BeTargeted(filter))
}

/// Rules 115.4 and 113.7a: "abilities from nongreen sources your opponents
/// control" tests the source, and "abilities" alone keeps spells out of it.
#[test]
fn a_targeting_rule_reads_the_source_of_an_ability() {
    let source = ir::ObjectFilter::AllOf(vec![
        not(ir::ObjectFilter::Color(ir::ManaColor::Green)),
        theirs(),
    ]);
    let rule = untargetable(ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::AbilityOf(Box::new(source)),
        not(ir::ObjectFilter::OnStack(ir::StackTrait::Spell)),
    ]));
    let program = rule_change::targeting::lower(&mut Lowering::default(), &rule).unwrap();
    assert_eq!(
        act(&program),
        Some(ProhibitedAct::BeTargeted(TargetedBy {
            spells: false,
            abilities: true,
            opponents: false,
        }))
    );
    // A quality alone does not say whether it is the spell's or a source's.
    let bare = untargetable(ir::ObjectFilter::Color(ir::ManaColor::Green));
    assert!(rule_change::targeting::lower(&mut Lowering::default(), &bare).is_none());
}

fn land_with(abilities: ir::ActivationFilter) -> ir::ObjectFilter {
    ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::CardType(CardType::Land),
        ir::ObjectFilter::HasActivatedAbility(abilities),
    ])
}

/// Rules 502.3 and 605.1a: "an activated ability that isn't a mana ability"
/// is one test of one ability.
#[test]
fn an_untap_rule_tests_for_a_nonmana_ability() {
    use ir::ActivationFilter as A;
    let nonmana = A::Not(Box::new(A::Mana));
    let composed = land_with(A::All(vec![A::Any, nonmana]));
    let program = rule_change::described_untap(&mut Lowering::default(), &composed).unwrap();
    assert_eq!(act(&program), Some(ProhibitedAct::UntapStep));
    let siblings = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::HasActivatedAbility(A::Any),
        ir::ObjectFilter::CardType(CardType::Land),
        ir::ObjectFilter::HasActivatedAbility(A::Not(Box::new(A::Mana))),
    ]);
    let program = rule_change::described_untap(&mut Lowering::default(), &siblings).unwrap();
    assert_eq!(act(&program), Some(ProhibitedAct::UntapStep));
    let any = land_with(A::Any);
    assert!(rule_change::described_untap(&mut Lowering::default(), &any).is_err());
    let both = land_with(A::All(vec![A::Any, A::Mana]));
    assert!(rule_change::described_untap(&mut Lowering::default(), &both).is_err());
}
