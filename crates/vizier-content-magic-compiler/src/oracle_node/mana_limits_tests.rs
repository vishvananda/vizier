use crate::gather::Gather as _;
use oracle_ir_grammar::model::{
    ir::{self, ManaUse, ObjectFilter, ObjectState},
    mtg_types::{CardType, SuperType},
};

use super::mana::spend_restriction;
use crate::{
    ManaPayments, ManaRiderEffect, ManaRiderSpell, ManaSpendAtom as Atom,
    ManaSpendQualitySpec as Quality, ManaSpendRestrictionSpec as Restriction, ManaSpendRider,
    ManaSpendSubjectFact as Subject, ManaSpendTerm, PermanentType, RegionCardType,
};

type Term = ManaSpendTerm<Quality>;
type Rider = ManaSpendRider<Quality, RegionCardType>;

const CREATURE: RegionCardType = RegionCardType::Permanent(PermanentType::Creature);
const ENCHANTMENT: RegionCardType = RegionCardType::Permanent(PermanentType::Enchantment);

fn cast(filter: ObjectFilter) -> ManaUse {
    ManaUse::CastSpell(filter)
}

fn kind(card_type: CardType) -> ObjectFilter {
    ObjectFilter::CardType(card_type)
}

fn you() -> ir::PlayerSet {
    ir::PlayerSet::One(ir::PlayerRef::AbilityController)
}

fn cast_from(zone: ir::EventZone, players: ir::PlayerSet) -> ObjectFilter {
    ObjectFilter::Cast {
        by: None,
        from: Some(ir::ZoneScope::Players { zone, players }),
    }
}

fn not(restriction: ManaUse) -> ManaUse {
    ManaUse::Not(Box::new(restriction))
}

fn uncounterable(spells: ObjectFilter) -> ManaUse {
    ManaUse::SpentGives {
        spells,
        effects: vec![ir::Operand::Term {
            family: "SpellEffect".to_owned(),
            form: "CantBeCountered".to_owned(),
            operands: Vec::new(),
        }],
    }
}

fn predicate(restriction: &ManaUse) -> (Vec<Term>, Vec<Rider>) {
    let Some(Restriction::Predicate(spec)) = spend_restriction(restriction) else {
        panic!("expected a predicate for {restriction:?}");
    };
    (
        spec.terms.into_iter().flatten().gather(),
        spec.riders.into_iter().flatten().gather(),
    )
}

fn term(group: u8, payments: u8, negated: bool, atom: Atom<Quality>) -> Term {
    ManaSpendTerm {
        group,
        payments,
        negated,
        atom,
    }
}

#[test]
fn a_negated_use_permits_every_other_payment() {
    let caster = ir::PlayerSet::One(ir::PlayerRef::CasterOf(Box::new(ir::ObjectRef::Candidate)));
    for players in [you(), caster] {
        let (terms, riders) = predicate(&not(cast(cast_from(ir::EventZone::Hand, players))));
        assert_eq!(
            terms,
            [
                term(
                    0,
                    ManaPayments::NOT_CAST,
                    false,
                    Atom::Quality(Quality::Any)
                ),
                term(
                    1,
                    ManaPayments::CAST,
                    true,
                    Atom::Subject(Subject::CastFromHand)
                ),
            ]
        );
        assert!(riders.is_empty());
    }
}

#[test]
fn purposes_and_spells_form_one_union() {
    let (terms, _) = predicate(&ManaUse::Either(vec![
        cast(kind(CardType::Enchantment)),
        ManaUse::Purpose(ir::ManaPurpose::UnlockDoor),
        ManaUse::Purpose(ir::ManaPurpose::TurnFaceUp(ObjectFilter::Any)),
    ]));
    assert_eq!(
        terms,
        [
            term(
                0,
                ManaPayments::UNLOCK_DOOR | ManaPayments::TURN_FACE_UP,
                false,
                Atom::Quality(Quality::Any)
            ),
            term(
                1,
                ManaPayments::CAST,
                false,
                Atom::Quality(Quality::CardType(ENCHANTMENT))
            ),
        ]
    );
}

#[test]
fn your_graveyard_names_the_zone_and_the_owner() {
    let (terms, _) = predicate(&cast(cast_from(ir::EventZone::Graveyard, you())));
    assert_eq!(
        terms,
        [
            term(0, ManaPayments::CAST, false, Atom::Subject(Subject::Owned)),
            term(
                0,
                ManaPayments::CAST,
                false,
                Atom::Subject(Subject::CastFromGraveyard)
            ),
        ]
    );
}

#[test]
fn riders_keep_the_condition_of_each_alternative() {
    let (terms, riders) = predicate(&uncounterable(ObjectFilter::AnyOf(vec![
        kind(CardType::Instant),
        kind(CardType::Sorcery),
    ])));
    assert!(terms.is_empty());
    assert_eq!(riders.len(), 2);
    assert!(riders.iter().all(|rider| {
        rider.effect == ManaRiderEffect::CantBeCountered && rider.spell.is_some()
    }));

    let (terms, riders) = predicate(&ManaUse::All(vec![
        cast(ObjectFilter::Supertype(SuperType::Legendary)),
        uncounterable(ObjectFilter::Any),
    ]));
    assert_eq!(terms.len(), 1);
    assert_eq!(
        riders,
        [ManaSpendRider {
            effect: ManaRiderEffect::CantBeCountered,
            spell: None,
        }]
    );

    let (_, riders) = predicate(&uncounterable(ObjectFilter::AllOf(vec![
        kind(CardType::Creature),
        ObjectFilter::Not(Box::new(ObjectFilter::Color(ir::ManaColor::Red))),
    ])));
    assert_eq!(
        riders,
        [ManaSpendRider {
            effect: ManaRiderEffect::CantBeCountered,
            spell: Some(ManaRiderSpell {
                negated: true,
                quality: Quality::Color(crate::ManaColor::Red),
                card_type: Some(CREATURE),
            }),
        }]
    );
}

#[test]
fn a_payment_answers_the_kicker_and_the_x_of_a_cost() {
    for restriction in [
        cast(ObjectFilter::State(ObjectState::Kicked)),
        ManaUse::Purpose(ir::ManaPurpose::XCost),
    ] {
        assert!(spend_restriction(&restriction).is_some(), "{restriction:?}");
    }
}

#[test]
fn what_no_payment_can_answer_refuses() {
    let from_graveyard = cast_from(ir::EventZone::Graveyard, you());
    for restriction in [
        ManaUse::Purpose(ir::ManaPurpose::ClassLevel),
        // A source on the battlefield was not cast from a zone.
        ManaUse::ActivateAbility {
            sources: from_graveyard.clone(),
            permanents_only: false,
        },
        // "Not A and B" is two alternatives, which this form does not read.
        not(cast(from_graveyard)),
        not(ManaUse::Purpose(ir::ManaPurpose::Foretell)),
        // Two limits on one unit are not one union.
        ManaUse::All(vec![
            cast(kind(CardType::Creature)),
            cast(ObjectFilter::State(ObjectState::FaceDown)),
        ]),
        ManaUse::All(vec![
            cast(kind(CardType::Creature)),
            ManaUse::Persists(ir::Duration::EndOfCombat),
        ]),
        ManaUse::SpentGives {
            spells: ObjectFilter::Any,
            effects: vec![ir::Operand::Term {
                family: "SpellEffect".to_owned(),
                form: "Riot".to_owned(),
                operands: Vec::new(),
            }],
        },
    ] {
        assert_eq!(spend_restriction(&restriction), None, "{restriction:?}");
    }
}
