use crate::game::test_support::{BEARS, CARDS, Driver, FOREST, oracle_fixture_pack};
use crate::game::{MagicCommand, MagicEngine, MagicOutcome};
use crate::state::{CardObservation, MagicEventKind, ZoneKind};
use crate::{CardPack, ManaAbilityActivation, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const IMPULSE: &str = "5bf49f39-b3d5-4148-8dc2-b5b5011769d2";
const COMMUNE: &str = "68f8ed23-024e-414f-bbb2-ab73fbe21b69";

/// Portable cases already cover the resolution and independently rebuilt choice.
/// Event recipients and entropy are observable here at the authority boundary.
#[test]
fn only_the_chosen_card_is_revealed_and_only_a_multiple_card_remainder_uses_entropy() {
    let pack = printed_pack(COMMUNE);
    for (count, accept) in [
        (0, false),
        (1, false),
        (1, true),
        (2, true),
        (3, true),
        (3, false),
    ] {
        let a = PlayerId(1);
        let b = PlayerId(2);
        let (mut engine, mut driver) = cast(&pack, COMMUNE, count);
        let region = engine.location(ZoneKind::Library, Some(a));
        let inspected = engine.objects_in(region).to_vec();
        let before = engine.state.rng;
        let resolution = driver.pass_holder(&mut engine);
        let revealed = if count == 0 {
            assert!(matches!(resolution, MagicOutcome::Committed(_)));
            None
        } else {
            let MagicOutcome::SuspendedObjectChoice(choice) = resolution else {
                panic!("private inspection: {resolution:?}");
            };
            assert_eq!(choice.candidates.len(), 1);
            assert_eq!(engine.visible_region_objects(region.region, a), inspected);
            assert!(engine.visible_region_objects(region.region, b).is_empty());
            assert!(engine.project(b).object_choice.is_none());
            let candidate = choice.candidates[0];
            let command = if accept {
                choice.choose(candidate).expect("eligible inspected card")
            } else {
                choice.cancel()
            };
            driver.commit(&mut engine, a, command);
            accept.then_some(candidate)
        };

        let events = &engine.batches().last().expect("resolution batch").events;
        let mut seen_publicly = Vec::new();
        let mut looked = Vec::new();
        let mut disclosed = Vec::new();
        let mut random = None;
        for (index, event) in events.iter().enumerate() {
            match &event.kind {
                MagicEventKind::ObjectKnowledgeGranted {
                    viewer,
                    grants,
                    observation,
                    ..
                } => {
                    if *viewer == b {
                        seen_publicly.extend(grants.iter().map(|grant| grant.object));
                        if let Some(card) = revealed {
                            assert!(events[index + 1..].iter().any(|later| {
                                matches!(&later.kind, MagicEventKind::ZoneChanged(changes)
                                    if changes.transitions.iter().any(|change| change.old_object == card))
                            }));
                        }
                    }
                    if *viewer == a && *observation == Some(CardObservation::Looked) {
                        looked.extend(grants.iter().map(|grant| grant.object));
                    }
                    if *viewer == a && *observation == Some(CardObservation::Revealed) {
                        disclosed.extend(grants.iter().map(|grant| grant.object));
                    }
                }
                MagicEventKind::RegionRandomSelection(selection) => random = Some(selection),
                _ => {}
            }
        }
        assert_eq!(seen_publicly, revealed.as_slice());
        assert_eq!(disclosed, revealed.as_slice());
        assert!(looked.iter().copied().eq(inspected.iter().rev().copied()));
        let remainder = count - usize::from(accept);
        assert_eq!(random.is_some(), remainder > 1);
        assert_eq!(engine.state.rng == before, remainder <= 1);
        if let Some(random) = random {
            let remainder = inspected
                .iter()
                .copied()
                .filter(|card| Some(*card) != revealed);
            assert!(random.candidates.iter().copied().eq(remainder));
        }
    }
}

#[test]
fn selected_bottom_order_stays_private_after_acceptance_and_decline() {
    let pack = printed_pack(IMPULSE);
    let a = PlayerId(1);
    let b = PlayerId(2);
    for accept in [false, true] {
        let (mut engine, mut driver) = cast(&pack, IMPULSE, 4);
        let library = engine.location(ZoneKind::Library, Some(a));
        let original = engine.objects_in(library).to_vec();
        let before = engine.state.rng;
        let MagicOutcome::SuspendedObjectChoice(choice) = driver.pass_holder(&mut engine) else {
            panic!("optional printed reveal");
        };
        let card = choice.candidates[0];
        if accept {
            driver.commit(&mut engine, a, choice.choose(card).expect("eligible card"));
        } else {
            assert!(matches!(
                driver.submit(&mut engine, a, choice.cancel(), String::new()),
                MagicOutcome::SuspendedObjectChoice(_)
            ));
        }
        let offered = engine
            .pending_object_choice_decision()
            .expect("ordering the remainder");
        let window = &original[1..];
        assert!(
            offered.candidates.iter().copied().eq(window
                .iter()
                .rev()
                .copied()
                .filter(|candidate| !accept || *candidate != card))
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(a)))
                .len(),
            usize::from(accept)
        );
        assert_opponent_cannot_inspect(&engine, b, library.region);
        // The committed move retains the original command through the order.
        driver.next_command = engine.pending_command_id().expect("resolution command").0;
        driver.checkpoint(&engine);
        for (index, &candidate) in offered
            .candidates
            .iter()
            .enumerate()
            .take(offered.candidates.len() - 1)
        {
            let pending = engine
                .pending_object_choice_decision()
                .expect("private order");
            let command = pending.choose(candidate).expect("remaining card");
            if index + 2 == offered.candidates.len() {
                driver.commit(&mut engine, a, command);
            } else {
                assert!(matches!(
                    driver.submit(&mut engine, a, command, String::new()),
                    MagicOutcome::SuspendedObjectChoice(_)
                ));
                assert_opponent_cannot_inspect(&engine, b, library.region);
            }
        }
        assert!(
            engine.objects_in(library).iter().copied().eq(offered
                .candidates
                .iter()
                .copied()
                .chain([original[0]]))
        );
        assert_eq!(engine.state.rng, before);
        assert_opponent_cannot_inspect(&engine, b, library.region);
    }
}

