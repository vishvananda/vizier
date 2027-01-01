//! A crew or saddle payment causes one act for each participating creature.
//! Rebind every object from the printed definition in each recipient's root.

use crate::common::{advance_quietly, issued, issued_payment_with_picks, pass, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    ObjectReference, ObjectRole, PhaseKind, StackAbilityKind, TypedValue, ZoneKind,
};
use vizier_magic_wire::{
    AbilityActivation, CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const VEHICLE: &str = "bc822c9a-633f-4830-9cb3-9af6a80622e4";
const MOUNT: &str = "6498e3e9-1a7b-4b47-9e7c-cdbd8928c9c8";
const COURSER: &str = "2f5bf099-2e01-4e1c-9ebf-0ce0ac66939e";
const ANGER: &str = "97913c3c-eec0-4510-921a-d70c022f7961";
const TREASON: &str = "9d08af23-9f4a-4097-9abc-3b17475ab744";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SHIFT: &str = "6879f5ce-7a1b-4606-bad1-885779b0d456";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

pub(crate) struct Pilot {
    pub cards: &'static str,
    pub oracle: &'static str,
    pub keyword: &'static str,
    pub power: i64,
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn advance(game: &mut MagicEngine, id: &mut u64, player: PlayerId, phase: PhaseKind) {
    for _ in 0..40 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.normal_turn_player == player && turn.phase == phase {
            return;
        }
        assert!(matches!(
            advance_quietly(game, id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("did not reach {phase:?} of {player:?}");
}

fn begin(game: &mut MagicEngine, id: &mut u64, other: &str) {
    let activation = AbilityActivation {
        source: permanent(game, other),
        ability_ordinal: u32::from(other == MOUNT),
    };
    let outcome = issued(game, id, A, &MagicCommand::ActivateAbility { activation });
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
}

fn pay(game: &mut MagicEngine, id: &mut u64, creatures: &[&str]) {
    let picks = creatures
        .iter()
        .map(|c| permanent(game, c))
        .collect::<Vec<_>>();
    let payment = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    let outcome = issued_payment_with_picks(game, &payment, command, &picks);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    *id = command.0 + 1;
}

impl Pilot {
    fn start(&self, pack: &CardPack, owner: PlayerId) -> (MagicEngine, u64) {
        let mut rows = vec![
            (self.oracle, owner, ZoneKind::Battlefield),
            (VEHICLE, A, ZoneKind::Battlefield),
            (MOUNT, A, ZoneKind::Battlefield),
            (COURSER, A, ZoneKind::Battlefield),
            (SHIFT, A, ZoneKind::Hand),
            (PLAINS, A, ZoneKind::Battlefield),
        ];
        if owner == A {
            rows.push((ANGER, B, ZoneKind::Hand));
            rows.extend([(MOUNTAIN, B, ZoneKind::Battlefield); 4]);
        } else {
            rows.push((TREASON, A, ZoneKind::Hand));
            rows.extend([(MOUNTAIN, A, ZoneKind::Battlefield); 3]);
        }
        for player in [A, B] {
            rows.extend([(COURSER, player, ZoneKind::Library); 3]);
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
            MatchId([149; 16]),
            [149; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut id = 1;
        advance(&mut game, &mut id, A, PhaseKind::PrecombatMain);
        (game, id)
    }

    fn check_stack(&self, game: &MagicEngine, other: &str, triggers: bool) {
        let pilot = permanent(game, self.oracle);
        let recipient = permanent(game, other);
        let flow = game.state().active_flow_context().unwrap();
        let mut seen = (0, 0);
        for (_, obj) in flow.objects() {
            let ObjectRole::StackAbility(ability) = &obj.role else {
                continue;
            };
            assert_eq!(ability.controller, A);
            match ability.kind {
                StackAbilityKind::Activated => {
                    assert_eq!(ability.source, ObjectReference::Live(recipient));
                    seen.0 += 1;
                }
                StackAbilityKind::Triggered { .. } => {
                    assert_eq!(ability.source, ObjectReference::Live(pilot));
                    assert_eq!(
                        ability.captured,
                        [TypedValue::Object(ObjectReference::Live(recipient))]
                    );
                    seen.1 += 1;
                }
                StackAbilityKind::ReflexiveTriggered { .. } => panic!("unexpected trigger"),
            }
        }
        assert_eq!(seen, (1, i32::from(triggers)));
    }

    fn check_grant(&self, game: &MagicEngine, other: &str, applies: bool) {
        let keyword = game
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for(self.keyword)
            .unwrap();
        for oracle in [self.oracle, COURSER, MOUNT, VEHICLE] {
            let current = game
                .current_characteristics(permanent(game, oracle))
                .unwrap();
            let changed = applies && oracle == other;
            assert_eq!(current.keywords.contains(&keyword), changed, "{oracle}");
            if oracle == MOUNT || oracle == VEHICLE && other == VEHICLE {
                let (base, toughness) = if oracle == MOUNT { (4, 3) } else { (7, 11) };
                let power = base + if changed { self.power } else { 0 };
                assert_eq!(current.power.unwrap().get(), power);
                assert_eq!(current.toughness.unwrap().get(), toughness);
            }
        }
    }

    pub(crate) fn payments_and_effects(&self) {
        let pack = wire_pack(self.cards);
        for (other, payers) in [
            (VEHICLE, vec![self.oracle, COURSER]),
            (MOUNT, vec![self.oracle]),
        ] {
            let (mut game, mut id) = self.start(&pack, if other == MOUNT { B } else { A });
            if other == MOUNT {
                // "Your" means the current controller, even on a borrowed Pilot.
                let pilot = permanent(&game, self.oracle);
                tap_mana(&mut game, &mut id, A, MOUNTAIN, 3);
                cast_target(&mut game, &mut id, A, TREASON, pilot);
                resolve(&mut game, &mut id);
                assert_eq!(
                    game.current_characteristics(pilot).unwrap().controller,
                    Some(A)
                );
                advance(&mut game, &mut id, A, PhaseKind::PostcombatMain);
            }
            for viewer in [A, B] {
                let mut copy = root(&game, viewer).unwrap();
                let mut local = 100;
                begin(&mut copy, &mut local, other);
                pay(&mut copy, &mut local, &payers);
                self.check_stack(&copy, other, true);
            }
            begin(&mut game, &mut id, other);
            let mut payer = root(&game, A).unwrap();
            assert!(matches!(
                root_with_graph(&game, B, |graph| {
                    assert!(graph.pending);
                    assert!(graph.pending_payment.is_none());
                }),
                Err(SimulationError::IncompleteKnowledge)
            ));
            let mut local = 1;
            pay(&mut payer, &mut local, &payers);
            self.check_stack(&payer, other, true);
            pay(&mut game, &mut id, &payers);
            self.check_stack(&game, other, true);
            for viewer in [A, B] {
                let mut copy = root(&game, viewer).unwrap();
                self.check_stack(&copy, other, true);
                let mut next = 100;
                resolve(&mut copy, &mut next);
                self.check_stack(&copy, other, false);
                resolve(&mut copy, &mut next);
                self.check_grant(&copy, other, true);
            }
            resolve(&mut game, &mut id);
            self.check_stack(&game, other, false);
            for viewer in [A, B] {
                let mut copy = root(&game, viewer).unwrap();
                let mut next = 100;
                resolve(&mut copy, &mut next);
                self.check_grant(&copy, other, true);
            }
            resolve(&mut game, &mut id);
            self.check_grant(&game, other, true);
            for viewer in [A, B] {
                let mut copy = root(&game, viewer).unwrap();
                self.check_grant(&copy, other, true);
                let mut next = 100;
                advance(&mut copy, &mut next, B, PhaseKind::PrecombatMain);
                self.check_grant(&copy, MOUNT, false);
            }
        }
    }

    pub(crate) fn controls(&self) {
        let pack = wire_pack(self.cards);
        for (player, phase, other, payers) in [
            (A, PhaseKind::PrecombatMain, MOUNT, vec![COURSER]),
            (A, PhaseKind::Combat, VEHICLE, vec![self.oracle, COURSER]),
            (
                B,
                PhaseKind::PrecombatMain,
                VEHICLE,
                vec![self.oracle, COURSER],
            ),
        ] {
            let (mut game, mut id) = self.start(&pack, A);
            advance(&mut game, &mut id, player, phase);
            if player == B {
                assert!(matches!(
                    pass(&mut game, &mut id),
                    MagicOutcome::Committed(_)
                ));
            }
            begin(&mut game, &mut id, other);
            pay(&mut game, &mut id, &payers);
            for viewer in [A, B] {
                let mut copy = root(&game, viewer).unwrap();
                self.check_stack(&copy, other, false);
                let mut next = 100;
                resolve(&mut copy, &mut next);
                self.check_grant(&copy, other, false);
            }
        }

        // Control can change after payment. The ability still belongs to A
        // and affects the same Mount even while B controls it.
        let (mut game, mut id) = self.start(&pack, A);
        begin(&mut game, &mut id, MOUNT);
        pay(&mut game, &mut id, &[self.oracle]);
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        let target = permanent(&game, MOUNT);
        tap_mana(&mut game, &mut id, B, MOUNTAIN, 4);
        cast_target(&mut game, &mut id, B, ANGER, target);
        resolve(&mut game, &mut id);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            self.check_stack(&copy, MOUNT, true);
            let mut next = 100;
            resolve(&mut copy, &mut next);
            let mount = permanent(&copy, MOUNT);
            assert_eq!(
                copy.current_characteristics(mount).unwrap().controller,
                Some(B)
            );
            self.check_grant(&copy, MOUNT, true);
        }

        // A new incarnation cannot receive the old trigger's effect (400.7).
        let (mut game, mut id) = self.start(&pack, A);
        begin(&mut game, &mut id, MOUNT);
        pay(&mut game, &mut id, &[self.oracle]);
        let original = permanent(&game, MOUNT);
        tap_mana(&mut game, &mut id, A, PLAINS, 1);
        cast_target(&mut game, &mut id, A, SHIFT, original);
        resolve(&mut game, &mut id);
        assert_ne!(permanent(&game, MOUNT), original);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            let mut next = 100;
            resolve(&mut copy, &mut next);
            resolve(&mut copy, &mut next);
            self.check_grant(&copy, MOUNT, false);
        }
    }
}
