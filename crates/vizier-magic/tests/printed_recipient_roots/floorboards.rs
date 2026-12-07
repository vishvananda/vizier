//! Printed Madness X and its copyable paid-cost provenance across recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{CastMethod, ObjectRole, PhaseKind, RuleTag, VariableId, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, VariableSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const FLOOR: &str = "a1fc4269-f3e4-4a59-849d-aa1727eef23a";
const CRIME: &str = "a21c85f3-482b-47e5-9321-0ca21e110bd8";
const BAUBLE: &str = "17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn game(with_discard: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("floorboards-sources.jsonl"));
    let mut rows = vec![(FLOOR, A, ZoneKind::Hand)];
    if with_discard {
        rows.extend([(CRIME, A, ZoneKind::Hand), (BAUBLE, A, ZoneKind::Hand)]);
    }
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 5));
    for p in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, p, ZoneKind::Library), 4));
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
        MatchId([228; 16]),
        [228; 32],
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
    tap_mana(&mut game, &mut id, A, SWAMP, 5);
    (game, id)
}

fn advance_to_object_choice(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..8 {
        if game.pending_object_choice_decision().is_some()
            || game.pending_object_group_decision().is_some()
        {
            return;
        }
        let out = pass(game, id);
        assert!(
            matches!(
                out,
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedObjectChoice(_)
                    | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "waiting for choice: {out:?}"
        );
    }
    panic!("missing discard or Madness choice");
}

fn choose_floor_from_hand(game: &mut MagicEngine, id: &mut u64) {
    let floor = object_in(game, Some(A), ZoneKind::Hand, FLOOR);
    let command = if let Some(choice) = game.pending_object_choice_decision() {
        assert_eq!(choice.player, A);
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: floor,
        }
    } else {
        let choice = game
            .pending_object_group_decision()
            .expect("discard subset");
        assert_eq!(choice.player, A);
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![floor],
        }
    };
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(game, id, A, command),
        MagicOutcome::Committed(_)
    ));
}

fn at_madness_variable() -> MagicEngine {
    let (mut game, mut id) = game(true);
    let crime = object_in(&game, Some(A), ZoneKind::Hand, CRIME);
    let MagicOutcome::Suspended(target) = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: crime },
    ) else {
        panic!("Raven's Crime target")
    };
    let out = submit(
        &mut game,
        &mut id,
        A,
        target.choose_single(Target::Player(A)).unwrap(),
    );
    finish_payment(&mut game, &mut id, out);
    advance_to_object_choice(&mut game, &mut id);
    choose_floor_from_hand(&mut game, &mut id);
    advance_to_object_choice(&mut game, &mut id);
    let choice = game
        .pending_object_choice_decision()
        .expect("Madness cast decision");
    assert_eq!(choice.player, A);
    id = game.pending_command_id().unwrap().0;
    let out = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: choice.candidates[0],
        },
    );
    assert!(
        matches!(out, MagicOutcome::SuspendedVariables(_)),
        "variable Madness: {out:?}"
    );
    game
}

fn assert_stack_provenance(game: &MagicEngine, expected: bool) {
    let object = object_in(game, None, ZoneKind::Stack, FLOOR);
    let flow = game.state().active_flow_context().unwrap();
    let (_, state) = flow.objects().find(|(id, _)| *id == object).unwrap();
    let ObjectRole::Spell(spell) = &state.role else {
        panic!("printed spell on stack")
    };
    let marker = state.representation.card_like().unwrap().face.cast_method;
    if expected {
        assert_eq!(spell.cast_via, CastMethod::Alternative(RuleTag(70_235)));
        assert_eq!(
            marker,
            Some(RuleTag(70_235)),
            "paid cost is public and survives reconstruction"
        );
    } else {
        assert_eq!(spell.cast_via, CastMethod::Normal);
        assert_ne!(marker, Some(RuleTag(70_235)));
    }
}

