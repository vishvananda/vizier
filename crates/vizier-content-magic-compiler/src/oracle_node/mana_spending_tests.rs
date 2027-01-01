use crate::gather::Gather as _;
use oracle_ir_grammar::model::{
    ir::{
        self, Comparison, Expr, ManaUse, NumberTest, ObjectFilter, ObjectState, Property, ValueKind,
    },
    mtg_types::{CardType, SubType},
};

use super::{
    bindings::{EventPlayer, Resolution, Scope},
    context::Lowering,
    mana::spend_restriction,
    operation::lower_operation,
    replacement::EntryChoice,
};
use crate::{
    EntryValueKind, ManaPayments, ManaSpendAtom as Atom, ManaSpendFact as Fact,
    ManaSpendPredicateSpec, ManaSpendQualitySpec as Quality,
    ManaSpendRestrictionSpec as Restriction, ManaSpendTerm, PermanentType, RegionCardType,
};

type Term = ManaSpendTerm<Quality>;

const CREATURE: RegionCardType = RegionCardType::Permanent(PermanentType::Creature);

fn cast(filter: ObjectFilter) -> ManaUse {
    ManaUse::CastSpell(filter)
}

fn creature() -> ObjectFilter {
    ObjectFilter::CardType(CardType::Creature)
}

fn state(state: ObjectState) -> ObjectFilter {
    ObjectFilter::State(state)
}

fn chosen() -> ObjectFilter {
    ObjectFilter::Chosen(ValueKind::CreatureType)
}

fn mana_value(comparison: Comparison, bound: i64) -> ObjectFilter {
    ObjectFilter::Property {
        property: Property::ManaValue,
        test: NumberTest::Compare {
            comparison,
            value: Expr::Constant(bound),
        },
    }
}

fn at_least(bound: i64) -> ObjectFilter {
    mana_value(Comparison::GreaterOrEqual, bound)
}

fn term(group: u8, quality: Quality) -> Term {
    ManaSpendTerm {
        group,
        payments: ManaPayments::CAST,
        negated: false,
        atom: Atom::Quality(quality),
    }
}

fn of_creatures_term(group: u8) -> Term {
    term(group, Quality::CardType(CREATURE))
}

fn terms(restriction: &ManaUse) -> Vec<Term> {
    let Some(Restriction::Predicate(spec)) = spend_restriction(restriction) else {
        panic!("expected a predicate for {restriction:?}");
    };
    spec.terms.into_iter().flatten().gather()
}

#[test]
fn spell_facts_lower_to_terms() {
    for (filter, expected) in [
        (
            ObjectFilter::Not(Box::new(creature())),
            vec![Term {
                negated: true,
                ..of_creatures_term(0)
            }],
        ),
        (
            ObjectFilter::AllOf(vec![creature(), state(ObjectState::NoAbilities)]),
            vec![
                of_creatures_term(0),
                term(0, Quality::Fact(Fact::NoAbilities)),
            ],
        ),
        (
            state(ObjectState::HasX),
            vec![term(0, Quality::Fact(Fact::VariableCost))],
        ),
        (
            state(ObjectState::Commander),
            vec![term(0, Quality::Fact(Fact::Commander))],
        ),
        (
            ObjectFilter::AllOf(vec![creature(), chosen()]),
            vec![
                of_creatures_term(0),
                term(0, Quality::Fact(Fact::ChosenCreatureType)),
            ],
        ),
    ] {
        assert_eq!(terms(&cast(filter)), expected);
    }
    assert_eq!(
        spend_restriction(&ManaUse::Not(Box::new(cast(ObjectFilter::Any)))),
        Some(Restriction::non_spell_costs())
    );
}

