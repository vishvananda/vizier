//! Printed odd-source replacement is scoped to controller and current mana value.
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const OBOSH: &str = "6985c8a9-9299-461b-8bef-bd2b2c739c11";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const STRIKE: &str = "f34b9bc4-7bfe-47fd-ba23-4eeeb46026eb";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PARIAH: &str = "2c5c8250-1860-42a1-a335-071f54830d37";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture(spell: &str, caster: PlayerId) -> (MagicEngine, u64) {
    fixture_with_redirect(spell, caster, false)
}

fn fixture_with_redirect(spell: &str, caster: PlayerId, redirect: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("obosh-sources.jsonl"));
    let mut rows = vec![
        (OBOSH, A, ZoneKind::Battlefield),
        (spell, caster, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n(
        (MOUNTAIN, caster, ZoneKind::Battlefield),
        2,
    ));
    let bear_index = rows.len();
    if redirect {
        rows.push((BEAR, B, ZoneKind::Battlefield));
        rows.push((PARIAH, B, ZoneKind::Battlefield));
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: (redirect && name == PARIAH).then_some(bear_index),
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([229; 16]),
        [229; 32],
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
    if caster == B {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(
        &mut game,
        &mut id,
        caster,
        MOUNTAIN,
        if spell == BOLT { 1 } else { 2 },
    );
    let object = object_in(&game, Some(caster), ZoneKind::Hand, spell);
    let MagicOutcome::Suspended(choice) = submit(
        &mut game,
        &mut id,
        caster,
        MagicCommand::CastSpell { object },
    ) else {
        panic!("printed damage target")
    };
    let target = if caster == A { B } else { A };
    let out = submit(
        &mut game,
        &mut id,
        caster,
        choice.choose_single(Target::Player(target)).unwrap(),
    );
    finish_payment(&mut game, &mut id, out);
    (game, id)
}

#[test]
fn printed_obosh_and_pariah_damage_choice_survives_independent_roots() {
    use vizier_magic_wire::DamageInterceptionKind;

    for replacement_first in [true, false] {
        let (mut game, mut id) = fixture_with_redirect(BOLT, A, true);
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        let outcome = pass(&mut game, &mut id);
        let decision = game
            .project(B)
            .damage_order
            .expect("B chooses printed replacement order");
        assert_eq!(decision.options.len(), 2, "{outcome:?}");
        assert!(game.project(A).damage_order.is_none());
        let expected_kind = if replacement_first {
            DamageInterceptionKind::Replacement
        } else {
            DamageInterceptionKind::Redirection
        };
        assert!(
            decision
                .options
                .iter()
                .any(|option| option.kind == expected_kind)
        );
        assert!(
            matches!(
                root(&game, A),
                Err(vizier_magic_wire::SimulationError::IncompleteKnowledge)
            ),
            "nonchooser's valid view does not invent the withheld continuation"
        );
        {
            let mut branch = root(&game, B).expect("chooser's independent root at damage order");
            let choice = branch
                .project(B)
                .damage_order
                .expect("reconstructed chooser decision");
            let option = choice
                .options
                .iter()
                .find(|option| option.kind == expected_kind)
                .unwrap()
                .id;
            let command = MagicCommand::ChooseDamageInterception {
                decision_id: choice.id,
                decision_revision: choice.revision,
                option,
            };
            let mut branch_id = branch.pending_command_id().expect("restored command").0;
            assert!(
                matches!(
                    submit(&mut branch, &mut branch_id, A, command.clone()),
                    MagicOutcome::Rejected(_)
                ),
                "nonchooser cannot answer"
            );
            let result = submit(&mut branch, &mut branch_id, B, command);
            assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
            assert_eq!(branch.state().root_instance().players[&B].life.get(), 20);
            let _bear = object_in(&branch, Some(B), ZoneKind::Graveyard, BEAR);
            for observer in [A, B] {
                root(&branch, observer).expect("root after ordered replacements");
            }
        }
    }
}

#[test]
fn printed_obosh_doubles_only_controlled_odd_damage_in_both_roots() {
    // The exact same Obosh sees A's odd Bolt, A's even Strike, or B's odd Bolt.
    for (source, caster, expected) in [(BOLT, A, 14), (STRIKE, A, 17), (BOLT, B, 17)] {
        let (game, _) = fixture(source, caster);
        let affected = if caster == A { B } else { A };
        for viewer in [A, B] {
            let mut branch = root(&game, viewer).expect("independent root before damage");
            let mut id = 1000;
            resolve(&mut branch, &mut id);
            assert_eq!(
                branch.state().root_instance().players[&affected].life.get(),
                expected
            );
            for observer in [A, B] {
                root(&branch, observer).expect("independent root after damage");
            }
        }
    }
}
