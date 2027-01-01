//! Shared-color and creature-type selection through both recipient roots.
use crate::{common, knight};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target,
};

const SOURCE: &str = include_str!("kondas_banner.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BANNER: &str = "a355908b-4359-4bfe-9bc4-ccf721ab3a13";
const GORE: &str = "befb211f-37ca-4083-98d4-9ff1f28be3f2";
const HOPE: &str = "1a20e805-c80b-4710-917b-706d29ec395e";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ELF: &str = "3f3b2c10-21f8-4e13-be83-4ef3fa36e123";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";

fn fixture(host: &str) -> MagicEngine {
    let pack = common::wire_pack(SOURCE);
    let mut rows = vec![
        (BANNER, A, ZoneKind::Battlefield),
        (host, A, ZoneKind::Battlefield),
        (ELF, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (THOPTER, B, ZoneKind::Battlefield),
        (MOUNTAIN, B, ZoneKind::Battlefield),
        (SHOCK, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 2));
    rows.extend(std::iter::repeat_n((BEAR, A, ZoneKind::Library), 4));
    rows.extend(std::iter::repeat_n((BEAR, B, ZoneKind::Library), 4));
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
    let mut game = MagicEngine::new_puzzle(
        MatchId([76; 16]),
        [76; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            common::pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn power(game: &MagicEngine, oracle: &str) -> i64 {
    let object = knight::object_in(game, None, ZoneKind::Battlefield, oracle);
    game.current_characteristics(object)
        .unwrap()
        .power
        .unwrap()
        .get()
}

#[test]
fn both_recipients_continue_equip_and_derive_shared_host_qualities() {
    for (host, host_power, bear_power, elf_power, thopter_power) in
        [(GORE, 6, 4, 2, 0), (HOPE, 2, 2, 1, 1)]
    {
        let game = fixture(host);
        for viewer in [A, B] {
            let mut root = knight::root(&game, viewer).expect("independent recipient root");
            let banner = knight::object_in(&root, None, ZoneKind::Battlefield, BANNER);
            let mut id = 1000;
            let MagicOutcome::Suspended(_) = common::issued(
                &mut root,
                &mut id,
                A,
                &MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source: banner,
                        ability_ordinal: 3,
                    },
                },
            ) else {
                panic!("equip target choice")
            };
            let mut acting =
                knight::root(&root, A).expect("acting recipient root at target choice");
            match knight::root(&root, B) {
                Ok(_) | Err(SimulationError::IncompleteKnowledge) => {}
                Err(error) => panic!("observing recipient: {error:?}"),
            }
            let host_object = knight::object_in(&acting, None, ZoneKind::Battlefield, host);
            let elf = knight::object_in(&acting, None, ZoneKind::Battlefield, ELF);
            let decision = acting.pending_target_decision().unwrap();
            assert!(
                decision.choose_single(Target::Object(elf)).is_some(),
                "equip can target another creature you control"
            );
            let choose = decision.choose_single(Target::Object(host_object)).unwrap();
            id = acting.pending_command_id().unwrap().0;
            let outcome = common::issued(&mut acting, &mut id, A, &choose);
            match outcome {
                MagicOutcome::SuspendedPayment(payment) => {
                    id = acting.pending_command_id().unwrap().0;
                    assert!(matches!(
                        common::issued_payment(&mut acting, &payment, ClientCommandId(id)),
                        MagicOutcome::Committed(_)
                    ));
                    id += 1;
                }
                other => panic!("equip payment: {other:?}"),
            }
            knight::resolve(&mut acting, &mut id);
            for recipient in [A, B] {
                let after = knight::root(&acting, recipient).expect("recipient root after equip");
                assert_eq!(power(&after, host), host_power);
                assert_eq!(power(&after, BEAR), bear_power, "opponent creature");
                assert_eq!(power(&after, ELF), elf_power);
                assert_eq!(power(&after, THOPTER), thopter_power);
            }
            if host == HOPE {
                assert!(matches!(
                    common::pass(&mut acting, &mut id),
                    MagicOutcome::Committed(_)
                ));
                knight::tap_mana(&mut acting, &mut id, B, MOUNTAIN, 1);
                let shock = knight::object_in(&acting, Some(B), ZoneKind::Hand, SHOCK);
                let MagicOutcome::Suspended(decision) = common::issued(
                    &mut acting,
                    &mut id,
                    B,
                    &MagicCommand::CastSpell { object: shock },
                ) else {
                    panic!("shock target choice")
                };
                let hope = knight::object_in(&acting, None, ZoneKind::Battlefield, HOPE);
                let choice = decision.choose_single(Target::Object(hope)).unwrap();
                id = acting.pending_command_id().unwrap().0;
                let outcome = common::issued(&mut acting, &mut id, B, &choice);
                match outcome {
                    MagicOutcome::Committed(_) => {}
                    MagicOutcome::SuspendedPayment(payment) => {
                        id = acting.pending_command_id().unwrap().0;
                        assert!(matches!(
                            common::issued_payment(&mut acting, &payment, ClientCommandId(id)),
                            MagicOutcome::Committed(_)
                        ));
                        id += 1;
                    }
                    other => panic!("shock payment: {other:?}"),
                }
                knight::resolve(&mut acting, &mut id);
                for recipient in [A, B] {
                    let after = knight::root(&acting, recipient)
                        .expect("recipient root after host departs");
                    knight::object_in(&after, Some(A), ZoneKind::Graveyard, HOPE);
                    assert_eq!(power(&after, THOPTER), 0);
                    assert_eq!(power(&after, BEAR), 2);
                    assert_eq!(power(&after, ELF), 1);
                }
            }
        }
    }
}
