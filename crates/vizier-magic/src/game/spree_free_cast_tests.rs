//! Casting without the printed cost still requires the selected Spree costs.
use crate::game::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, test_support::Driver,
};
use crate::state::{ManaExpiry, ManaKind, ManaUnit, ModeId, ObjectReference, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{EventSeq, MatchId, PlayerId};

fn setup(extra: i64) -> (MagicEngine, Driver) {
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f173", "name":"Generic Cascade Source", "layout":"normal", "type_line":"Creature", "mana_cost":"{5}", "oracle_text":"Cascade", "power":"2", "toughness":"2"});
    let hit = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f174", "name":"Generic Spree Hit", "layout":"normal", "type_line":"Instant", "mana_cost":"{2}{G}", "oracle_text":"Spree\n+ {1} — You gain 2 life.\n+ {2} — You gain 3 life."});
    let pack = CardPack::from_json_lines(&format!("{source}\n{hit}")).unwrap();
    let cards = [
        ("Generic Cascade Source", ZoneKind::Hand),
        ("Generic Spree Hit", ZoneKind::Library),
    ]
    .into_iter()
    .map(|(name, zone)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0x73; 16]),
        [0x73; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .mana = vec![ManaUnit {
        kind: ManaKind::Colorless,
        amount: (5 + extra).into(),
        source: ObjectReference::Live(source),
        produced_by: EventSeq(0),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    }];
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, Driver::new())
}

pub(crate) fn free_cast_waives_only_base_cost_and_refuses_unpayable_modes() {
    for extra in [0, 3] {
        let (mut engine, mut driver) = setup(extra);
        let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: source },
        );
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        if extra == 0 {
            assert!(engine.pending_object_choice_decision().is_none());
            assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 20);
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
                    .len(),
                1
            );
            continue;
        }
        let decision = engine
            .pending_object_choice_decision()
            .expect("payable cascade hit");
        driver.checkpoint(&engine);
        driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChooseObject {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                object: decision.candidates[0],
            },
            String::new(),
        );
        let MagicOutcome::SuspendedModes(modes) = outcome else {
            panic!("Spree mode choice: {outcome:?}");
        };
        driver.checkpoint(&engine);
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChooseModes {
                decision_id: modes.id,
                decision_revision: modes.expected_revision,
                modes: vec![ModeId(2), ModeId(1)],
            },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("additional payment: {outcome:?}");
        };
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert!(engine.player(PlayerId(1)).unwrap().mana.is_empty());
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 25);
    }
}
