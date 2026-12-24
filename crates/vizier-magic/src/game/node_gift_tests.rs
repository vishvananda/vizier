//! Node gift tokens retain the chosen opponent across the entry trigger.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{ObjectRole, ZoneKind};
use crate::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CARD: &str = "00000000-0000-4000-8000-000000a17401";

#[test]
fn token_gift_is_delivered_to_the_promised_opponent_only() {
    for promised in [false, true] {
        let source = serde_json::json!({"oracle_id": CARD, "name": "Generic Gift", "layout": "normal", "type_line": "Creature — Bird", "mana_cost": "{0}", "power":"1", "toughness":"1", "keywords":["Gift"], "oracle_text":"Gift a tapped Fish (You may promise an opponent a gift as you cast this spell. If you do, when it enters, they create a tapped 1/1 blue Fish creature token.)"}).to_string();
        let pack = node_fixture_pack(&source);
        let card = PuzzleCard {
            definition: pack.id_for_oracle(CARD).unwrap(),
            owner: A,
            zone: ZoneKind::Hand,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut engine = MagicEngine::new_puzzle(
            MatchId([174; 16]),
            [174; 32],
            pack,
            &PuzzleSetup {
                life: [20; 2],
                cards: vec![card],
            },
        )
        .unwrap();
        let subject = object_in(&engine, Some(A), ZoneKind::Hand, CARD);
        let mut driver = Driver::new();
        let MagicOutcome::Suspended(decision) = driver.submit(
            &mut engine,
            A,
            MagicCommand::CastSpell { object: subject },
            String::new(),
        ) else {
            panic!("gift choice")
        };
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ChooseTargets {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                groups: vec![TargetSelection {
                    group_id: 0,
                    targets: if promised {
                        vec![Target::Player(B)]
                    } else {
                        vec![]
                    },
                    divisions: vec![],
                }],
            },
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        if promised {
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
            driver.resolve(&mut engine);
        }
        let fish = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|object| engine.state.objects().get(*object).unwrap().is_token())
            .collect::<Vec<_>>();
        assert_eq!(fish.len(), usize::from(promised));
        if let Some(fish) = fish.first() {
            let object = engine.state.objects().get(*fish).unwrap();
            assert_eq!(engine.object_owner(*fish), Some(B));
            let ObjectRole::Permanent(permanent) = &object.role else {
                panic!("fish permanent")
            };
            assert_eq!(permanent.base_controller, B);
            assert!(permanent.tapped);
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}
