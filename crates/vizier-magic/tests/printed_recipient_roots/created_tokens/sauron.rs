//! A previous printed Ring choice changes Sauron's delayed token instruction.
use super::{A, B, BEAR, PLAINS, SAURON, SOURCE, paired, start_copy, tap_exact, tokens};
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ClientCommandId, MatchId, ObjectId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind, ring};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const BIRTHDAY: &str = "4f958678-2a32-4a30-8fe7-47df9ada6b2f";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const EXTRA: &str = r#"{"id":null,"oracle_id":"4f958678-2a32-4a30-8fe7-47df9ada6b2f","name":"Birthday Escape","original_set_codes":["LTR"],"layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Draw a card. The Ring tempts you.","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["U"],"color_identity":["U"],"color_indicator":null,"games":["paper"],"set":"LTR","collector_number":"43","scryfall_uri":null,"all_parts":[{"id":"53cd9e3e-f211-4f9c-84a5-8c4593ff2af0","component":"combo_piece","name":"Birthday Escape","type_line":"Sorcery","uri":"https://api.scryfall.com/cards/53cd9e3e-f211-4f9c-84a5-8c4593ff2af0"},{"id":"7215460e-8c06-47d0-94e5-d1832d0218af","component":"combo_piece","name":"The Ring // The Ring Tempts You","type_line":"Emblem // Card","uri":"https://api.scryfall.com/cards/7215460e-8c06-47d0-94e5-d1832d0218af"}],"card_faces":[]}
{"oracle_id":"b2c6aa39-2d2a-459c-a555-fb48ba993373","name":"Island","layout":"normal","mana_cost":"","type_line":"Basic Land — Island","oracle_text":"({T}: Add {U}.)","colors":[],"color_identity":["U"],"keywords":[],"games":["paper"]}"#;

fn fixture() -> MagicEngine {
    let source = format!("{SOURCE}\n{EXTRA}\n");
    let pack = wire_pack(&source);
    let mut rows = vec![
        (SAURON, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Graveyard),
        (BIRTHDAY, A, ZoneKind::Hand),
        (ISLAND, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 5));
    }
    let cards = rows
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
    MagicEngine::new_puzzle(
        MatchId([215; 16]),
        [215; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn bearer(game: &MagicEngine) -> Option<ObjectId> {
    ring::bearer(&game.state().root_instance().players[&A].designations)
}

fn choose_ring_bearer(game: &mut MagicEngine, id: &mut u64, pick_sauron: bool) {
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    tap_exact(game, id, A, ISLAND, 1);
    let spell = object_in(game, Some(A), ZoneKind::Hand, BIRTHDAY);
    let result = issued(game, id, A, &MagicCommand::CastSpell { object: spell });
    match result {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game.pending_command_id().unwrap().0;
            assert!(matches!(
                issued_payment(game, &payment, ClientCommandId(*id)),
                MagicOutcome::Committed(_)
            ));
            *id += 1;
        }
        other => panic!("Birthday Escape cast: {other:?}"),
    }
    for _ in 0..8 {
        if game.pending_object_choice_decision().is_some()
            || game.pending_object_group_decision().is_some()
        {
            break;
        }
        assert!(matches!(
            pass(game, id),
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedObjectGroup(_)
        ));
    }
    paired(game, SAURON, "Ring choice pending");
    let mut chooser = root(game, A).expect("Ring chooser root");
    let selected = object_in(
        &chooser,
        None,
        ZoneKind::Battlefield,
        if pick_sauron { SAURON } else { BEAR },
    );
    let command = if let Some(choice) = chooser.pending_object_choice_decision() {
        assert_eq!(choice.player, A);
        assert!(choice.candidates.contains(&selected));
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: selected,
        }
    } else {
        let choice = chooser
            .pending_object_group_decision()
            .expect("Ring bearer choice");
        assert_eq!(choice.player, A);
        assert!(choice.candidates.contains(&selected));
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![selected],
        }
    };
    *id = chooser.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut chooser, id, A, &command),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(bearer(&chooser), Some(selected));
    *game = chooser;
    paired(game, SAURON, "Ring bearer chosen");
}

fn at_end_trigger(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(StepKind::End)
            && !flow
                .objects_in(flow.location(ZoneKind::Stack, None).unwrap())
                .unwrap()
                .is_empty()
        {
            return;
        }
        if flow.flow().turn.step == Some(StepKind::DeclareBlockers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            assert!(matches!(
                issued(
                    game,
                    id,
                    B,
                    &MagicCommand::DeclareBlockers { blocks: vec![] }
                ),
                MagicOutcome::Committed(_)
            ));
        } else {
            assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
        }
    }
    panic!("end-step delayed trigger not reached");
}

#[test]
fn printed_sauron_ring_choice_controls_its_created_token_in_recipient_roots() {
    for pick_sauron in [false, true] {
        let mut game = fixture();
        let mut id = 1;
        paired(&game, SAURON, "initial");
        choose_ring_bearer(&mut game, &mut id, pick_sauron);
        start_copy(&mut game, &mut id, SAURON);
        at_end_trigger(&mut game, &mut id);
        paired(&game, SAURON, "delayed trigger on stack");
        for viewer in [A, B] {
            let mut branch = root(&game, viewer).expect("serialized delayed-trigger root");
            let source = object_in(&branch, None, ZoneKind::Battlefield, SAURON);
            let other = object_in(&branch, None, ZoneKind::Battlefield, BEAR);
            assert_eq!(
                bearer(&branch),
                Some(if pick_sauron { source } else { other })
            );
            let created = tokens(&branch);
            assert_eq!(created.len(), 1);
            let original_token = created[0];
            let exiled_card = object_in(&branch, None, ZoneKind::Exile, BEAR);
            assert_ne!(original_token, exiled_card);
            let mut branch_id = 4000 + u64::from(viewer.0) * 100;
            resolve(&mut branch, &mut branch_id);
            let remaining = tokens(&branch);
            if pick_sauron {
                assert_eq!(remaining, vec![original_token]);
            } else {
                assert!(remaining.is_empty());
            }
            assert_eq!(object_in(&branch, None, ZoneKind::Exile, BEAR), exiled_card);
            paired(&branch, SAURON, "delayed trigger resolved");
        }
    }
}
