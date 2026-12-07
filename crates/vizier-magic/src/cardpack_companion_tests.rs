use super::*;

fn pack() -> &'static CardPack {
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    PACK.get_or_init(|| {
        CardPack::from_json_lines(include_str!(
            "../../../fixtures/cards/companion-deck-subjects.jsonl"
        ))
        .expect("generic starting-deck definitions")
    })
}

fn satisfies(condition: CompanionCondition, names: &[&str]) -> bool {
    let pack = pack();
    let cards = names
        .iter()
        .map(|name| pack.id_for_name(name).unwrap())
        .collect::<Vec<_>>();
    pack.companion_deck_satisfies(&condition, &cards, 0)
        .unwrap()
}

pub(crate) fn mana_symbols_are_compared_per_card_and_without_flattening() {
    let condition = CompanionCondition::NoRepeatedManaSymbol;
    assert!(satisfies(
        condition,
        &["Distinct Symbols", "Distinct Symbols"]
    ));
    assert!(satisfies(condition, &["Plain Three", "Generic Island"]));
    for name in ["Repeated Color", "Repeated Variable", "Repeated Hybrid"] {
        assert!(!satisfies(condition, &[name]), "{name}");
    }
}

pub(crate) fn split_costs_combine_but_modal_back_faces_do_not_contribute() {
    let split = "Generic Left // Generic Right";
    assert!(!satisfies(
        CompanionCondition::NoRepeatedManaSymbol,
        &[split]
    ));
    assert!(satisfies(
        CompanionCondition::OddNonlandManaValues,
        &[split]
    ));
    assert!(!satisfies(CompanionCondition::EvenManaValues, &[split]));
    assert!(satisfies(
        CompanionCondition::NoRepeatedManaSymbol,
        &["Generic Front // Generic Back"]
    ));
    assert!(satisfies(
        CompanionCondition::EvenManaValues,
        &["Generic Front // Generic Back"]
    ));
}

pub(crate) fn nonland_mana_value_conditions_include_zero_and_ignore_lands() {
    use CompanionCondition::{EvenManaValues, MinimumNonlandManaValue, OddNonlandManaValues};
    assert!(satisfies(
        EvenManaValues,
        &["Plain Zero", "Plain Two", "Plain Land"]
    ));
    assert!(!satisfies(EvenManaValues, &["Plain Three"]));
    assert!(satisfies(
        OddNonlandManaValues,
        &["Plain Three", "Plain Land"]
    ));
    assert!(!satisfies(OddNonlandManaValues, &["Plain Zero"]));
    assert!(satisfies(
        MinimumNonlandManaValue(3),
        &["Plain Three", "Plain Land"]
    ));
    assert!(!satisfies(MinimumNonlandManaValue(3), &["Plain Two"]));
}

pub(crate) fn maximum_permanent_mana_value_does_not_restrict_instants() {
    let condition = CompanionCondition::MaximumPermanentManaValue(2);
    assert!(satisfies(
        condition,
        &["Plain Two", "Expensive Instant", "Plain Land"]
    ));
    assert!(!satisfies(condition, &["Plain Three"]));
}

pub(crate) fn creature_subtype_condition_includes_changeling_and_ignores_noncreatures() {
    let condition = CompanionCondition::CreatureSubtypes;
    assert!(satisfies(
        condition,
        &[
            "Plain Three",
            "Generic Changeling",
            "Plain Land",
            "Plain Zero"
        ]
    ));
    assert!(!satisfies(condition, &["Plain Two"]));
}

pub(crate) fn distinct_names_counts_copies_and_exempts_lands() {
    let condition = CompanionCondition::DistinctNonlandNames;
    assert!(satisfies(
        condition,
        &["Plain Two", "Plain Three", "Plain Land", "Plain Land"]
    ));
    assert!(!satisfies(condition, &["Plain Two", "Plain Two"]));
}

pub(crate) fn common_card_type_is_one_intersection_across_the_whole_nonland_deck() {
    let condition = CompanionCondition::CommonNonlandCardType;
    assert!(satisfies(
        condition,
        &[
            "Plain Zero",
            "Activated Creature",
            "Even Artifact",
            "Plain Land"
        ]
    ));
    // Pairwise overlap through the artifact creature is insufficient.
    assert!(!satisfies(
        condition,
        &["Plain Two", "Activated Creature", "Even Artifact"]
    ));
    assert!(satisfies(condition, &["Plain Land", "Plain Land"]));
}

pub(crate) fn activated_ability_condition_includes_intrinsic_land_mana_and_ignores_instants() {
    let condition = CompanionCondition::PermanentsHaveActivatedAbilities;
    assert!(satisfies(
        condition,
        &[
            "Activated Artifact",
            "Activated Creature",
            "Generic Island",
            "Odd Instant"
        ]
    ));
    for name in ["Plain Zero", "Plain Two", "Plain Land"] {
        assert!(!satisfies(condition, &[name]), "{name}");
    }
}

pub(crate) fn additional_deck_cards_uses_the_formats_minimum_and_checks_overflow() {
    let card = pack().id_for_name("Plain Land").unwrap();
    let condition = CompanionCondition::AdditionalStartingCards(20);
    for minimum in [40, 60] {
        assert!(
            pack()
                .companion_deck_satisfies(&condition, &vec![card; minimum + 20], minimum)
                .unwrap()
        );
        assert!(
            !pack()
                .companion_deck_satisfies(&condition, &vec![card; minimum + 19], minimum)
                .unwrap()
        );
    }
    assert_eq!(
        pack().companion_deck_satisfies(&condition, &[], usize::MAX),
        Err(CompanionDeckError::DeckSizeOverflow)
    );
}

pub(crate) fn unknown_definitions_are_errors_even_for_a_size_only_condition() {
    let unknown = CardDefId::from_index(u32::MAX);
    assert_eq!(
        pack().companion_deck_satisfies(
            &CompanionCondition::AdditionalStartingCards(0),
            &[unknown],
            0
        ),
        Err(CompanionDeckError::InvalidDefinition(unknown))
    );
}
