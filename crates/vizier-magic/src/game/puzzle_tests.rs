//! Setup must give priority without a choice tied to a discarded command.
use super::{MagicEngine, PuzzleCard, PuzzleSetup, PuzzleSetupError};
use crate::game::test_support::{Driver, assert_recipient_roots, node_fixture_pack};
use crate::state::ZoneKind;
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DRAW: &str = "When this creature enters, draw a card.";

fn puzzle(text: &str, entrants: &[PlayerId]) -> Result<MagicEngine, PuzzleSetupError> {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000086",
        "name": "Puzzle Witness",
        "layout": "normal",
        "type_line": "Creature — Bird",
        "mana_cost": "{U}",
        "oracle_text": text,
        "power": "1",
        "toughness": "1",
    });
    let pack = node_fixture_pack(&source.to_string());
    let definition = pack.id_for_name("Puzzle Witness").unwrap();
    let card = |owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = [A, B]
        .map(|player| card(player, ZoneKind::Library))
        .to_vec();
    cards.extend(
        entrants
            .iter()
            .map(|owner| card(*owner, ZoneKind::Battlefield)),
    );
    MagicEngine::new_puzzle(
        MatchId([86; 16]),
        [86; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
}

#[test]
fn setup_refuses_trigger_order_and_target_decisions_without_a_command() {
    for owner in [A, B] {
        assert!(matches!(
            puzzle(DRAW, &[owner, owner]),
            Err(PuzzleSetupError::Commit)
        ));
        assert!(matches!(
            puzzle(
                "When this creature enters, target player draws a card.",
                &[owner]
            ),
            Err(PuzzleSetupError::Commit)
        ));
    }
}

#[test]
fn setup_preserves_triggers_that_can_be_placed_without_a_choice() {
    for entrants in [&[A][..], &[A, B][..]] {
        let mut engine = puzzle(DRAW, entrants).expect("one trigger per controller");
        assert!(engine.pending_command_id().is_none());
        assert_eq!(engine.stack_objects().len(), entrants.len());
        assert_recipient_roots(&engine);
        let mut driver = Driver::new();
        driver.checkpoint(&engine);
        for _ in entrants {
            driver.resolve(&mut engine);
        }
        assert!(engine.stack_objects().is_empty());
        for player in [A, B] {
            let hand = engine.location(ZoneKind::Hand, Some(player));
            assert_eq!(
                engine.objects_in(hand).len(),
                usize::from(entrants.contains(&player))
            );
        }
        assert_recipient_roots(&engine);
    }
}
