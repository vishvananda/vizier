//! Scavenge reads the exiled source's last-known power (rule 702.96a).
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
};
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SLITHER: &str = "4b6966f6-052f-4d1d-a3bf-1d3cc91c71d4";
const ZERO: &str = "00000000-0000-4000-8000-00000000f611";
const BEAR: &str = "00000000-0000-4000-8000-00000000f612";
const LAND: &str = "00000000-0000-4000-8000-00000000f613";

#[test]
fn node_scavenge_uses_exiled_sources_power_and_valid_creature_targets() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Slitherhead","layout":"normal","mana_cost":"{{B/G}}","type_line":"Creature — Plant Zombie","power":"1","toughness":"1","oracle_text":"Scavenge {{0}}","keywords":["Scavenge"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Zero Scavenger","layout":"normal","mana_cost":"{{1}}","type_line":"Creature — Zombie","power":"0","toughness":"1","oracle_text":"Scavenge {{0}}","keywords":["Scavenge"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Bear Witness","layout":"normal","mana_cost":"{{1}}{{G}}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
        ),
        SLITHER, ZERO, BEAR, LAND
    );
    for (subject, expected) in [(SLITHER, 1), (ZERO, 0)] {
        let pack = node_fixture_pack(&source);
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let cards = vec![
            place(subject, A, ZoneKind::Graveyard),
            place(SLITHER, B, ZoneKind::Graveyard),
            place(BEAR, B, ZoneKind::Battlefield),
            place(LAND, B, ZoneKind::Battlefield),
            place(LAND, A, ZoneKind::Library),
            place(LAND, B, ZoneKind::Library),
        ];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([83; 16]),
            [83; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let other = object_in(&engine, Some(B), ZoneKind::Graveyard, SLITHER);
        let rejected = driver.submit(
            &mut engine,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: other,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        );
        assert!(
            matches!(rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        driver.next_command += 1;
        let card = object_in(&engine, Some(A), ZoneKind::Graveyard, subject);
        let target = object_in(&engine, None, ZoneKind::Battlefield, BEAR);
        let land = object_in(&engine, None, ZoneKind::Battlefield, LAND);
        let outcome = driver.submit(
            &mut engine,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: card,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("{outcome:?}")
        };
        assert!(decision.choose_single(Target::Object(land)).is_none());
        assert!(decision.choose_single(Target::Player(A)).is_none());
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.commit(
            &mut engine,
            A,
            decision.choose_single(Target::Object(target)).unwrap(),
        );
        object_in(&engine, None, ZoneKind::Exile, subject);
        let stack = engine.stack_objects()[0];
        let crate::state::ObjectRole::StackAbility(ability) =
            &engine.state.active_object(stack).unwrap().role
        else {
            panic!("scavenge must put an ability on the stack")
        };
        let crate::state::ObjectReference::LastKnown(id) = ability.source else {
            panic!("scavenge must preserve its departed source")
        };
        let last_known = engine.rules_query().last_known(id).unwrap();
        assert_eq!(last_known.object.id, card);
        assert_eq!(last_known.characteristics.power.unwrap().get(), expected);
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        let counters = engine
            .state
            .active_object(target)
            .unwrap()
            .counters
            .get(&super::PLUS_ONE_PLUS_ONE_COUNTER)
            .map_or(0, |count| count.get());
        assert_eq!(counters, expected);
        assert_recipient_roots(&engine);
    }
}
