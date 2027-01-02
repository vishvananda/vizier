//! The X of a mana ability is a number that its activator names, and the
//! payment of it waits in each recipient's root (rules 602.2b and 605.3b).
use crate::common::{finish_payment, issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ManaKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
};

const SOURCE: &str = include_str!("mana_ability_x.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ROCKETS: &str = "755153b5-81b8-4ebc-b6f8-9296654fcaa4";

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let cards = [ROCKETS]
        .into_iter()
        .map(|oracle| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: A,
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([84; 16]),
        [84; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

#[test]
fn the_x_of_a_mana_ability_waits_in_both_recipient_roots() {
    let game = fixture();
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        let source = object_in(&branch, None, ZoneKind::Battlefield, ROCKETS);
        let mut id = 1000;
        let asked = submit(
            &mut branch,
            &mut id,
            A,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 1,
                    mana_kind: Some(ManaKind::Red.into()),
                    counters_removed: None,
                    sacrifice: None,
                },
            },
        );
        assert!(
            matches!(asked, MagicOutcome::SuspendedVariables(_)),
            "{asked:?}"
        );
        for recipient in [A, B] {
            view_roundtrip_and_root(&branch, recipient, "mana-ability-x", "variables");
        }
        let mut chooser = root(&branch, A).unwrap();
        let choice = chooser.pending_variable_decision().expect("X decision");
        let mut id = chooser.pending_command_id().unwrap().0;
        // The activator has no mana source, so only X of zero can be paid.
        assert!(choice.choose_x(1_i64.into()).is_none());
        let command = choice.choose_x(0_i64.into()).expect("X of zero");
        // X of zero leaves nothing to pay.
        let paid = issued(&mut chooser, &mut id, A, &command);
        finish_payment(&mut chooser, &mut id, paid);
        for recipient in [A, B] {
            let after = root(&chooser, recipient).unwrap();
            let flow = after.state().active_flow_context().unwrap();
            assert!(flow.instance().players[&A].mana.is_empty());
            let gone = object_in(&after, Some(A), ZoneKind::Graveyard, ROCKETS);
            assert!(flow.objects().any(|(found, _)| found == gone));
        }
    }
}
