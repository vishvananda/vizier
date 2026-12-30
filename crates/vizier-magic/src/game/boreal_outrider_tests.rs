//! A cast's spent snow mana must match a color of that creature spell.
use super::test_support::{Driver, node_fixture_pack, object_in, pay_with_floating};
use crate::state::{CastMethod, ManaKind, ObjectRole, ZoneKind};
use crate::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_content_magic::{ManaColor, PermanentType};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const OUTRIDER: &str = "19ef24b7-25f5-4ae2-b892-3e15ed62d299";
const CREATURE: &str = "00000000-0000-4000-8000-00000000cd01";
const SNOW_FOREST: &str = "00000000-0000-4000-8000-00000000cd02";
const FOREST: &str = "00000000-0000-4000-8000-00000000cd03";
const SNOW_MOUNTAIN: &str = "00000000-0000-4000-8000-00000000cd04";
const MOUNTAIN: &str = "00000000-0000-4000-8000-00000000cd05";
const SNOW_COLORLESS: &str = "00000000-0000-4000-8000-00000000cd06";

const CARDS: &str = concat!(
    r#"{"oracle_id":"19ef24b7-25f5-4ae2-b892-3e15ed62d299","name":"Boreal Outrider","layout":"normal","mana_cost":"{2}{G}","type_line":"Snow Creature — Elf Warrior","power":"3","toughness":"2","oracle_text":"Whenever you cast a creature spell, if {S} of any of that spell's colors was spent to cast it, that creature enters with an additional +1/+1 counter on it. ({S} is mana from a snow source.)"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000cd01","name":"Green Creature Witness","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000cd02","name":"Snow-Covered Forest","layout":"normal","type_line":"Basic Snow Land — Forest","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000cd03","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000cd04","name":"Snow-Covered Mountain","layout":"normal","type_line":"Basic Snow Land — Mountain","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000cd05","name":"Mountain","layout":"normal","type_line":"Basic Land — Mountain","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000cd06","name":"Snow Colorless Source","layout":"normal","type_line":"Snow Land","oracle_text":"{T}: Add {C}."}"#,
);

