use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicOutcome};
use vizier_core::{MatchId, PlayerId};

const AURA: &str = "00000000-0000-4000-8000-00000000ce01";
const HOST: &str = "00000000-0000-4000-8000-00000000ce02";
const KILL: &str = "00000000-0000-4000-8000-00000000ce03";
const SHROUD: &str = "00000000-0000-4000-8000-00000000ce04";

pub(in crate::game) fn assert_return_contract() {
    let death = "When enchanted creature dies, that creature's controller chooses a creature that this card could enchant. If the player does, return this card to the battlefield under your control attached to that creature. If they don't, return this card to the battlefield under your control as a non-Aura enchantment. It loses \"enchant creature\" and gains \"At the beginning of that player's upkeep, this enchantment deals 1 damage to that player.\"";
    let cards = [
        serde_json::json!({"oracle_id":AURA,"name":"Generic Returning Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":format!("Enchant creature\n{death}")}),
        serde_json::json!({"oracle_id":HOST,"name":"Generic Dying Host","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":KILL,"name":"Generic Host Removal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target creature."}),
        serde_json::json!({"oracle_id":SHROUD,"name":"Generic Untargetable Host","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"2","oracle_text":"Shroud"}),
    ].into_iter().map(|row|row.to_string()).collect::<Vec<_>>().join("\n");
    for replacement in [false, true] {
        let a = PlayerId(1);
        let mut engine = engine_with_card_source_and_opening(
            MatchId(*b"aura-return-0001"),
            &cards,
            &[AURA, HOST, KILL, SHROUD],
            &[HOST; 4],
            4,
        );
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        if replacement {
            let object = object_in(&engine, Some(a), ZoneKind::Hand, SHROUD);
            driver.commit(&mut engine, a, MagicCommand::CastSpell { object });
            driver.resolve(&mut engine);
        }
        let object = object_in(&engine, Some(a), ZoneKind::Hand, HOST);
        driver.commit(&mut engine, a, MagicCommand::CastSpell { object });
        driver.resolve(&mut engine);
        let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
        let aura = object_in(&engine, Some(a), ZoneKind::Hand, AURA);
        driver.cast_target(&mut engine, a, aura, crate::game::Target::Object(host));
        driver.resolve(&mut engine);
        let old_aura = object_in(&engine, None, ZoneKind::Battlefield, AURA);
        let kill = object_in(&engine, Some(a), ZoneKind::Hand, KILL);
        driver.cast_target(&mut engine, a, kill, crate::game::Target::Object(host));
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Stack, None))
                .len(),
            1,
            "death trigger must survive the host and Aura departures"
        );
        driver.pass_holder(&mut engine);
        let outcome = driver.pass_holder(&mut engine);
        if replacement {
            let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
                panic!("mandatory new host: {outcome:?}");
            };
            let target = object_in(&engine, None, ZoneKind::Battlefield, SHROUD);
            assert_eq!((choice.minimum, choice.maximum), (1, 1));
            assert_eq!(choice.candidates, [target]);
            driver.checkpoint(&engine);
            let cursor = engine.in_flight.as_ref().unwrap();
            let rebuilt = crate::game::resolution_evaluation::selection_prefix::rebuild(
                &engine,
                cursor.subject.object(),
                cursor.decision_player,
            )
            .expect("independent object-choice root");
            assert_eq!(Some(&rebuilt), cursor.evaluation.as_ref());
            driver.commit(&mut engine, a, choice.choose(vec![target]).unwrap());
            let returned = object_in(&engine, None, ZoneKind::Battlefield, AURA);
            assert_ne!(old_aura, returned);
            assert_eq!(engine.rules_query().attached_object(returned), Some(target));
        } else {
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            let returned = object_in(&engine, None, ZoneKind::Battlefield, AURA);
            assert_ne!(old_aura, returned);
            let current = engine.current_characteristics(returned).unwrap();
            let aura_type = engine
                .pack
                .catalog()
                .registries
                .subtypes
                .id_for("Aura")
                .unwrap();
            assert!(!current.type_line.subtypes.contains(&aura_type));
            assert_eq!(engine.rules_query().attached_object(returned), None);
        }
        driver.checkpoint(&engine);
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Stack, None))
                .is_empty()
        );
    }
}
