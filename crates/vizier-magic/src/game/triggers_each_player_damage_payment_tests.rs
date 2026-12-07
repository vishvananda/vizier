use super::*;
use crate::game::test_support::Driver;
use crate::state::{PlayerTopology, SeatId, TopologyDescriptor, ZoneKind};
use crate::{CardPack, MagicCommand, ManaPaymentChoice, PaymentSelection};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const C: PlayerId = PlayerId(3);

#[test]
fn each_player_damage_payment_batches_nonpayers_after_checkpoint() {
    let mut engine = fixture();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(A)))[0];
    driver.commit(&mut engine, A, MagicCommand::CastSpell { object: spell });
    driver.resolve(&mut engine);
    for player in [A, B, C] {
        assert_eq!(engine.active_player(), Some(player));
        driver.finish_turn(&mut engine);
    }
    assert_eq!(engine.active_player(), Some(A));
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    assert!(
        matches!(driver.pass_holder(&mut engine), MagicOutcome::SuspendedPayment(offer) if offer.player == A)
    );

    for (player, next) in [(A, B), (B, C)] {
        assert!(matches!(
            answer(&mut engine, &mut driver, player, ManaPaymentChoice::Cancel),
            MagicOutcome::SuspendedPayment(offer) if offer.player == next
        ));
        assert_eq!(life_totals(&engine), [20, 20, 20]);
    }
    driver.checkpoint(&engine);
    let MagicOutcome::Committed(batch) = answer(
        &mut engine,
        &mut driver,
        C,
        ManaPaymentChoice::Pay(PaymentSelection::default()),
    ) else {
        panic!("final payment completes the damage batch");
    };
    let events = batch
        .events
        .iter()
        .filter_map(|event| {
            let MagicEventKind::DamageDealt(damage) = &event.kind else {
                return None;
            };
            Some(damage)
        })
        .collect::<Vec<_>>();
    let [damage] = events.as_slice() else {
        panic!("exactly one damage event: {events:?}");
    };
    let [assignment] = damage.assignments.as_slice() else {
        panic!("one source assignment");
    };
    assert_eq!(
        assignment.recipients,
        [A, B].map(|player| DamageRecipient::Player {
            game: engine.state.active_game_id(),
            player,
            amount: GameInt::new(1),
        })
    );
    assert_eq!(life_totals(&engine), [19, 19, 20]);
}

fn life_totals(engine: &MagicEngine) -> [i64; 3] {
    [A, B, C].map(|player| engine.player(player).unwrap().life.get())
}

fn answer(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    payer: PlayerId,
    choice: ManaPaymentChoice,
) -> MagicOutcome {
    let payment = engine.pending_payment().expect("payment offer");
    assert_eq!(payment.player, payer);
    driver.submit(
        engine,
        payer,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice,
        },
        String::new(),
    )
}

fn fixture() -> MagicEngine {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c10c","name":"Payment trigger","layout":"normal","mana_cost":"{1}{B}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, for each player, this enchantment deals 1 damage to that player unless they pay {B} or {3}."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c10d","name":"Payment land","layout":"normal","type_line":"Basic Land — Plains","oracle_text":""}"#,
    )).unwrap();
    let source = pack.id_for_name("Payment trigger").unwrap();
    let land = pack.id_for_name("Payment land").unwrap();
    let mut topology = TopologyDescriptor::standard_two_player([A, B], GameInt::new(20));
    topology.players.push(PlayerTopology {
        seat: SeatId(2),
        player: C,
        starting_life: GameInt::new(20),
    });
    let mut engine = MagicEngine::new_with_topology(
        vizier_core::MatchId([45; 16]),
        [45; 32],
        pack,
        &topology,
        vec![
            (A, vec![source; 12]),
            (B, vec![land; 12]),
            (C, vec![land; 12]),
        ],
        5,
    )
    .unwrap();
    let game = engine.state.root_game;
    for player in engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine
}