fn cast_with_sources(outriders: usize, green_land: &str, other_land: &str, expected: usize) {
    let pack = node_fixture_pack(CARDS);
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        place(CREATURE, A, ZoneKind::Hand),
        place(green_land, A, ZoneKind::Battlefield),
        place(other_land, A, ZoneKind::Battlefield),
        place(FOREST, A, ZoneKind::Library),
        place(FOREST, B, ZoneKind::Library),
    ];
    cards.extend((0..outriders).map(|_| place(OUTRIDER, A, ZoneKind::Battlefield)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([137; 16]),
        [137; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);

    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let outrider_id = engine.card_pack().id_for_oracle(OUTRIDER).unwrap();
    let sources: Vec<_> = engine
        .objects_in(battlefield)
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == Some(outrider_id))
        .collect();
    assert_eq!(sources.len(), outriders);
    if outriders == 2 {
        assert_ne!(sources[0], sources[1]);
    }

    // Float exactly the two named lands, so the only complete payment spends
    // both. The other mana pays the generic part of {1}{G}.
    for (land_id, kind, snow) in [
        (green_land, ManaKind::Green, green_land == SNOW_FOREST),
        (
            other_land,
            if other_land == SNOW_COLORLESS {
                ManaKind::Colorless
            } else {
                ManaKind::Red
            },
            other_land == SNOW_MOUNTAIN || other_land == SNOW_COLORLESS,
        ),
    ] {
        let land = object_in(&engine, None, ZoneKind::Battlefield, land_id);
        let activation = engine
            .available_mana_abilities(A)
            .into_iter()
            .find(|activation| activation.source == land)
            .expect("named land can produce mana");
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ActivateManaAbility { activation },
        );
        let mana = engine.player(A).unwrap().mana.last().unwrap();
        assert_eq!(mana.kind, kind);
        assert_eq!(mana.snow, snow);
    }
    let spell = object_in(&engine, Some(A), ZoneKind::Hand, CREATURE);
    let outcome = driver.submit(
        &mut engine,
        A,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let outcome = pay_with_floating(&mut engine, outcome, |engine, choice| {
        driver.submit(engine, A, choice, String::new())
    });
    let committed = matches!(outcome, MagicOutcome::Committed(_));
    assert!(
        committed || engine.pending_trigger_order_decision().is_some(),
        "cast: {outcome:?}"
    );
    if committed {
        driver.next_command += 1;
    }
    if let Some(order) = engine.pending_trigger_order_decision() {
        assert_eq!(order.candidates.len(), expected);
        let command = order
            .choose(order.candidates.clone())
            .expect("order both triggers");
        driver.commit(&mut engine, order.player, command);
    }
    assert!(engine.player(A).unwrap().mana.is_empty());
    let stack = engine.location(ZoneKind::Stack, None);
    assert_eq!(engine.objects_in(stack).len(), 1 + expected);
    let cast_spell = object_in(&engine, None, ZoneKind::Stack, CREATURE);
    let characteristics = engine.current_characteristics_shared(cast_spell).unwrap();
    let creature_type = engine
        .card_pack()
        .permanent_type_id(PermanentType::Creature)
        .unwrap();
    assert!(
        characteristics
            .type_line
            .card_types
            .contains(&creature_type)
    );
    let colors = characteristics.colors;
    assert!(colors.contains(ManaColor::Green));
    assert!(!colors.contains(ManaColor::Red));
    assert!(!colors.contains(ManaColor::Blue));
    assert!(!colors.contains(ManaColor::White));
    assert!(!colors.contains(ManaColor::Black));
    let object = engine.state.active_object(cast_spell).unwrap();
    let ObjectRole::Spell(cast) = &object.role else {
        panic!("the creature on the stack must be a spell");
    };
    assert_ne!(cast.cast_via, CastMethod::Copy);
    let payments = &cast.payment.payments;
    assert_eq!(payments.iter().map(|p| p.amount.get()).sum::<i64>(), 2);
    let paid = |kind, snow| {
        payments
            .iter()
            .any(|p| p.kind == kind && p.snow == snow && p.amount.get() == 1)
    };
    assert!(paid(ManaKind::Green, green_land == SNOW_FOREST));
    let other_kind = if other_land == SNOW_COLORLESS {
        ManaKind::Colorless
    } else {
        ManaKind::Red
    };
    assert!(paid(
        other_kind,
        other_land == SNOW_MOUNTAIN || other_land == SNOW_COLORLESS
    ));
    for remaining in (0..expected).rev() {
        driver.resolve(&mut engine);
        assert_eq!(engine.objects_in(stack).len(), 1 + remaining);
    }
    driver.resolve(&mut engine);
    let entrant = object_in(&engine, None, ZoneKind::Battlefield, CREATURE);
    let counters = &engine.state.active_object(entrant).unwrap().counters;
    let count = counters
        .get(&super::PLUS_ONE_PLUS_ONE_COUNTER)
        .map_or(0, |n| n.get());
    assert_eq!(count, i64::try_from(expected).unwrap());
}

#[test]
fn matching_snow_color_adds_an_entry_counter() {
    cast_with_sources(1, SNOW_FOREST, MOUNTAIN, 1);
}

#[test]
fn snow_mana_of_a_different_color_does_not_trigger() {
    cast_with_sources(1, FOREST, SNOW_MOUNTAIN, 0);
}

#[test]
fn matching_color_without_snow_does_not_trigger() {
    cast_with_sources(1, FOREST, MOUNTAIN, 0);
}

#[test]
fn two_independent_sources_each_add_a_counter() {
    cast_with_sources(2, SNOW_FOREST, MOUNTAIN, 2);
}

#[test]
fn two_sources_still_require_a_matching_snow_color() {
    cast_with_sources(2, FOREST, SNOW_MOUNTAIN, 0);
}

#[test]
fn colorless_snow_mana_does_not_match_a_green_spell() {
    cast_with_sources(1, FOREST, SNOW_COLORLESS, 0);
}

#[test]
fn colorless_snow_does_not_prevent_matching_green_snow() {
    cast_with_sources(1, SNOW_FOREST, SNOW_COLORLESS, 1);
}
