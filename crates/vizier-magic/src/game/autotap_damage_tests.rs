use super::super::in_flight::InFlightSubject;
use super::*;
use crate::state::{Color, ManaRequirement, StackChoices};

#[path = "analysis/recipient_payment_tests.rs"]
mod recipient_payment_tests;

fn engine(board: &[&str], hand: &[&str]) -> MagicEngine {
    let cards = concat!(
        include_str!("../../../../fixtures/cards/autotap-opportunities.jsonl"),
        "\n",
        include_str!("../../../../fixtures/cards/autotap-damage.jsonl"),
    );
    let pack = CardPack::from_json_lines(cards).expect("damage cards");
    let deck = board
        .iter()
        .chain(hand)
        .map(|name| pack.id_for_name(name).unwrap())
        .collect::<Vec<_>>();
    let island = pack.id_for_name("Island").unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"autotap-damage01"),
        [31; 32],
        pack,
        [
            (PlayerId(1), deck.clone()),
            (PlayerId(2), vec![island; deck.len()]),
        ],
        deck.len(),
    )
    .unwrap();
    for name in board.iter().filter(|name| **name != "Psychic Venom") {
        let object = named(&engine, ZoneKind::Hand, name)[0];
        super::instance_isolation::move_card(&mut engine, object, ZoneKind::Battlefield);
    }
    engine
}

fn named(engine: &MagicEngine, zone: ZoneKind, name: &str) -> Vec<ObjectId> {
    let definition = engine.pack.id_for_name(name).unwrap();
    let mut objects = engine
        .objects_in(engine.location(zone, (zone == ZoneKind::Hand).then_some(PlayerId(1))))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == Some(definition))
        .collect::<Vec<_>>();
    objects.sort_unstable();
    objects
}

fn attach(engine: &mut MagicEngine, aura: ObjectId, land: ObjectId) {
    let game = engine.state.active_game_id();
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    let command = 200 + engine.state.revision.0;
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(engine, PlayerId(1), command),
        MagicCommand::CastSpell { object: aura },
    ) else {
        panic!("Aura target")
    };
    committed(&engine.submit(
        meta(engine, PlayerId(1), command),
        targets.choose_single(Target::Object(land)).unwrap(),
    ));
    committed(&engine.submit(
        meta(engine, PlayerId(1), command + 1),
        MagicCommand::PassPriority,
    ));
    committed(&engine.submit(
        meta(engine, PlayerId(2), command + 2),
        MagicCommand::PassPriority,
    ));
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = false;
}

fn plan(
    engine: &MagicEngine,
    spell: &str,
    selected: &[ManaAbilityActivation],
) -> Vec<ManaAbilityActivation> {
    let subject = InFlightSubject::Cast(named(engine, ZoneKind::Hand, spell)[0]);
    let requirements = engine
        .requirements_for_subject(subject, &StackChoices::default())
        .unwrap();
    engine
        .auto_pay_plan_for_subject_with_selected(PlayerId(1), subject, &requirements, selected)
        .expect("automatic payment")
}

#[test]
fn autotap_avoids_venom_on_an_otherwise_equivalent_land() {
    let mut engine = engine(&["Island", "Island", "Psychic Venom"], &["Small Artifact"]);
    let lands = named(&engine, ZoneKind::Battlefield, "Island");
    let aura = named(&engine, ZoneKind::Hand, "Psychic Venom")[0];
    attach(&mut engine, aura, lands[0]);
    let before = engine.state.clone();
    for _ in 0..3 {
        assert_eq!(plan(&engine, "Small Artifact", &[])[0].source, lands[1]);
    }
    assert_eq!(
        engine.state, before,
        "suggestions must not tap, deal damage, or create triggers"
    );
}

#[test]
fn autotap_avoids_damage_before_preserving_blue_spells_and_abilities() {
    let mut engine = engine(
        &["Plains", "Island", "Blue Device", "Psychic Venom"],
        &["Small Artifact", "Reconstruction"],
    );
    let plains = named(&engine, ZoneKind::Battlefield, "Plains")[0];
    let aura = named(&engine, ZoneKind::Hand, "Psychic Venom")[0];
    attach(&mut engine, aura, plains);
    assert_eq!(
        plan(&engine, "Small Artifact", &[])[0].source,
        named(&engine, ZoneKind::Battlefield, "Island")[0]
    );
}

