//! Exercise the production wire types, both recipients, issued payment, and trigger stack.
use crate::game::hand_discard_player_view_tests::{view_roundtrip_and_root, wire_pack};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire as wire;
use wire::state::{DayNight, StepKind, ZoneKind};
use wire::{MagicCommand, MagicEngine, MagicOutcome, ViewerProjection};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn views(engine: &MagicEngine) {
    for viewer in [A, B] {
        view_roundtrip_and_root(engine, viewer, "initial-day", "entry and transition");
    }
}

fn issued(
    engine: &mut MagicEngine,
    player: PlayerId,
    id: u64,
    command: &MagicCommand,
) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let action = engine
        .player_view_action_for_command(&mut projection, player, command)
        .unwrap_or_else(|e| panic!("issued {id} {command:?}: {e:?}"));
    let (meta, command) = engine
        .player_view_dispatch(
            &mut projection,
            &action,
            ActorId(100 + u64::from(player.0)),
            ClientCommandId(id),
        )
        .unwrap();
    engine.submit(meta, command)
}

fn pass(engine: &mut MagicEngine, id: u64) {
    let holder = engine.project(A).priority.holder.unwrap();
    let result = issued(engine, holder, id, &MagicCommand::PassPriority);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

pub(crate) fn issued_cast_payment_entry_and_transition_roundtrip_for_both_recipients() {
    let source = super::SOURCE.replace("\"mana_cost\":\"{0}\"", "\"mana_cost\":\"{1}{U}\"");
    let pack = wire_pack(&format!("{}\n{source}", crate::game::test_support::CARDS));
    let cards = [
        ("Generic Day Initiator", A, ZoneKind::Hand),
        ("Island", A, ZoneKind::Battlefield),
        ("Island", A, ZoneKind::Battlefield),
        ("Forest", A, ZoneKind::Library),
        ("Forest", A, ZoneKind::Library),
        ("Forest", B, ZoneKind::Library),
    ]
    .map(|(name, owner, zone)| wire::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([97; 16]),
        [97; 32],
        pack,
        &wire::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    assert_eq!(
        engine.state().active_instance().day_night,
        DayNight::Neither
    );
    views(&engine);
    let source = engine
        .state()
        .objects()
        .iter()
        .find_map(|(id, object)| {
            (object.representation.card_like()?.card_definition()
                == engine.card_pack().id_for_name("Generic Day Initiator"))
            .then_some(id)
        })
        .unwrap();
    let result = issued(
        &mut engine,
        A,
        1,
        &MagicCommand::CastSpell { object: source },
    );
    let MagicOutcome::SuspendedPayment(payment) = result else {
        panic!("{result:?}");
    };
    views(&engine);
    let result = issued(
        &mut engine,
        A,
        1,
        &MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: wire::ManaPaymentChoice::Pay(wire::PaymentSelection {
                sources: payment.sources.clone(),
                ..Default::default()
            }),
        },
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    views(&engine);
    pass(&mut engine, 2);
    pass(&mut engine, 3);
    assert_eq!(engine.state().active_instance().day_night, DayNight::Day);
    assert!(
        engine.project(A).stack.is_empty(),
        "initial designation is not a transition trigger"
    );
    views(&engine);
    // A cast one spell, B casts none: the next A turn must begin at night.
    let mut id = 4;
    while engine.state().active_instance().day_night != DayNight::Night {
        assert!(id < 50);
        if engine.project(A).priority.holder.is_some() {
            pass(&mut engine, id);
        } else {
            let turn = &engine.state().active_flow_context().unwrap().flow().turn;
            let command = match turn.step {
                Some(StepKind::DeclareAttackers) => MagicCommand::DeclareAttackers {
                    attackers: Vec::new(),
                    defender: if turn.player.id() == A { B } else { A },
                    attacker_defenders: Vec::new(),
                    bands: Vec::new(),
                },
                Some(StepKind::DeclareBlockers) => {
                    MagicCommand::DeclareBlockers { blocks: Vec::new() }
                }
                step => panic!("unexpected step: {step:?}"),
            };
            let player = if turn.step == Some(StepKind::DeclareBlockers) {
                if turn.player.id() == A { B } else { A }
            } else {
                turn.player.id()
            };
            let result = issued(&mut engine, player, id, &command);
            assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
        }
        id += 1;
    }
    assert_eq!(engine.project(A).stack.len(), 1);
    views(&engine);
    pass(&mut engine, id);
    pass(&mut engine, id + 1);
    assert!(engine.project(A).stack.is_empty());
    views(&engine);
}
