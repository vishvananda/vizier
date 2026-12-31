//! The nested stack-target condition survives independent recipient roots.
use crate::{common, knight};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
};

const SOURCE: &str = include_str!("not_of_this_world.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const WORLD: &str = "5da5d8a3-009e-4d8a-977e-6ebc73ba2682";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn exercise(counters: u32, lands: usize) {
    let pack = common::wire_pack(SOURCE);
    let mut rows = vec![
        (BEAR, A, ZoneKind::Battlefield, counters),
        (WORLD, A, ZoneKind::Hand, 0),
        (BOLT, B, ZoneKind::Hand, 0),
        (MOUNTAIN, B, ZoneKind::Battlefield, 0),
    ];
    rows.extend(std::iter::repeat_n(
        (MOUNTAIN, A, ZoneKind::Battlefield, 0),
        lands,
    ));
    rows.extend(std::iter::repeat_n((BEAR, A, ZoneKind::Library, 0), 4));
    rows.extend(std::iter::repeat_n((BEAR, B, ZoneKind::Library, 0), 4));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: counters,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([74; 16]),
        [74; 32],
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
    assert!(matches!(
        common::pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    knight::tap_mana(&mut game, &mut id, B, MOUNTAIN, 1);
    let bear = knight::object_in(&game, None, ZoneKind::Battlefield, BEAR);
    knight::cast_target(&mut game, &mut id, B, BOLT, bear);
    assert!(matches!(
        common::pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    for viewer in [A, B] {
        let mut root = knight::root(&game, viewer).expect("independent recipient root");
        let mut next = 1000;
        let world = knight::object_in(&root, Some(A), ZoneKind::Hand, WORLD);
        let bolt = knight::object_in(&root, None, ZoneKind::Stack, BOLT);
        let MagicOutcome::Suspended(decision) = common::issued(
            &mut root,
            &mut next,
            A,
            &MagicCommand::CastSpell { object: world },
        ) else {
            panic!("target choice")
        };
        let command = decision
            .choose_single(Target::Object(bolt))
            .expect("legal stack target");
        next = root.pending_command_id().unwrap().0;
        let outcome = common::issued(&mut root, &mut next, A, &command);
        match outcome {
            MagicOutcome::Committed(_) => assert_eq!(lands, 0, "full cost must require payment"),
            MagicOutcome::SuspendedPayment(payment) => {
                next = root.pending_command_id().unwrap().0;
                assert!(matches!(
                    common::issued_payment(&mut root, &payment, ClientCommandId(next)),
                    MagicOutcome::Committed(_)
                ));
                next += 1;
            }
            other => panic!("payment continuation: {other:?}"),
        }
        let flow = root.state().active_flow_context().unwrap();
        let paid = flow
            .objects()
            .filter(|(_, state)| {
                matches!(
                    &state.role, ObjectRole::Permanent(permanent)
                        if permanent.base_controller == A && permanent.tapped
                )
            })
            .count();
        assert_eq!(
            paid, lands,
            "recipient payment spends all seven sources only at full cost"
        );
        knight::resolve(&mut root, &mut next);
        knight::object_in(&root, Some(B), ZoneKind::Graveyard, BOLT);
        knight::object_in(&root, None, ZoneKind::Battlefield, BEAR);
    }
}

#[test]
fn nested_stack_target_free_and_full_cost_survive_both_recipient_roots() {
    exercise(5, 0);
    exercise(4, 7);
}

#[test]
fn targeted_stack_ability_survives_both_recipient_roots() {
    const EQUIPMENT: &str = "394fae8f-3757-4e08-b97c-5d7c451f4e72";
    let pack = common::wire_pack(SOURCE);
    let mut rows = vec![
        (BEAR, A, ZoneKind::Battlefield, 5),
        (EQUIPMENT, A, ZoneKind::Battlefield, 0),
        (WORLD, A, ZoneKind::Hand, 0),
    ];
    rows.extend(std::iter::repeat_n(
        (MOUNTAIN, A, ZoneKind::Battlefield, 0),
        2,
    ));
    rows.extend(std::iter::repeat_n((BEAR, A, ZoneKind::Library, 0), 4));
    rows.extend(std::iter::repeat_n((BEAR, B, ZoneKind::Library, 0), 4));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: counters,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([75; 16]),
        [75; 32],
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
    knight::tap_mana(&mut game, &mut id, A, MOUNTAIN, 2);
    let equipment = knight::object_in(&game, None, ZoneKind::Battlefield, EQUIPMENT);
    let bear = knight::object_in(&game, None, ZoneKind::Battlefield, BEAR);
    let MagicOutcome::Suspended(decision) = common::submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: equipment,
                ability_ordinal: 1,
            },
        },
    ) else {
        panic!("equip target decision")
    };
    let command = decision.choose_single(Target::Object(bear)).unwrap();
    let outcome = common::submit(&mut game, &mut id, A, command);
    common::finish_payment(&mut game, &mut id, outcome);
    for viewer in [A, B] {
        let mut root =
            knight::root(&game, viewer).expect("independent recipient root with ability");
        let stack_ability = root
            .state()
            .active_flow_context()
            .unwrap()
            .objects()
            .find_map(|(object, state)| {
                matches!(&state.role, ObjectRole::StackAbility(_)).then_some(object)
            })
            .expect("stack ability");
        let mut next = 1000;
        let world = knight::object_in(&root, Some(A), ZoneKind::Hand, WORLD);
        let MagicOutcome::Suspended(decision) = common::issued(
            &mut root,
            &mut next,
            A,
            &MagicCommand::CastSpell { object: world },
        ) else {
            panic!("counter target decision")
        };
        let command = decision
            .choose_single(Target::Object(stack_ability))
            .expect("ability is a legal target");
        next = root.pending_command_id().unwrap().0;
        let outcome = common::issued(&mut root, &mut next, A, &command);
        match outcome {
            MagicOutcome::Committed(_) => {}
            MagicOutcome::SuspendedPayment(payment) => {
                next = root.pending_command_id().unwrap().0;
                assert!(matches!(
                    common::issued_payment(&mut root, &payment, ClientCommandId(next)),
                    MagicOutcome::Committed(_)
                ));
                next += 1;
            }
            other => panic!("payment continuation: {other:?}"),
        }
        knight::resolve(&mut root, &mut next);
        let bear = knight::object_in(&root, None, ZoneKind::Battlefield, BEAR);
        assert_eq!(
            root.current_characteristics(bear)
                .unwrap()
                .power
                .unwrap()
                .get(),
            7
        );
        assert!(
            !root
                .state()
                .active_flow_context()
                .unwrap()
                .objects()
                .any(|(_, state)| matches!(&state.role, ObjectRole::StackAbility(_)))
        );
    }
}