#[test]
fn autotap_prefers_more_safe_sources_to_one_painful_source() {
    let engine = engine(
        &["Painful Spring", "Plains", "Island"],
        &["Two Mana Artifact"],
    );
    let payment = plan(&engine, "Two Mana Artifact", &[]);
    assert_eq!(payment.len(), 2);
    let painful = named(&engine, ZoneKind::Battlefield, "Painful Spring")[0];
    assert!(
        !payment
            .iter()
            .any(|activation| activation.source == painful)
    );
}

#[test]
fn autotap_minimizes_combined_damage_even_when_every_payment_hurts() {
    let mut engine = engine(
        &[
            "Painful Spring",
            "City of Brass",
            "City of Brass",
            "Psychic Venom",
        ],
        &["Two Mana Artifact"],
    );
    let spring = named(&engine, ZoneKind::Battlefield, "Painful Spring")[0];
    let aura = named(&engine, ZoneKind::Hand, "Psychic Venom")[0];
    attach(&mut engine, aura, spring);
    // One Spring would deal three; two Cities deal two.
    let payment = plan(&engine, "Two Mana Artifact", &[]);
    assert_eq!(payment.len(), 2);
    assert!(payment.iter().all(|activation| activation.source != spring));
}

#[test]
fn autotap_preserves_life_at_the_lethal_boundary_and_keeps_required_colors() {
    let mut engine = engine(
        &["City of Brass", "Plains", "Psychic Venom"],
        &["Small Artifact", "Reconstruction"],
    );
    let plains = named(&engine, ZoneKind::Battlefield, "Plains")[0];
    let city = named(&engine, ZoneKind::Battlefield, "City of Brass")[0];
    let aura = named(&engine, ZoneKind::Hand, "Psychic Venom")[0];
    attach(&mut engine, aura, plains);
    let game = engine.state.active_game_id();
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .life = 2_i64.into();
    // Venom would be lethal; City leaves one life.
    assert_eq!(plan(&engine, "Small Artifact", &[])[0].source, city);
    let blue = plan(&engine, "Reconstruction", &[]);
    assert_eq!(blue.len(), 1);
    assert_eq!(blue[0].source, city);
    assert_eq!(blue[0].mana_kind, Some(ManaKind::Blue.into()));
}

#[test]
fn autotap_counts_multiple_venoms_and_honors_manual_damaging_sources() {
    let mut engine = engine(
        &[
            "Island",
            "Island",
            "Psychic Venom",
            "Psychic Venom",
            "Psychic Venom",
        ],
        &["Small Artifact"],
    );
    let islands = named(&engine, ZoneKind::Battlefield, "Island");
    let auras = named(&engine, ZoneKind::Hand, "Psychic Venom");
    for (aura, land) in [
        (auras[0], islands[0]),
        (auras[1], islands[0]),
        (auras[2], islands[1]),
    ] {
        attach(&mut engine, aura, land);
    }
    assert_eq!(plan(&engine, "Small Artifact", &[])[0].source, islands[1]);
    let manual = engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|activation| activation.source == islands[0])
        .unwrap();
    assert_eq!(plan(&engine, "Small Artifact", &[manual]), vec![manual]);
}

