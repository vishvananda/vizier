//! A public reveal supplies one number to the trigger, even after the
//! revealed card or spell has changed zones (rules 400.7, 603.12, 608.2h).
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticTriggerCapture,
    Target,
};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(crate) const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";

pub(crate) struct Reveal {
    pub source: &'static str,
    pub spell: &'static str,
    pub from: ZoneKind,
    pub land: &'static str,
    pub cost: usize,
    pub revealed: &'static str,
    pub amount: i64,
}

impl Reveal {
    fn game(&self) -> MagicEngine {
        let pack = wire_pack(self.source);
        let cards = [
            (self.spell, A, self.from),
            (BEAR, A, ZoneKind::Battlefield),
            (CRAB, B, ZoneKind::Battlefield),
            (self.revealed, A, ZoneKind::Library),
            (self.land, B, ZoneKind::Library),
        ]
        .into_iter()
        .chain(std::iter::repeat_n(
            (self.land, A, ZoneKind::Battlefield),
            self.cost,
        ))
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
            MatchId([89; 16]),
            [89; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap()
    }

    fn views(&self, game: &MagicEngine, stage: &str) {
        for viewer in [A, B] {
            view_roundtrip_and_root(game, viewer, self.spell, stage);
        }
    }

    fn announce(game: &mut MagicEngine, choose: fn(&MagicEngine) -> Target) {
        let pending = game.pending_target_decision().expect("trigger target");
        assert_eq!(pending.authority, A);
        assert_eq!(pending.groups.len(), 1);
        assert!(pending.decline().is_none());
        let command = pending.choose_single(choose(game)).expect("legal target");
        let mut id = game.pending_command_id().unwrap().0;
        let result = issued(game, &mut id, A, &command);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }

    pub(crate) fn check(&self, choose: fn(&MagicEngine) -> Target, verify: fn(&MagicEngine)) {
        let mut game = self.game();
        self.views(&game, "before cast");
        let object = object_in(&game, Some(A), self.from, self.spell);
        let mut id = 1;
        let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
        let MagicOutcome::SuspendedPayment(payment) = cast else {
            panic!("expected payment before any target: {cast:?}");
        };
        self.views(&game, "paying");
        let command = game.pending_command_id().unwrap();
        let paid = issued_payment(&mut game, &payment, command);
        assert!(matches!(paid, MagicOutcome::Committed(_)), "{paid:?}");
        id = command.0 + 1;
        self.views(&game, "spell on stack");
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        let result = pass(&mut game, &mut id);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "{result:?}"
        );
        self.views(&game, "reflexive target");
        let mut chooser = root(&game, A).expect("independent chooser");
        Self::announce(&mut chooser, choose);
        resolve(&mut chooser, &mut 900);
        verify(&chooser);

        Self::announce(&mut game, choose);
        for viewer in [A, B] {
            let mut copy = root_with_graph(&game, viewer, |graph| {
                let [entry] = graph.stack.as_slice() else {
                    panic!("only the trigger remains");
                };
                assert!(entry.spell.is_none());
                let trigger = entry.references.triggered.as_ref().unwrap();
                assert_eq!(trigger.controller, A);
                assert!(matches!(
                    trigger.captures.as_slice(),
                    [SemanticTriggerCapture::Integer(value)] if value.get() == self.amount
                ));
            })
            .expect("trigger on independent recipient stack");
            resolve(&mut copy, &mut 910);
            verify(&copy);
        }
        resolve(&mut game, &mut 920);
        verify(&game);
        self.views(&game, "trigger resolved");
    }
}