fn token_count(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    let tokens = flow
        .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .filter_map(|id| {
            flow.objects()
                .find(|(object, state)| object == id && state.is_token())
        })
        .collect::<Vec<_>>();
    for (id, state) in &tokens {
        assert!(
            matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped),
            "every created token enters tapped"
        );
        let characteristics = game.current_characteristics(*id).unwrap();
        assert_eq!(characteristics.controller, Some(A));
        assert_eq!(characteristics.power.unwrap().get(), 2);
        assert_eq!(characteristics.toughness.unwrap().get(), 2);
        let zombie = game
            .card_pack()
            .catalog()
            .registries
            .subtypes
            .id_for("Zombie")
            .unwrap();
        assert!(
            characteristics.type_line.subtypes.contains(&zombie),
            "printed Zombie subtype"
        );
    }
    tokens.len()
}

#[test]
fn printed_madness_variable_and_ordinary_resolve_in_independent_roots() {
    let pending = at_madness_variable();
    // A forged Madness trigger capturing a different public object must not
    // authenticate a cross-player cast of the exiled card.
    let forged = root_with_graph(&pending, A, |graph| {
        let other = graph.battlefield[0].handle;
        let trigger = graph
            .stack
            .last_mut()
            .unwrap()
            .references
            .triggered
            .as_mut()
            .unwrap();
        trigger.captures[0] = vizier_magic_wire::SemanticTriggerCapture::Object(
            vizier_magic_wire::SemanticObjectReference::Present(other),
        );
    });
    assert!(
        forged.is_err(),
        "unrelated captured object cannot grant Madness"
    );
    let forged_range = root_with_graph(&pending, A, |graph| {
        graph.pending_variables.as_mut().unwrap().variables[0].maximum = 3_i64.into();
    });
    assert!(
        forged_range.is_err(),
        "a fabricated X range must be rejected"
    );
    view_roundtrip_and_root(&pending, A, "floorboards", "variable chooser");
    view_roundtrip_and_root(&pending, B, "floorboards", "variable nonchooser");
    let choice = pending.pending_variable_decision().expect("chosen X");
    assert_eq!(
        choice.variables[0].maximum.get(),
        2,
        "one black paid for discard, BB reserved for Madness"
    );
    assert!(
        choice.choose_x(3_i64.into()).is_none(),
        "X=3 cannot be paid"
    );
    for x in [0_i64, 2] {
        let mut caster = root(&pending, A).expect("chooser root");
        let choice = caster.pending_variable_decision().unwrap();
        let mut id = caster.pending_command_id().unwrap().0;
        let out = submit(
            &mut caster,
            &mut id,
            A,
            MagicCommand::ChooseVariables {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                variables: vec![VariableSelection {
                    variable: VariableId(0),
                    value: x.into(),
                }],
            },
        );
        finish_payment(&mut caster, &mut id, out);
        for viewer in [A, B] {
            let mut branch = root(&caster, viewer).expect("committed Madness spell root");
            assert_stack_provenance(&branch, true);
            let mut id = 1000;
            resolve(&mut branch, &mut id);
            assert_eq!(
                branch.state().root_instance().players[&A].life.get(),
                20 + x
            );
            assert_eq!(token_count(&branch), usize::try_from(x).unwrap());
            for observer in [A, B] {
                root(&branch, observer).expect("resolved root");
            }
        }
    }
    let (mut ordinary, mut id) = game(false);
    let floor = object_in(&ordinary, Some(A), ZoneKind::Hand, FLOOR);
    let out = submit(
        &mut ordinary,
        &mut id,
        A,
        MagicCommand::CastSpell { object: floor },
    );
    finish_payment(&mut ordinary, &mut id, out);
    for viewer in [A, B] {
        let mut branch = root(&ordinary, viewer).expect("ordinary spell root");
        assert_stack_provenance(&branch, false);
        let mut id = 2000;
        resolve(&mut branch, &mut id);
        assert_eq!(branch.state().root_instance().players[&A].life.get(), 23);
        assert_eq!(token_count(&branch), 3);
    }
}