#[test]
fn a_mana_value_bound_needs_the_same_spells_with_x() {
    let either =
        |bound: ObjectFilter, variable: ObjectFilter| ObjectFilter::AnyOf(vec![bound, variable]);
    let of_creatures = |filter: ObjectFilter| ObjectFilter::AllOf(vec![creature(), filter]);
    let expected = [
        of_creatures_term(0),
        term(0, Quality::Fact(Fact::ManaValueAtLeast(4))),
        of_creatures_term(1),
        term(1, Quality::Fact(Fact::VariableCost)),
    ];
    for filter in [
        either(
            of_creatures(at_least(4)),
            of_creatures(state(ObjectState::HasX)),
        ),
        of_creatures(either(at_least(4), state(ObjectState::HasX))),
    ] {
        assert_eq!(terms(&cast(filter)), expected);
    }
    // The payment tests the bound after the choice of X.
    assert!(spend_restriction(&cast(at_least(4))).is_some());
    for refused in [
        either(
            mana_value(Comparison::LessOrEqual, 3),
            state(ObjectState::HasX),
        ),
        either(at_least(0), state(ObjectState::HasX)),
    ] {
        assert_eq!(spend_restriction(&cast(refused)), None);
    }
}

#[test]
fn facts_that_say_nothing_of_a_source_and_unread_facts_refuse() {
    let activate = |sources| ManaUse::ActivateAbility {
        sources,
        permanents_only: true,
    };
    for refused in [
        activate(state(ObjectState::HasX)),
        activate(state(ObjectState::Commander)),
        activate(state(ObjectState::NoAbilities)),
        ManaUse::Persists(ir::Duration::EndOfCombat),
    ] {
        assert_eq!(spend_restriction(&refused), None, "{refused:?}");
    }
    // Payment records the elected kicker and the {X} of the cost (rule
    // 601.2b comes before 601.2g).
    for recorded in [
        cast(state(ObjectState::Kicked)),
        cast(ObjectFilter::AnyOf(vec![
            ObjectFilter::CardType(CardType::Instant),
            state(ObjectState::Kicked),
        ])),
        ManaUse::Purpose(ir::ManaPurpose::XCost),
    ] {
        assert!(spend_restriction(&recorded).is_some(), "{recorded:?}");
    }
    // The chosen type describes a source as well as a spell.
    assert_eq!(
        terms(&ManaUse::Either(vec![
            cast(chosen()),
            ManaUse::ActivateAbility {
                sources: chosen(),
                permanents_only: false,
            },
        ])),
        [Term {
            payments: ManaPayments::CAST | ManaPayments::ACTIVATE,
            ..term(0, Quality::Fact(Fact::ChosenCreatureType))
        }]
    );
    // A subtype keeps its own quality beside the facts.
    assert_eq!(
        terms(&cast(ObjectFilter::Subtype(SubType::Dragon))),
        [term(0, Quality::Subtype("Dragon"))]
    );
}

fn add(mut scope: Scope, mut lowering: Lowering, restriction: ManaUse) -> Option<Restriction> {
    lower_operation(
        &mut lowering,
        &mut scope,
        &ir::Operation::AddMana {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            mana: ir::ManaProduction::Amount {
                color: ir::ManaColor::Colorless,
                amount: Expr::Constant(3),
            },
            restriction: Some(restriction),
        },
    )
    .ok()
    .and(scope.mana_restriction)
}

fn frame(resolution: Resolution, owns_program: bool) -> Scope {
    Scope {
        resolution,
        owns_program,
        ..Scope::default()
    }
}

#[test]
fn a_resolving_ability_restricts_only_from_its_own_program() {
    let spells = || cast(ObjectFilter::Any);
    for resolution in [Resolution::Spell, Resolution::Triggered] {
        assert_eq!(
            add(frame(resolution, true), Lowering::default(), spells()),
            Some(Restriction::cast_any())
        );
        // A scheduled or nested body has no definition of its own to carry it.
        assert_eq!(
            add(frame(resolution, false), Lowering::default(), spells()),
            None
        );
    }
    let mut mana_trigger = frame(Resolution::Triggered, true);
    mana_trigger.event_player = EventPlayer::ManaActivator {
        own: true,
        chosen_color: false,
    };
    assert_eq!(add(mana_trigger, Lowering::default(), spells()), None);
}

#[test]
fn the_chosen_type_needs_the_sources_own_entry_choice() {
    let restriction = || cast(chosen());
    let lower = |entry| {
        let mut lowering = Lowering::default();
        lowering.entry_value = entry;
        add(frame(Resolution::Activated, true), lowering, restriction())
    };
    assert_eq!(lower(None), None);
    assert_eq!(
        lower(Some(EntryChoice::Single(EntryValueKind::Color))),
        None
    );
    assert!(lower(Some(EntryChoice::Single(EntryValueKind::CreatureType))).is_some());
}

