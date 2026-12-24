use crate::game::evaluator::RuntimeQueries;
use crate::game::test_support::{BEARS, CARDS, Driver, recipient_truth, setup_battlefield};
use crate::state::{MagicEventKind, RuleTag, RulesSource};
use crate::{MagicEngine, MagicOutcome};
use vizier_core::{MatchId, PlayerId};

#[test]
fn life_gain_total_visits_each_history_candidate_once() {
    use crate::state::HistoryFactKind;
    use std::cell::Cell;

    for size in [50_usize, 200, 800] {
        let facts: Vec<HistoryFactKind> = (0..size)
            .map(|index| {
                if index % 7 == 0 {
                    HistoryFactKind::NonlandPermanentLeft
                } else {
                    HistoryFactKind::LifeGained {
                        player: PlayerId(if index % 3 == 0 { 2 } else { 1 }),
                        amount: i64::try_from(index % 5 + 1).unwrap().into(),
                    }
                }
            })
            .collect();
        let visits = Cell::new(0_usize);
        let result = super::sum_gains(
            facts.iter().inspect(|_| visits.set(visits.get() + 1)),
            PlayerId(1),
        );
        let reference = facts
            .iter()
            .filter_map(|fact| match fact {
                HistoryFactKind::LifeGained { player, amount } if *player == PlayerId(1) => {
                    Some(amount.get())
                }
                HistoryFactKind::FriendlyTargeted { .. }
                | HistoryFactKind::Happened { .. }
                | HistoryFactKind::PermanentAcquired { .. }
                | HistoryFactKind::Discarded { .. }
                | HistoryFactKind::NonlandPermanentLeft
                | HistoryFactKind::SpellWarped
                | HistoryFactKind::Damage { .. }
                | HistoryFactKind::DamagedThisGame { .. }
                | HistoryFactKind::Died { .. }
                | HistoryFactKind::PermanentLeft { .. }
                | HistoryFactKind::LifeGained { .. }
                | HistoryFactKind::NonlandPermanentEntered { .. }
                | HistoryFactKind::Drew { .. }
                | HistoryFactKind::Moved { .. }
                | HistoryFactKind::Paired { .. }
                | HistoryFactKind::Tallied { .. }
                | HistoryFactKind::TappedForAbility { .. }
                | HistoryFactKind::TurnEnded { .. } => None,
            })
            .sum::<i64>();
        assert_eq!(result, Some(reference));
        assert_eq!(visits.get(), size);
    }
    let overflow: Vec<HistoryFactKind> = [i64::MAX, 1]
        .into_iter()
        .map(|amount| HistoryFactKind::LifeGained {
            player: PlayerId(1),
            amount: amount.into(),
        })
        .collect();
    assert_eq!(super::sum_gains(overflow.iter(), PlayerId(1)), None);
}

fn amount(query: crate::game::query::RulesQuery<'_>, player: PlayerId) -> Option<i64> {
    query.player_life_gained_this_turn(player)
}

pub(in crate::game) fn change_life(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
    delta: i64,
) {
    let before = engine.player(player).unwrap().life;
    let meta = driver.meta(engine, player);
    let result = engine.commit(
        meta,
        RulesSource::Rule(RuleTag(996)),
        vec![MagicEventKind::LifeChanged {
            game: engine.state.active_game_id(),
            player,
            before,
            after: (before.get() + delta).into(),
        }],
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    driver.next_command += 1;
}

#[test]
pub(crate) fn life_gain_history_survives_loss_replay_and_turn_reset() {
    const SUBJECT: &str = "00000000-0000-4000-8000-000000001800";
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001800","name":"Generic Infusion Subject","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature","oracle_text":"Infusion — This creature gets +2/+0 as long as you gained life this turn.","power":"2","toughness":"3","keywords":["Infusion"]}"#
    );
    let (mut engine, initial, mut driver, first, _) =
        setup_battlefield(MatchId([61; 16]), &cards, &[SUBJECT], &[BEARS]);
    let source = first[0];
    assert_eq!(
        engine
            .rules_query()
            .current_characteristics_shared(source)
            .unwrap()
            .power,
        Some(2.into())
    );
    for (player, delta) in [(PlayerId(2), 4), (PlayerId(1), 0), (PlayerId(1), -3)] {
        change_life(&mut engine, &mut driver, player, delta);
        assert_eq!(
            engine
                .rules_query()
                .player_gained_life_this_turn(PlayerId(1)),
            Some(false)
        );
        assert_eq!(
            engine
                .rules_query()
                .current_characteristics_shared(source)
                .unwrap()
                .power,
            Some(2.into())
        );
    }
    change_life(&mut engine, &mut driver, PlayerId(1), 1);
    change_life(&mut engine, &mut driver, PlayerId(1), -5);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 13);
    change_life(&mut engine, &mut driver, PlayerId(1), 2);
    change_life(&mut engine, &mut driver, PlayerId(1), -2);
    assert_eq!(amount(engine.rules_query(), PlayerId(1)), Some(3));
    assert_eq!(amount(engine.rules_query(), PlayerId(2)), Some(4));
    assert_eq!(amount(engine.rules_query(), PlayerId(99)), None);
    assert_eq!(
        engine
            .rules_query()
            .current_characteristics_shared(source)
            .unwrap()
            .power,
        Some(4.into())
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
    let record = engine.serialization_record();
    engine.batches.clear();
    let restored =
        MagicEngine::from_serialization_record(engine.card_pack().clone(), record).unwrap();
    assert_eq!(amount(restored.rules_query(), PlayerId(1)), Some(3));
    assert_eq!(amount(restored.rules_query(), PlayerId(2)), Some(4));
    assert_eq!(
        restored
            .rules_query()
            .player_gained_life_this_turn(PlayerId(1)),
        Some(true)
    );
    assert_eq!(
        restored
            .rules_query()
            .player_gained_life_this_turn(PlayerId(99)),
        None
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = restored.semantic_reference_graph(viewer).unwrap();
        let root = MagicEngine::from_semantic_graph(
            MatchId([62; 16]),
            [62; 32],
            restored.card_pack().clone(),
            &graph,
            &recipient_truth(&restored, &graph),
        )
        .unwrap();
        assert_eq!(amount(root.rules_query(), PlayerId(1)), Some(3));
        assert_eq!(amount(root.rules_query(), PlayerId(2)), Some(4));
        assert_eq!(
            root.rules_query().player_gained_life_this_turn(PlayerId(1)),
            Some(true)
        );
        assert_eq!(
            root.rules_query().player_gained_life_this_turn(PlayerId(2)),
            Some(true)
        );
    }
    driver.finish_turn(&mut engine);
    assert_eq!(amount(engine.rules_query(), PlayerId(1)), Some(0));
    assert_eq!(amount(engine.rules_query(), PlayerId(2)), Some(0));
    assert_eq!(
        engine
            .rules_query()
            .player_gained_life_this_turn(PlayerId(1)),
        Some(false)
    );
    assert_eq!(
        engine
            .rules_query()
            .player_gained_life_this_turn(PlayerId(2)),
        Some(false)
    );
    assert_eq!(
        engine
            .rules_query()
            .current_characteristics_shared(source)
            .unwrap()
            .power,
        Some(2.into())
    );
}
