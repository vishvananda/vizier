//! Step conditions use the observed player at both checks (rule 603.4).
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

pub(super) const AFFLICTION: &str = "9e3f5d0b-103f-40e2-beb5-26b1fcb136f3";
const DRAW: &str = "00000000-0000-4000-8000-00000000f941";
const LAND: &str = "00000000-0000-4000-8000-00000000f942";
pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);

pub(super) fn setup(hand: &[&str]) -> (MagicEngine, Driver) {
    let pack = node_fixture_pack(include_str!("../../tests/testdata/upkeep-player.jsonl"));
    let mut cards = vec![PuzzleCard {
        definition: pack.id_for_oracle(AFFLICTION).unwrap(),
        owner: A,
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }];
    for (owner, zone, oracle) in hand
        .iter()
        .map(|oracle| (B, ZoneKind::Hand, *oracle))
        .chain([
            (B, ZoneKind::Library, LAND),
            (B, ZoneKind::Library, LAND),
            (A, ZoneKind::Hand, LAND),
            (A, ZoneKind::Hand, LAND),
        ])
    {
        cards.push(PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    }
    let engine = MagicEngine::new_puzzle(
        MatchId([141; 16]),
        [141; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (engine, Driver::new())
}

#[test]
fn opponent_upkeep_checks_the_observed_players_hand_at_exact_boundary() {
    for hand in [vec![], vec![LAND], vec![LAND, LAND]] {
        let (mut engine, mut driver) = setup(&hand);
        driver.finish_turn(&mut engine);
        assert_eq!(engine.active_player(), Some(B));
        assert_recipient_roots(&engine);
        if hand.len() <= 1 {
            assert_eq!(engine.stack_objects().len(), 1);
            driver.resolve(&mut engine);
            assert_eq!(engine.player(B).unwrap().life.get(), 17);
        } else {
            assert!(engine.stack_objects().is_empty());
            assert_eq!(engine.player(B).unwrap().life.get(), 20);
        }
        assert_eq!(engine.player(A).unwrap().life.get(), 20);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn upkeep_condition_is_rechecked_after_the_observed_player_draws() {
    let (mut engine, mut driver) = setup(&[DRAW]);
    driver.finish_turn(&mut engine);
    assert_eq!(engine.stack_objects().len(), 1);
    assert_recipient_roots(&engine);
    let draw = object_in(&engine, Some(B), ZoneKind::Hand, DRAW);
    driver.commit(&mut engine, B, MagicCommand::CastSpell { object: draw });
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(B)))
            .len(),
        2
    );
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(engine.player(B).unwrap().life.get(), 20);
    assert_recipient_roots(&engine);
}

#[test]
fn end_step_checks_the_active_players_life_at_the_boundary() {
    const PENDULUM: &str = "bf7c16db-01c9-41ed-bda6-c5326198ce77";
    for life in [5, 6] {
        let pack = node_fixture_pack(include_str!("../../tests/testdata/upkeep-player.jsonl"));
        let cards = [
            (PENDULUM, A, ZoneKind::Battlefield),
            (LAND, B, ZoneKind::Library),
        ]
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([142; 16]),
            [142; 32],
            pack,
            &PuzzleSetup {
                life: [20, life],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.finish_turn(&mut engine);
        assert_recipient_roots(&engine);
        driver.finish_turn(&mut engine);
        assert_eq!(
            engine.player(B).unwrap().life.get(),
            if life == 5 { 3 } else { 6 }
        );
        assert_eq!(engine.player(A).unwrap().life.get(), 20);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn boundary_condition_uses_the_transition_player_instead_of_query_turn() {
    use crate::game::boundary::{BoundaryEdge, BoundaryOccurrence, BoundaryTransition};
    use crate::state::{ScheduledPart, StepKind, TurnId, TypedValue};
    let (engine, _) = setup(&[]);
    assert_eq!(engine.active_player(), Some(A));
    let transition = BoundaryTransition {
        occurrences: smallvec::smallvec![BoundaryOccurrence {
            edge: BoundaryEdge::Start,
            part: ScheduledPart::Step(StepKind::Upkeep),
            turn: TurnId(1),
            active_player: Some(B),
        }],
    };
    let mut observed = Vec::new();
    super::triggers::collect_boundary_triggers(
        engine.rules_query(),
        super::triggers::BoundaryTriggerObservation {
            transition: &transition,
            caused_by: engine.state.next_event,
            turn_start: None,
        },
        &mut observed,
    )
    .unwrap();
    assert_eq!(observed.len(), 1);
    assert!(matches!(
        observed[0].captured.as_slice(),
        [TypedValue::Player(B)]
    ));
}
