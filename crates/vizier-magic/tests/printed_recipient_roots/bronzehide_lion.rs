use crate::common::{issued, pass, submit, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use crate::old_growth_troll::{A, B, keyword, pay};
use vizier_core::{MatchId, ObjectId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target,
};

const LION: &str = "0db3b29e-e21c-4240-8e5e-959ba6bcf706";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("bronzehide_lion.jsonl"));
    let mut rows = vec![
        (CRAB, B, ZoneKind::Battlefield),
        (BOLT, A, ZoneKind::Hand),
        (SHOCK, A, ZoneKind::Hand),
    ];
    for source in [LION, BEAR, MEMNITE, FOREST, PLAINS, MOUNTAIN, MOUNTAIN] {
        rows.push((source, A, ZoneKind::Battlefield));
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 3));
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
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn protect(game: &mut MagicEngine, id: &mut u64, ability_ordinal: u32) {
    let source = permanent(game, LION);
    tap_mana(game, id, A, FOREST, 1);
    tap_mana(game, id, A, PLAINS, 1);
    let outcome = issued(
        game,
        id,
        A,
        &MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal,
            },
        },
    );
    pay(game, id, outcome);
    resolve(game, id);
}

fn damage(game: &mut MagicEngine, id: &mut u64, spell: &str, victim: &str) {
    let target = permanent(game, victim);
    tap_mana(game, id, A, MOUNTAIN, 1);
    cast_target(game, id, A, spell, target);
    resolve(game, id);
}

fn choose(game: &mut MagicEngine, id: &mut u64, host: &str) {
    let decision = game.pending_target_decision().unwrap();
    assert_eq!(decision.authority, A);
    assert_eq!(decision.groups[0].legal_targets.len(), 2);
    for other in [CRAB, FOREST] {
        assert!(
            decision
                .choose_single(Target::Object(permanent(game, other)))
                .is_none()
        );
    }
    let command = decision
        .choose_single(Target::Object(permanent(game, host)))
        .unwrap();
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::Committed(_)
    ));
}

fn aura_slot(game: &MagicEngine) -> u32 {
    let aura = permanent(game, LION);
    let current = game.current_characteristics(aura).unwrap();
    let registries = &game.card_pack().catalog().registries;
    assert!(
        current
            .type_line
            .subtypes
            .contains(&registries.subtypes.id_for("Aura").unwrap())
    );
    assert!(
        current
            .type_line
            .card_types
            .contains(&registries.card_types.id_for("Enchantment").unwrap())
    );
    assert!(
        !current
            .type_line
            .card_types
            .contains(&registries.card_types.id_for("Creature").unwrap())
    );
    assert_eq!(current.abilities.len(), 2);
    for host in [BEAR, MEMNITE, CRAB] {
        assert_eq!(
            game.effective_granted_activation_ordinal(permanent(game, host), aura, 1),
            None
        );
    }
    assert_eq!(
        game.effective_granted_activation_ordinal(aura, aura, 2),
        None
    );
    game.effective_granted_activation_ordinal(aura, aura, 1)
        .unwrap()
}

fn next_turn(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..40 {
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        if flow.turn.phase == PhaseKind::Beginning {
            return;
        }
        let outcome = if matches!(flow.priority, PriorityState::Window { .. }) {
            pass(game, id)
        } else if flow.turn.step == Some(StepKind::DeclareAttackers) {
            submit(
                game,
                id,
                A,
                MagicCommand::DeclareAttackers {
                    attacker_defenders: vec![],
                    attackers: vec![],
                    defender: B,
                    bands: vec![],
                },
            )
        } else {
            assert_eq!(flow.turn.step, Some(StepKind::DeclareBlockers));
            submit(
                game,
                id,
                B,
                MagicCommand::DeclareBlockers { blocks: vec![] },
            )
        };
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    panic!("expected next turn")
}

#[test]
fn lion_protects_itself_then_returns_with_only_host_protection() {
    let (mut game, mut id) = fixture();
    let original = permanent(&game, LION);
    let printed = game
        .effective_activated_ability_definition(original, 0)
        .unwrap()
        .id;
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let lion = permanent(&copy, LION);
        assert_eq!(
            copy.effective_granted_activation_ordinal(lion, lion, 1),
            None
        );
        protect(&mut copy, &mut 100, 0);
        assert!(keyword(&copy, lion, "Indestructible"));
        assert!(!keyword(&copy, permanent(&copy, BEAR), "Indestructible"));
    }
    damage(&mut game, &mut id, BOLT, LION);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        object_in(&copy, Some(A), ZoneKind::Graveyard, LION);
    }
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Suspended(_)
    ));
    let mut acting = root(&game, A).unwrap();
    let mut alternate = 200;
    choose(&mut acting, &mut alternate, MEMNITE);
    let ordinal = aura_slot(&acting);
    protect(&mut acting, &mut alternate, ordinal);
    assert!(keyword(
        &acting,
        permanent(&acting, MEMNITE),
        "Indestructible"
    ));
    assert!(!keyword(
        &acting,
        permanent(&acting, BEAR),
        "Indestructible"
    ));
    match root(&game, B) {
        Ok(observer) => {
            if let Some(choice) = observer.pending_target_decision() {
                assert_eq!(choice.authority, A);
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(other) => panic!("observer root {other:?}"),
    }
    choose(&mut game, &mut id, BEAR);
    assert_ne!(original, permanent(&game, LION));
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let ordinal = aura_slot(&copy);
        let aura = permanent(&copy, LION);
        assert_ne!(
            copy.effective_activated_ability_definition(aura, ordinal)
                .unwrap()
                .id,
            printed
        );
        protect(&mut copy, &mut 300, ordinal);
        assert!(keyword(&copy, permanent(&copy, BEAR), "Indestructible"));
        for other in [LION, MEMNITE, CRAB] {
            assert!(!keyword(&copy, permanent(&copy, other), "Indestructible"));
        }
    }
    let mut unprotected = game.clone();
    damage(&mut unprotected, &mut 400, SHOCK, BEAR);
    for viewer in [A, B] {
        let copy = root(&unprotected, viewer).unwrap();
        object_in(&copy, Some(A), ZoneKind::Graveyard, LION);
        object_in(&copy, Some(A), ZoneKind::Graveyard, BEAR);
        permanent(&copy, MEMNITE);
    }
    let ordinal = aura_slot(&game);
    protect(&mut game, &mut id, ordinal);
    damage(&mut game, &mut id, SHOCK, BEAR);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        assert!(keyword(&copy, permanent(&copy, BEAR), "Indestructible"));
    }
    next_turn(&mut game, &mut id);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        aura_slot(&copy);
        assert!(!keyword(&copy, permanent(&copy, BEAR), "Indestructible"));
    }
}
