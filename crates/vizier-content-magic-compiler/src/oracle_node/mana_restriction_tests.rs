use crate::gather::Gather as _;
use oracle_ir_grammar::model::{
    ir::{self, ManaUse, ObjectFilter},
    mtg_types::{CardType, SubType, SuperType},
};

use super::mana::spend_restriction;
use crate::{
    ManaColor, ManaPayments, ManaSpendAtom as Atom, ManaSpendQualitySpec as Quality,
    ManaSpendRestrictionSpec as Restriction, ManaSpendTerm, PermanentType, RegionCardType,
    Supertype,
};

type Term = ManaSpendTerm<Quality>;

fn cast(filter: ObjectFilter) -> ManaUse {
    ManaUse::CastSpell(filter)
}

fn activate(sources: ObjectFilter, permanents_only: bool) -> ManaUse {
    ManaUse::ActivateAbility {
        sources,
        permanents_only,
    }
}

fn terms(restriction: &ManaUse) -> Vec<Term> {
    let Some(Restriction::Predicate(spec)) = spend_restriction(restriction) else {
        panic!("expected a predicate for {restriction:?}");
    };
    spec.terms.into_iter().flatten().gather()
}

fn term(group: u8, payments: u8, quality: Quality) -> Term {
    ManaSpendTerm {
        group,
        payments,
        negated: false,
        atom: Atom::Quality(quality),
    }
}

fn dragon() -> ObjectFilter {
    ObjectFilter::Subtype(SubType::Dragon)
}

#[test]
fn one_quality_lowers_to_one_alternative() {
    let multicolored = ObjectFilter::Property {
        property: ir::Property::ColorCount,
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::Greater,
            value: ir::Expr::Constant(1),
        },
    };
    for (filter, quality) in [
        (dragon(), Quality::Subtype("Dragon")),
        (
            ObjectFilter::Supertype(SuperType::Legendary),
            Quality::Supertype(Supertype::Legendary),
        ),
        (
            ObjectFilter::Color(ir::ManaColor::Red),
            Quality::Color(ManaColor::Red),
        ),
        (ObjectFilter::Colorless, Quality::Colorless),
        (multicolored, Quality::Multicolored),
    ] {
        assert_eq!(terms(&cast(filter)), [term(0, ManaPayments::CAST, quality)]);
    }
    let creature = RegionCardType::Permanent(PermanentType::Creature);
    assert_eq!(
        terms(&cast(ObjectFilter::AllOf(vec![
            ObjectFilter::CardType(CardType::Creature),
            dragon(),
        ]))),
        [
            term(0, ManaPayments::CAST, Quality::CardType(creature)),
            term(0, ManaPayments::CAST, Quality::Subtype("Dragon")),
        ]
    );
}

#[test]
fn color_count_boundaries_are_exact_and_keep_the_non_x_conjunction() {
    let count = |comparison, bound| ObjectFilter::Property {
        property: ir::Property::ColorCount,
        test: ir::NumberTest::Compare {
            comparison,
            value: ir::Expr::Constant(bound),
        },
    };
    let not_x = || ObjectFilter::Not(Box::new(ObjectFilter::State(ir::ObjectState::HasX)));
    let restriction =
        |comparison, bound| cast(ObjectFilter::AllOf(vec![not_x(), count(comparison, bound)]));
    let greater_zero = restriction(ir::Comparison::Greater, 0);
    let at_least_one = restriction(ir::Comparison::GreaterOrEqual, 1);
    assert_eq!(
        spend_restriction(&greater_zero),
        spend_restriction(&at_least_one)
    );
    let lowered = terms(&at_least_one);
    assert!(
        lowered
            .iter()
            .any(|term| { term.negated && term.atom == Atom::Quality(Quality::Colorless) })
    );
    assert!(lowered.iter().any(|term| {
        term.negated
            && term.atom == Atom::Quality(Quality::Fact(crate::ManaSpendFact::VariableCost))
    }));
    assert_eq!(
        spend_restriction(&cast(count(ir::Comparison::Greater, 1))),
        spend_restriction(&cast(count(ir::Comparison::GreaterOrEqual, 2)))
    );
    for (comparison, bound) in [
        (ir::Comparison::GreaterOrEqual, 0),
        (ir::Comparison::Greater, 2),
        (ir::Comparison::GreaterOrEqual, 3),
        (ir::Comparison::Equal, 6),
        (ir::Comparison::Equal, -1),
    ] {
        assert_eq!(spend_restriction(&cast(count(comparison, bound))), None);
    }
}

#[test]
fn permanent_abilities_and_source_abilities_stay_distinct() {
    for (permanents_only, activation) in [
        (true, ManaPayments::ACTIVATE_PERMANENT),
        (false, ManaPayments::ACTIVATE),
    ] {
        let dragons = |payments| [term(0, payments, Quality::Subtype("Dragon"))];
        assert_eq!(
            terms(&activate(dragon(), permanents_only)),
            dragons(activation)
        );
        let either = ManaUse::Either(vec![cast(dragon()), activate(dragon(), permanents_only)]);
        assert_eq!(terms(&either), dragons(ManaPayments::CAST | activation));
    }
}

#[test]
fn a_spell_type_or_any_ability_keeps_two_alternatives() {
    let either = ManaUse::Either(vec![
        cast(ObjectFilter::CardType(CardType::Artifact)),
        activate(ObjectFilter::Any, false),
    ]);
    let artifact = Quality::CardType(RegionCardType::Permanent(PermanentType::Artifact));
    assert_eq!(
        terms(&either),
        [
            term(0, ManaPayments::ACTIVATE, Quality::Any),
            term(1, ManaPayments::CAST, artifact),
        ]
    );
}

#[test]
fn printed_order_does_not_change_the_restriction() {
    let goblin = ObjectFilter::Subtype(SubType::Goblin);
    assert_eq!(
        spend_restriction(&cast(ObjectFilter::AnyOf(vec![dragon(), goblin.clone()]))),
        spend_restriction(&cast(ObjectFilter::AnyOf(vec![goblin, dragon()])))
    );
}

#[test]
fn an_inexact_alternative_refuses_the_whole_restriction() {
    for restriction in [
        cast(ObjectFilter::Color(ir::ManaColor::Chosen)),
        cast(ObjectFilter::AnyOf(Vec::new())),
        cast(ObjectFilter::AnyOf(vec![dragon(), dragon()])),
        cast(ObjectFilter::AnyOf(vec![dragon(), ObjectFilter::Tapped])),
        ManaUse::Either(Vec::new()),
    ] {
        assert_eq!(spend_restriction(&restriction), None, "{restriction:?}");
    }
}

#[test]
fn exact_color_count_is_bounded_and_keeps_the_payment_kind() {
    for count in 0..=5 {
        let filter = ObjectFilter::Property {
            property: ir::Property::ColorCount,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(i64::from(count)),
            },
        };
        assert_eq!(
            terms(&cast(filter)),
            [term(
                0,
                ManaPayments::CAST,
                Quality::Fact(crate::ManaSpendFact::ExactColorCount(count))
            )]
        );
    }
}