#[test]
fn autotap_commits_safe_payment_without_spurious_damage_triggers() {
    let mut engine = engine(&["City of Brass", "Safe Spring"], &["Small Artifact"]);
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let object = named(&engine, ZoneKind::Hand, "Small Artifact")[0];
    let safe = named(&engine, ZoneKind::Battlefield, "Safe Spring")[0];
    let city = named(&engine, ZoneKind::Battlefield, "City of Brass")[0];
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, PlayerId(1), 100),
        MagicCommand::CastSpell { object },
    ) else {
        panic!("payment decision")
    };
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 100),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    assert!(
        matches!(&engine.state.objects().get(safe).unwrap().role, ObjectRole::Permanent(permanent) if permanent.tapped)
    );
    assert!(
        matches!(&engine.state.objects().get(city).unwrap().role, ObjectRole::Permanent(permanent) if !permanent.tapped)
    );
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "only the spell, no City trigger"
    );
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 20);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[cfg(feature = "performance-harness")]
#[test]
fn autotap_damage_grouped_and_exhaustive_search_agree() {
    let mut engine = engine(
        &[
            "Island",
            "Island",
            "Island",
            "Plains",
            "Plains",
            "Psychic Venom",
            "Painful Spring",
        ],
        &["Two Mana Artifact", "Reconstruction"],
    );
    let islands = named(&engine, ZoneKind::Battlefield, "Island");
    let aura = named(&engine, ZoneKind::Hand, "Psychic Venom")[0];
    attach(&mut engine, aura, islands[0]);
    let object = named(&engine, ZoneKind::Hand, "Two Mana Artifact")[0];
    let requirements = engine
        .requirements_for_subject(InFlightSubject::Cast(object), &StackChoices::default())
        .unwrap();
    let fast = plan(&engine, "Two Mana Artifact", &[]);
    assert_eq!(
        fast,
        engine
            .profiling_exhaustive_auto_pay_plan(PlayerId(1), object, &requirements, &[])
            .unwrap()
    );
}

#[test]
fn autotap_damage_keeps_large_equivalent_boards_bounded() {
    let mut board = vec!["Island"; 32];
    board.push("Psychic Venom");
    let mut engine = engine(&board, &["Dancing Scimitar"]);
    let islands = named(&engine, ZoneKind::Battlefield, "Island");
    let aura = named(&engine, ZoneKind::Hand, "Psychic Venom")[0];
    attach(&mut engine, aura, islands[0]);
    crate::state::profile::begin_transition_counts();
    let payment = plan(&engine, "Dancing Scimitar", &[]);
    let counts = crate::state::profile::finish_transition_counts();
    assert_eq!(payment.len(), 4);
    assert!(
        !payment
            .iter()
            .any(|activation| activation.source == islands[0])
    );
    assert_eq!(counts.payment_limit_exhaustions, 0);
    assert!(counts.payment_nodes_visited < 4_096);
}

#[test]
fn floating_payment_remains_payable_above_the_unused_source_bound() {
    let mut engine = engine(&["Island"; 34], &["Small Artifact"]);
    let islands = named(&engine, ZoneKind::Battlefield, "Island");
    engine.initial_state = crate::game::share_state(engine.state.clone());
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 100),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: islands[0],
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
    let object = named(&engine, ZoneKind::Hand, "Small Artifact")[0];
    let subject = InFlightSubject::Cast(object);
    let requirements = engine
        .requirements_for_subject(subject, &StackChoices::default())
        .unwrap();
    assert!(engine.available_mana_abilities(PlayerId(1)).len() > 32);
    let before = engine.serialization_record();
    crate::state::profile::begin_transition_counts();
    assert!(engine.subject_has_plan(PlayerId(1), subject, &requirements));
    assert!(plan(&engine, "Small Artifact", &[]).is_empty());
    let manual = engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|activation| activation.source == islands[1])
        .unwrap();
    assert_eq!(plan(&engine, "Small Artifact", &[manual]), vec![manual]);
    let counts = crate::state::profile::finish_transition_counts();
    assert_eq!(counts.payment_searches, 0);
    assert_eq!(engine.serialization_record(), before);
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, PlayerId(1), 101),
        MagicCommand::CastSpell { object },
    ) else {
        panic!("floating payment must be offered and admitted");
    };
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 101),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    assert!(engine.player(PlayerId(1)).unwrap().mana.is_empty());
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 20);
    for source in &islands[1..] {
        assert!(matches!(
            &engine.state.active_object(*source).unwrap().role,
            ObjectRole::Permanent(permanent) if !permanent.tapped
        ));
    }
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn autotap_city_damage_does_not_invalidate_an_unavoidable_payment() {
    let mut engine = engine(&["City of Brass"], &["Small Artifact"]);
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let object = named(&engine, ZoneKind::Hand, "Small Artifact")[0];
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, PlayerId(1), 100),
        MagicCommand::CastSpell { object },
    ) else {
        panic!("payment decision")
    };
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 100),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    assert_eq!(
        engine.stack_objects().len(),
        2,
        "the City's damage trigger is above the spell"
    );
    committed(&engine.submit(meta(&engine, PlayerId(1), 101), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, PlayerId(2), 102), MagicCommand::PassPriority));
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 19);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn autotap_avoids_artifact_activation_damage_from_haunting_wind() {
    let engine = engine(
        &["Sol Ring", "Island", "Plains", "Haunting Wind"],
        &["Two Mana Artifact"],
    );
    let payment = plan(&engine, "Two Mana Artifact", &[]);
    let ring = named(&engine, ZoneKind::Battlefield, "Sol Ring")[0];
    assert_eq!(payment.len(), 2);
    assert!(!payment.iter().any(|activation| activation.source == ring));
}

