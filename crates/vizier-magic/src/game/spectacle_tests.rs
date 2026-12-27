use super::*;
use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::state::ZoneKind;
use vizier_core::MatchId;

const SUBJECT: &str = "00000000-0000-4000-8000-000000007130";

pub(crate) fn actual_life_loss_is_opponent_scoped_and_retained_after_gain() {
    let source = include_str!("../../../../fixtures/cards/registered-spectacle.jsonl");
    let mut engine = engine_with_card_source_and_opening(
        MatchId([137; 16]),
        source,
        &[SUBJECT; 20],
        &[SUBJECT; 20],
        2,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let a = PlayerId(1);
    let b = PlayerId(2);
    let object = object_in(&engine, Some(a), ZoneKind::Hand, SUBJECT);
    assert!(!can_elect(&engine, object, a));
    for (player, delta, expected) in [
        (b, 0, false),
        (b, 2, false),
        (a, -1, false),
        (b, -1, true),
        (b, 4, true),
        (b, -2, true),
    ] {
        let before = engine.player(player).unwrap().life;
        let meta = driver.meta(&engine, a);
        let result = engine.commit(
            meta,
            RulesSource::Rule(RULE),
            vec![MagicEventKind::LifeChanged {
                game: engine.state.active_game_id(),
                player,
                before,
                after: (before.get() + delta).into(),
            }],
        );
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
        driver.next_command += 1;
        assert_eq!(can_elect(&engine, object, a), expected);
        assert_eq!(
            engine
                .player(b)
                .unwrap()
                .designations
                .iter()
                .filter(|row| row.kind == ENTITLEMENT)
                .count(),
            usize::from(expected)
        );
    }
    driver.checkpoint(&engine);
}

pub(crate) fn spectacle_election_refuses_a_second_alternative_cost() {
    for choices in [
        StackChoices {
            spectacle: crate::state::SpectacleCost::Paid,
            freerunning: crate::state::FreerunningCost::Paid,
            ..Default::default()
        },
        StackChoices {
            spectacle: crate::state::SpectacleCost::Paid,
            evoked: true,
            ..Default::default()
        },
        StackChoices {
            spectacle: crate::state::SpectacleCost::Paid,
            dashed: crate::state::DashCost::Paid,
            ..Default::default()
        },
    ] {
        assert!(crate::state::validate_stack_choices(&choices).is_err());
    }
}

#[test]
fn authored_puzzle_life_is_not_loss_but_later_loss_unlocks_spectacle() {
    let pack = crate::CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/registered-spectacle.jsonl"
    ))
    .unwrap();
    let definition = pack.id_for_oracle(SUBJECT).unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([138; 16]),
        [138; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 10],
            cards: vec![crate::PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: ZoneKind::Hand,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 10);
    assert!(!can_elect(&engine, object, PlayerId(1)));
    assert!(
        engine
            .player(PlayerId(2))
            .unwrap()
            .designations
            .iter()
            .all(|row| row.kind != ENTITLEMENT)
    );
    let driver = Driver::new();
    let result = engine.commit(
        driver.meta(&engine, PlayerId(1)),
        RulesSource::Rule(RULE),
        vec![MagicEventKind::LifeChanged {
            game: engine.state.active_game_id(),
            player: PlayerId(2),
            before: 10.into(),
            after: 9.into(),
        }],
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    assert!(can_elect(&engine, object, PlayerId(1)));
}
