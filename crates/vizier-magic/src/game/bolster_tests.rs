use super::*;
pub(crate) fn least_toughness_retains_every_tie_and_handles_empty_and_negative_values() {
    vizier_engine_testkit::query_aggregate::check_minimum_keys();
    // Object IDs are generation-bearing; use the canonical arena constructor.
    let a = ObjectId::from_parts(1, 1);
    let b = ObjectId::from_parts(2, 1);
    let c = ObjectId::from_parts(3, 1);
    assert!(vizier_engine::query_aggregate::minimum_keys::<ObjectId, i64>([]).is_empty());
    assert_eq!(
        vizier_engine::query_aggregate::minimum_keys([(a, 4), (b, 2), (c, 2)]),
        vec![b, c]
    );
    assert_eq!(
        vizier_engine::query_aggregate::minimum_keys([(a, -2), (b, -3), (c, 0)]),
        vec![b]
    );
    assert_eq!(
        vizier_engine::query_aggregate::minimum_keys([(c, 1), (b, 1), (a, 1)]),
        vec![a, b, c]
    );
}

use crate::game::test_support::{Driver, object_in};
use crate::{CardPack, MagicCommand, PuzzleCard, PuzzleSetup};
use vizier_core::MatchId;
const SPELL: &str = "00000000-0000-4000-8000-00000000b001";
const SMALL: &str = "00000000-0000-4000-8000-00000000b002";
const LARGE: &str = "00000000-0000-4000-8000-00000000b003";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000b001","name":"Generic Bolster Life Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"You gain 4 life. Bolster 2.","keywords":["Bolster"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000b002","name":"Generic Small Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Shroud","keywords":["Shroud"],"power":"7","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000b003","name":"Generic Large Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"4"}"#,
);

fn puzzle(with_creatures: bool) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let mut cards = Vec::new();
    for (id, owner, zone) in [
        (SPELL, PlayerId(1), ZoneKind::Hand),
        (SMALL, PlayerId(1), ZoneKind::Battlefield),
        (LARGE, PlayerId(1), ZoneKind::Battlefield),
        (SMALL, PlayerId(2), ZoneKind::Battlefield),
    ] {
        if zone == ZoneKind::Battlefield && !with_creatures {
            continue;
        }
        cards.push(PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    }
    MagicEngine::new_puzzle(
        MatchId([19; 16]),
        [19; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

pub(crate) fn life_gain_precedes_choice_and_checkpoint_resume_adds_counters_once() {
    let mut engine = puzzle(true);
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
    let small = object_in(&engine, None, ZoneKind::Battlefield, SMALL);
    let large = object_in(&engine, None, ZoneKind::Battlefield, LARGE);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: spell },
    );
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    assert!(matches!(
        outcome,
        MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
    ));
    let cursor = engine.in_flight.as_ref().expect("retained bolster choice");
    let crate::game::in_flight::InFlightStage::ObjectChoice { candidates, .. } = &cursor.stage
    else {
        panic!("object choice stage");
    };
    let decision = crate::PendingObjectChoiceDecision {
        id: cursor.decision,
        player: cursor.decision_player,
        authority: cursor.decision_player,
        source: cursor.subject.object(),
        expected_revision: cursor.decision_revision,
        candidates: candidates.clone(),
    };
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 24);
    assert_eq!(decision.candidates, vec![small]);
    assert!(decision.choose(large).is_none());
    driver.next_command = engine.pending_command_id().unwrap().0;
    driver.checkpoint(&engine);
    let before = engine.serialization_record();
    let illegal = MagicCommand::ChooseObject {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        object: large,
    };
    assert!(matches!(
        driver.submit(&mut engine, PlayerId(1), illegal, String::new()),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(engine.serialization_record(), before);
    driver.commit(&mut engine, PlayerId(1), decision.choose(small).unwrap());
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 24);
    assert_eq!(
        engine
            .current_characteristics(small)
            .unwrap()
            .toughness
            .unwrap()
            .get(),
        4
    );
    assert_eq!(
        engine
            .current_characteristics(large)
            .unwrap()
            .toughness
            .unwrap()
            .get(),
        4
    );
}

pub(crate) fn no_creature_finishes_bolster_and_preserves_prior_life_gain() {
    let mut engine = puzzle(false);
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: spell },
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 24);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
    assert_ne!(
        object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, SPELL),
        spell
    );
}

pub(crate) fn repeated_activation_preserves_resolution_selection_among_new_ties() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000b004";
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000b004","name":"Generic Bolster Enchantment","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"{0}: Bolster 2."}"#;
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{source}")).unwrap();
    let definition = pack.id_for_oracle(SOURCE).unwrap();
    let ordinal = pack.abilities(definition)[0].ordinal;
    let cards = [SOURCE, SMALL, LARGE]
        .into_iter()
        .map(|id| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner: PlayerId(1),
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([29; 16]),
        [29; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let small = object_in(&engine, None, ZoneKind::Battlefield, SMALL);
    let large = object_in(&engine, None, ZoneKind::Battlefield, LARGE);
    let mut driver = Driver::new();
    for (chosen, expected) in [(small, vec![small]), (large, vec![small, large])] {
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: ordinal,
                },
            },
        );
        driver.pass_holder(&mut engine);
        let outcome = driver.pass_holder(&mut engine);
        let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
            panic!("activation choice: {outcome:?}");
        };
        assert_eq!(decision.candidates, expected);
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.checkpoint(&engine);
        driver.commit(&mut engine, PlayerId(1), decision.choose(chosen).unwrap());
    }
    assert_eq!(
        engine
            .current_characteristics(small)
            .unwrap()
            .toughness
            .unwrap()
            .get(),
        4
    );
    assert_eq!(
        engine
            .current_characteristics(large)
            .unwrap()
            .toughness
            .unwrap()
            .get(),
        6
    );
}
