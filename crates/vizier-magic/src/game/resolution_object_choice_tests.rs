//! Paid objects and resolution selections have different lifetimes.
use super::*;
use crate::game::test_support::{Driver, object_in};
use crate::state::{MagicEventKind, ObjectRole};
use crate::{
    AbilityActivation, CardPack, MagicCommand, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
};
use vizier_core::MatchId;

const RECRUITER: &str = "00000000-0000-4000-8000-00000000c901";
const LAND: &str = "00000000-0000-4000-8000-00000000c902";
const RECRUIT: &str = "00000000-0000-4000-8000-00000000c903";

#[test]
fn basic_land_selection_moves_only_the_chosen_incarnation_before_shuffling() {
    for tapped in [false, true] {
        exercise_basic_land_selection(tapped, |_| {});
    }
}

pub(in crate::game) fn exercise_basic_land_selection(
    tapped: bool,
    mut inspect: impl FnMut(&MagicEngine),
) {
    const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
    let (oracle, life) = if tapped {
        ("a75445d3-1303-4bb5-89ad-26ea93fecd48", 20)
    } else {
        ("032b8a0d-491a-4a12-ab9f-689010054d5b", 19)
    };
    let pack = CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/foundation/library-movement-exemplars.jsonl"
    ))
    .unwrap();
    let player = PlayerId(1);
    for decline in [false, true] {
        let cards = [
            (oracle, ZoneKind::Battlefield),
            (oracle, ZoneKind::Library),
            (FOREST, ZoneKind::Library),
            (FOREST, ZoneKind::Library),
        ]
        .map(|(oracle, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: player,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .to_vec();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([0xc8; 16]),
            [0xc8; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let source = object_in(&engine, None, ZoneKind::Battlefield, oracle);
        let excluded = object_in(&engine, Some(player), ZoneKind::Library, oracle);
        let mut driver = Driver::new();
        driver.commit(
            &mut engine,
            player,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        assert_eq!(engine.player(player).unwrap().life.get(), life);
        driver.pass_holder(&mut engine);
        let MagicOutcome::SuspendedObjectChoice(decision) = driver.pass_holder(&mut engine) else {
            panic!("the activated search must suspend for its library choice");
        };
        assert_eq!(decision.candidates.len(), 2);
        assert!(!decision.candidates.contains(&excluded));
        let chosen = decision.candidates[1];
        driver.checkpoint(&engine);
        inspect(&engine);
        driver.commit(
            &mut engine,
            player,
            if decline {
                decision.cancel()
            } else {
                decision.choose(chosen).unwrap()
            },
        );
        let events = &engine.batches().last().unwrap().events;
        let shuffle = events
            .iter()
            .position(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
            .expect("shuffle after either answer");
        let arrivals = events
            .iter()
            .enumerate()
            .flat_map(|(index, event)| {
                let transitions = match &event.kind {
                    MagicEventKind::ZoneChanged(batch) => batch.transitions.as_slice(),
                    _ => &[],
                };
                transitions
                    .iter()
                    .map(move |transition| (index, transition))
            })
            .filter(|(_, transition)| decision.candidates.contains(&transition.old_object))
            .collect::<Vec<_>>();
        if decline {
            assert!(arrivals.is_empty());
        } else {
            let [(arrival, moved)] = arrivals.as_slice() else {
                panic!("the answer should move exactly one candidate: {arrivals:?}");
            };
            assert_eq!(moved.old_object, chosen);
            assert!(*arrival < shuffle);
            let [successor] = moved.successors.as_slice() else {
                panic!("the selected card should have one successor");
            };
            let ObjectRole::Permanent(permanent) = &successor.object.role else {
                panic!("the selected card should enter the battlefield");
            };
            assert_eq!(permanent.tapped, tapped);
        }
    }
}

fn board() -> MagicEngine {
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    let pack = PACK.get_or_init(|| {
        let source = [
            serde_json::json!({"oracle_id":RECRUITER,"name":"Generic Cost Recruiter","layout":"normal","type_line":"Artifact","oracle_text":"{T}, Sacrifice a land: Search your library for a Wizard permanent card with mana value 2 or less, put it onto the battlefield, then shuffle."}),
            serde_json::json!({"oracle_id":LAND,"name":"Generic Cost Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}),
            serde_json::json!({"oracle_id":RECRUIT,"name":"Generic Library Wizard","layout":"normal","mana_cost":"{2}","type_line":"Creature — Wizard","power":"1","toughness":"1","oracle_text":""}),
        ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
        CardPack::from_json_lines(&source).unwrap()
    }).clone();
    let cards = [
        (RECRUITER, ZoneKind::Battlefield),
        (LAND, ZoneKind::Battlefield),
        (RECRUIT, ZoneKind::Library),
    ]
    .map(|(oracle, zone)| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    MagicEngine::new_puzzle(
        MatchId([0xc9; 16]),
        [0xc9; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

pub(in crate::game) fn sacrificed_activation_object_preserves_search_and_decline_across_checkpoints()
 {
    for decline in [false, true] {
        let mut engine = board();
        let mut driver = Driver::new();
        let player = PlayerId(1);
        let source = object_in(&engine, None, ZoneKind::Battlefield, RECRUITER);
        let land = object_in(&engine, None, ZoneKind::Battlefield, LAND);
        let recruit = object_in(&engine, Some(player), ZoneKind::Library, RECRUIT);
        driver.checkpoint(&engine);
        let outcome = driver.submit(
            &mut engine,
            player,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("sacrifice payment: {outcome:?}");
        };
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            player,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay {
                    sacrifices: vec![land],
                },
            },
        );
        driver.checkpoint(&engine);
        let stack = engine.stack_objects()[0];
        let ability = engine.rules_query().resolution_ability(stack).unwrap();
        assert!(matches!(
            ability.choices.ordered_objects.as_slice(),
            [ObjectReference::LastKnown(_)]
        ));
        // A paid object belongs to the activation. SearchRegion asks for
        // its own selection only when the resolution cursor reaches it.
        assert!(matches!(
            driver.pass_holder(&mut engine),
            MagicOutcome::Committed(_)
        ));
        let outcome = driver.pass_holder(&mut engine);
        let MagicOutcome::SuspendedObjectGroup(decision) = outcome else {
            panic!("the paid land must not suppress the library decision: {outcome:?}");
        };
        assert_eq!(
            decision.kind,
            crate::ObjectGroupChoiceKind::LibrarySelection
        );
        assert_eq!(decision.player, player);
        assert_eq!(decision.source, Some(stack));
        assert_eq!((decision.minimum, decision.maximum), (0, 1));
        assert_eq!(decision.candidates, [recruit]);
        assert!(decision.choose(vec![land]).is_none());
        driver.checkpoint(&engine);
        let chosen = if decline { Vec::new() } else { vec![recruit] };
        let command = decision.choose(chosen).unwrap();
        driver.commit(&mut engine, player, command);
        driver.checkpoint(&engine);
        assert!(engine.stack_objects().is_empty());
        let expected_zone = if decline {
            ZoneKind::Library
        } else {
            ZoneKind::Battlefield
        };
        object_in(
            &engine,
            if decline { Some(player) } else { None },
            expected_zone,
            RECRUIT,
        );
        object_in(&engine, Some(player), ZoneKind::Graveyard, LAND);
        let shuffles = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
            .count();
        assert_eq!(shuffles, 1, "search shuffles even when it fails to find");
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap(),
            *engine.state()
        );
    }
}
