use super::*;
use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::game::{MagicCommand, ManaPaymentChoice};
use vizier_core::{MatchId, PlayerId};

const HOST: &str = "00000000-0000-4000-8000-000000001001";
const TEXT: &str = "00000000-0000-4000-8000-000000001002";
const FILLER: &str = "00000000-0000-4000-8000-000000001003";

pub(crate) fn election_cost_retention_execution_and_checkpoint() {
    for (oracle, life, mana) in [
        ("You gain 3 life.\nSplice onto Arcane {1}{U}", 24, 0),
        ("Add {R}{R}{R}.\nSplice onto Arcane {1}{U}", 21, 3),
    ] {
        let source = [
        serde_json::json!({"oracle_id":HOST,"name":"Generic Splice Host","layout":"normal","mana_cost":"{G}","type_line":"Instant — Arcane","oracle_text":"You gain 1 life."}),
        serde_json::json!({"oracle_id":TEXT,"name":"Generic Copied Splice Text","layout":"normal","mana_cost":"{U}","type_line":"Instant — Arcane","oracle_text":oracle}),
        serde_json::json!({"oracle_id":FILLER,"name":"Generic Library Filler","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"1","oracle_text":""}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
        let mut engine = engine_with_card_source_and_opening(
            MatchId([0x47; 16]),
            &source,
            &[HOST, TEXT, FILLER, FILLER, FILLER, FILLER],
            &[FILLER; 6],
            6,
        );
        engine
            .state
            .instances
            .get_mut(engine.state.active_game_id())
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .unlimited_mana = true;
        engine.initial_state = crate::game::share_state(engine.state.clone());
        let mut driver = Driver::new();
        let host = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, HOST);
        let text = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, TEXT);
        let MagicOutcome::SuspendedPayment(original) = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: host },
            String::new(),
        ) else {
            panic!("payment");
        };
        let before = engine.in_flight.as_ref().unwrap().resume_hash;
        let MagicOutcome::SuspendedPayment(elected) = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: original.id,
                decision_revision: original.expected_revision,
                choice: ManaPaymentChoice::Splice {
                    source: text,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        ) else {
            panic!("election");
        };
        assert_ne!(before, engine.in_flight.as_ref().unwrap().resume_hash);
        assert_eq!(
            elected.expected_revision.0,
            original.expected_revision.0 + 1
        );
        let super::super::in_flight::InFlightStage::Payment(choices) =
            &engine.in_flight.as_ref().unwrap().stage
        else {
            panic!("payment choices");
        };
        let costs = engine.spell_requirements(host, choices).unwrap();
        assert_eq!(costs.len(), 3);
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: elected.id,
                decision_revision: elected.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        let stack = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
        let crate::state::ObjectRole::Spell(spell) =
            &engine.state.objects().get(stack).unwrap().role
        else {
            panic!("spell");
        };
        assert_eq!(spell.choices.splices().len(), 1);
        assert_eq!(spell.choices.splices()[0].announcement_source, None);
        assert!(engine.object_in_player_region(text, ZoneKind::Hand, PlayerId(1)));
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), life);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                .len(),
            5
        );
        assert!(engine.object_in_player_region(text, ZoneKind::Hand, PlayerId(1)));
        assert_eq!(
            engine
                .player(PlayerId(1))
                .unwrap()
                .mana
                .iter()
                .map(|unit| unit.amount.get())
                .sum::<i64>(),
            mana
        );
    }
}