/// Lands of one kind are interchangeable and, without an activation cost, so
/// are the colors that the cost does not ask for. The plain search then visits
/// multisets of options, not every sequence of colors.
#[test]
fn autotap_searches_multisets_of_twenty_any_color_lands() {
    let mut board = vec!["City of Brass"; 19];
    board.push("Safe Spring");
    let engine = engine(&board, &["Shivan Dragon"]);
    let subject = InFlightSubject::Cast(named(&engine, ZoneKind::Hand, "Shivan Dragon")[0]);
    let printed = engine
        .requirements_for_subject(subject, &StackChoices::default())
        .unwrap();
    let five_colors = [
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
    ]
    .map(|color| ManaRequirement::Colored(color, 1_i64.into()))
    .to_vec();
    let spring = named(&engine, ZoneKind::Battlefield, "Safe Spring")[0];
    for (requirements, lands, node_bound) in [(printed, 6, 2_000), (five_colors, 5, 12_000)] {
        crate::state::profile::begin_transition_counts();
        let payment = engine
            .auto_pay_plan_for_subject_with_selected(PlayerId(1), subject, &requirements, &[])
            .expect("automatic payment");
        let counts = crate::state::profile::finish_transition_counts();
        assert_eq!(payment.len(), lands);
        assert!(payment.iter().any(|activation| activation.source == spring));
        assert_eq!(counts.payment_limit_exhaustions, 0);
        assert!(
            counts.payment_nodes_visited < node_bound,
            "{}",
            counts.payment_nodes_visited
        );
        assert!(engine.subject_has_plan(PlayerId(1), subject, &requirements));
    }
}

/// A second Mountain adds nothing to a cost of five colors. The search leaves
/// a set of sources when the rest cannot make the colors that are missing.
#[test]
fn payment_search_leaves_a_set_of_sources_that_cannot_reach_the_cost() {
    let board = [["Mountain"; 4], ["Plains"; 4], ["City of Brass"; 4]].concat();
    let engine = engine(&board, &["Shivan Dragon"]);
    let subject = InFlightSubject::Cast(named(&engine, ZoneKind::Hand, "Shivan Dragon")[0]);
    let colors = |colors: &[Color]| {
        colors
            .iter()
            .map(|color| ManaRequirement::Colored(*color, 1_i64.into()))
            .collect::<Vec<_>>()
    };
    let five = colors(&[
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
    ]);
    // Four Cities make blue, and nothing else on the board does.
    let five_blue = colors(&[Color::Blue; 5]);
    for (requirements, payable, node_bound) in [(five, true, 50), (five_blue, false, 1_500)] {
        crate::state::profile::begin_transition_counts();
        let found = engine.subject_has_plan(PlayerId(1), subject, &requirements);
        let counts = crate::state::profile::finish_transition_counts();
        assert_eq!(found, payable);
        assert_eq!(counts.payment_limit_exhaustions, 0);
        assert!(
            counts.payment_nodes_visited < node_bound,
            "{}",
            counts.payment_nodes_visited
        );
    }
}
