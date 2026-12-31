//! Printed entry grants at the serialized recipient boundary.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ManaKind, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard,
    PuzzleSetup, SimulationError, Target,
};

const SOURCE: &str = include_str!("old_growth_troll.jsonl");
const TROLL: &str = "11e3f1d3-9d78-4c00-b965-e14407fd5210";
pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

pub(crate) fn keyword(game: &MagicEngine, object: ObjectId, name: &str) -> bool {
    let key = game
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    game.current_characteristics(object)
        .unwrap()
        .keywords
        .contains(&key)
}

fn forests(game: &MagicEngine, player: PlayerId) -> Vec<ObjectId> {
    let forest = game.card_pack().id_for_oracle(FOREST).unwrap();
    game.state()
        .active_objects()
        .filter_map(|(id, state)| {
            let card = state.representation.card_like()?;
            (card.card_definition() == Some(forest)
                && matches!(&state.role, ObjectRole::Permanent(p) if p.base_controller == player))
            .then_some(id)
        })
        .collect()
}

fn fixture(source: &str, creature: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let mut rows = vec![
        (creature, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, B, ZoneKind::Battlefield),
    ];
    for _ in 0..2 {
        rows.push((MOUNTAIN, A, ZoneKind::Battlefield));
        rows.push((SHOCK, A, ZoneKind::Hand));
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEARS, player, ZoneKind::Library), 3));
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
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

pub(crate) fn pay(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game.pending_command_id().unwrap().0;
            assert!(matches!(
                issued_payment(game, &payment, ClientCommandId(*id)),
                MagicOutcome::Committed(_)
            ));
            *id += 1;
        }
        other => panic!("payment outcome {other:?}"),
    }
}

fn choose(game: &mut MagicEngine, id: &mut u64) {
    let decision = game.pending_target_decision().unwrap();
    assert_eq!(decision.authority, A);
    assert_eq!(decision.groups[0].legal_targets.len(), 2);
    assert!(
        decision
            .choose_single(Target::Object(forests(game, B)[0]))
            .is_none()
    );
    let land = forests(game, A)[1];
    let command = decision.choose_single(Target::Object(land)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::Committed(_)
    ));
}

pub(crate) fn pair(game: &MagicEngine, creature: &str) -> (ObjectId, ObjectId) {
    let aura = object_in(game, None, ZoneKind::Battlefield, creature);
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
    let enabled: Vec<_> = forests(game, A)
        .into_iter()
        .filter(|land| {
            game.effective_granted_activation_ordinal(*land, aura, 1)
                .is_some()
        })
        .collect();
    assert_eq!(enabled.len(), 1);
    assert_eq!(
        game.effective_granted_activation_ordinal(forests(game, B)[0], aura, 1),
        None
    );
    (aura, enabled[0])
}

pub(crate) fn returned(source: &str, creature: &str, keywords: &[&str]) -> MagicEngine {
    let (mut game, mut id) = fixture(source, creature);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        let original = object_in(&copy, None, ZoneKind::Battlefield, creature);
        for name in keywords {
            assert!(keyword(&copy, original, name));
        }
        assert_eq!(
            copy.effective_granted_activation_ordinal(forests(&copy, A)[0], original, 1),
            None
        );
    }
    for _ in 0..2 {
        tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
        let object = object_in(&game, Some(A), ZoneKind::Hand, SHOCK);
        let victim = object_in(&game, None, ZoneKind::Battlefield, creature);
        let MagicOutcome::Suspended(decision) =
            issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object })
        else {
            panic!("expected Shock target")
        };
        let command = decision.choose_single(Target::Object(victim)).unwrap();
        id = game.pending_command_id().unwrap().0;
        let outcome = issued(&mut game, &mut id, A, &command);
        pay(&mut game, &mut id, outcome);
        resolve(&mut game, &mut id);
    }
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        object_in(&copy, Some(A), ZoneKind::Graveyard, creature);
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
    choose(&mut acting, &mut 500);
    pair(&acting, creature);
    match root(&game, B) {
        Ok(observer) => {
            if let Some(choice) = observer.pending_target_decision() {
                assert_eq!(choice.authority, A);
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(other) => panic!("observer root {other:?}"),
    }
    choose(&mut game, &mut id);
    game
}

pub(crate) fn produce(
    game: &mut MagicEngine,
    source: ObjectId,
    ability_ordinal: u32,
    color: Option<ManaKind>,
    expected: ManaKind,
    quantity: i64,
) {
    let command = MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source,
            ability_ordinal,
            mana_kind: color.map(Into::into),
            counters_removed: None,
            sacrifice: None,
        },
    };
    assert!(matches!(
        issued(game, &mut 600, A, &command),
        MagicOutcome::Committed(_)
    ));
    let mana = &game.state().active_instance().players[&A].mana;
    assert_eq!(mana.len(), 1);
    assert_eq!((mana[0].kind, mana[0].amount.get()), (expected, quantity));
}

#[test]
fn troll_returns_and_grants_mana_and_a_tapped_trampler() {
    let game = returned(SOURCE, TROLL, &["Trample"]);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let (aura, land) = pair(&copy, TROLL);
        assert!(keyword(&copy, aura, "Trample"));
        let mana = copy
            .effective_granted_activation_ordinal(land, aura, 1)
            .unwrap();
        let token = copy
            .effective_granted_activation_ordinal(land, aura, 2)
            .unwrap();
        assert_ne!(token, mana);
        assert_eq!(
            copy.effective_granted_activation_ordinal(land, aura, 3),
            None
        );
        produce(&mut copy.clone(), land, mana, None, ManaKind::Green, 2);
        let other = forests(&copy, A)
            .into_iter()
            .find(|id| *id != land)
            .unwrap();
        produce(&mut copy, other, 0, None, ManaKind::Green, 1);
        let mut id = 601;
        let outcome = issued(
            &mut copy,
            &mut id,
            A,
            &MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: land,
                    ability_ordinal: token,
                },
            },
        );
        pay(&mut copy, &mut id, outcome);
        object_in(&copy, Some(A), ZoneKind::Graveyard, TROLL);
        object_in(&copy, Some(A), ZoneKind::Graveyard, FOREST);
        resolve(&mut copy, &mut id);
        for observer in [A, B] {
            let after = root(&copy, observer).unwrap();
            let warrior = after
                .state()
                .active_objects()
                .find_map(|(id, object)| {
                    if let ObjectRole::Permanent(permanent) = &object.role
                        && permanent.tapped
                        && keyword(&after, id, "Trample")
                    {
                        return Some(id);
                    }
                    None
                })
                .unwrap();
            let stats = after.current_characteristics(warrior).unwrap();
            assert_eq!(
                (stats.power.unwrap().get(), stats.toughness.unwrap().get()),
                (4, 4)
            );
            assert_eq!(stats.controller, Some(A));
            object_in(&after, Some(A), ZoneKind::Graveyard, TROLL);
        }
    }
}