/// The restrictions that the one restricted ability of a printed text carries,
/// in its activation and in its resolution.
fn compiled(type_line: &str, text: &str) -> (Vec<Restriction>, Vec<Restriction>) {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f106",
        "name": "Mana Probe",
        "layout": "normal",
        "mana_cost": if type_line == "Land" { "" } else { "{3}" },
        "type_line": type_line,
        "oracle_text": text,
        "power": type_line.starts_with("Creature").then_some("2"),
        "toughness": type_line.starts_with("Creature").then_some("2"),
        "loyalty": type_line.contains("Planeswalker").then_some("3"),
        "keywords": [],
    }))
    .expect("card source");
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(&source, &ruleset)
        .unwrap_or_else(|refused| panic!("{text}: {refused:?}"));
    card.abilities
        .iter()
        .map(|ability| {
            (
                ability
                    .spec
                    .activation
                    .as_ref()
                    .map(|activation| activation.mana_spend_restrictions.clone())
                    .unwrap_or_default(),
                ability.spec.resolution_mana_spend_restrictions.clone(),
            )
        })
        .find(|(activation, resolution)| !activation.is_empty() || !resolution.is_empty())
        .unwrap_or_else(|| panic!("{text}: no restricted ability"))
}

#[test]
fn printed_texts_put_the_restriction_on_the_ability_that_adds_the_mana() {
    let predicate = |expected: &[Term]| {
        let mut spec = ManaSpendPredicateSpec {
            terms: [None; crate::MAXIMUM_MANA_SPEND_RESTRICTIONS],
            riders: [None; crate::MAXIMUM_MANA_SPEND_RIDERS],
        };
        for (slot, term) in spec.terms.iter_mut().zip(expected) {
            *slot = Some(*term);
        }
        vec![Restriction::Predicate(spec)]
    };
    let noncreature = predicate(&[Term {
        negated: true,
        ..of_creatures_term(0)
    }]);
    // A mana ability, then a loyalty ability, which is not one (605.1a).
    for (type_line, text) in [
        (
            "Artifact",
            "{T}: Add {U}. Spend this mana only to cast a noncreature spell.",
        ),
        (
            "Legendary Planeswalker — Jace",
            "+1: Add {U}. Spend this mana only to cast a noncreature spell.",
        ),
    ] {
        assert_eq!(compiled(type_line, text).0, noncreature, "{text}");
    }
    // The loyalty ability adds its mana as it resolves.
    assert_eq!(
        compiled(
            "Legendary Planeswalker — Jace",
            "+1: Add {U}. Spend this mana only to cast a noncreature spell."
        )
        .1,
        noncreature
    );
    // A triggered ability, inside and outside "you may".
    for text in [
        "At the beginning of your upkeep, you may add {C}{C}. This mana can't be spent to cast spells.",
        "At the beginning of your upkeep, add {C}{C}. This mana can't be spent to cast spells.",
    ] {
        assert_eq!(
            compiled("Artifact", text).1,
            [Restriction::non_spell_costs()],
            "{text}"
        );
    }
    assert_eq!(
        compiled(
            "Sorcery",
            "Add {R}{R}{R}. Spend this mana only to cast creature spells."
        )
        .1,
        [Restriction::cast_card_type(CREATURE)]
    );
    assert_eq!(
        compiled(
            "Artifact",
            "{T}, Sacrifice this artifact: Add three mana of any one color. Spend this mana only to cast your commander."
        )
        .0,
        predicate(&[term(0, Quality::Fact(Fact::Commander))])
    );
    assert_eq!(
        compiled(
            "Land",
            "As this land enters, choose a creature type.\n{T}: Add one mana of any color. Spend this mana only to cast a creature spell of the chosen type."
        )
        .0,
        predicate(&[
            of_creatures_term(0),
            term(0, Quality::Fact(Fact::ChosenCreatureType)),
        ])
    );
    assert_eq!(
        compiled(
            "Creature — Human",
            "{T}: Add {G}{U}. Spend this mana only to cast spells with mana value 5 or greater or spells with {X} in their mana costs."
        )
        .0,
        predicate(&[
            term(0, Quality::Fact(Fact::ManaValueAtLeast(5))),
            term(1, Quality::Fact(Fact::VariableCost)),
        ])
    );
}