fn assert_opponent_cannot_inspect(
    engine: &MagicEngine,
    opponent: PlayerId,
    region: crate::state::RegionId,
) {
    assert!(engine.visible_region_objects(region, opponent).is_empty());
    let view = engine.project(opponent);
    assert!(view.object_choice.is_none());
    let hidden = view
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(1)))
        .expect("opposing library");
    assert!(hidden.cards.is_empty());
}

fn printed_pack(subject: &str) -> CardPack {
    let kamigawa = include_str!("../../../../fixtures/cards/sets/NEO/candidates.jsonl");
    let dominaria = include_str!("../../../../fixtures/cards/sets/DOM/candidates.jsonl");
    let row = kamigawa
        .lines()
        .chain(dominaria.lines())
        .find(|row| row.contains(subject))
        .expect("printed inspection card");
    let basics = CARDS
        .lines()
        .filter(|line| line.contains(FOREST) || line.contains(BEARS));
    let sources = basics.chain([row]).collect::<Vec<_>>().join("\n");
    oracle_fixture_pack(&sources)
}

fn cast(pack: &CardPack, subject: &str, count: usize) -> (MagicEngine, Driver) {
    let a = PlayerId(1);
    let card = |oracle, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("printed card"),
        owner: a,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(subject, ZoneKind::Hand),
        card(FOREST, ZoneKind::Battlefield),
    ];
    cards.extend(
        (0..count).map(|index| card(if index == 0 { FOREST } else { BEARS }, ZoneKind::Library)),
    );
    let mut engine = MagicEngine::new_puzzle(
        MatchId([97; 16]),
        [53; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("inspection puzzle");
    let forest = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)))[0];
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: forest,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: spell });
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    (engine, driver)
}
