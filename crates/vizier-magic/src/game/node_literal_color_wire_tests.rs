//! Wire replay for both spell and permanent targets of a literal color effect.
use super::{A, B, BLUE, LAND, RED, TARGET, ability_source, mixed_source};
use crate::game::hand_discard_player_view_tests::{submit, wire_pack};
#[path = "node_literal_color_wire_helpers.rs"]
mod wire_helpers;
use vizier_content_magic::ManaColor;
use vizier_core::MatchId;
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};
use wire_helpers::{commit, commit_issued, enter_main, finish_turn, object_in, resolve, roots};

#[test]
fn mixed_target_color_wire_views_and_roots() {
    let pack = wire_pack(&mixed_source());
    for spell_target in [false, true] {
        let place = |oracle, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let cards = vec![
            place(BLUE, A, ZoneKind::Hand),
            place(
                TARGET,
                A,
                if spell_target {
                    ZoneKind::Hand
                } else {
                    ZoneKind::Battlefield
                },
            ),
            place(LAND, A, ZoneKind::Library),
            place(LAND, B, ZoneKind::Library),
        ];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([123; 16]),
            [123; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut id = 1;
        enter_main(&mut engine, &mut id);
        if spell_target {
            let creature = object_in(&engine, Some(A), ZoneKind::Hand, TARGET);
            commit(
                &mut engine,
                &mut id,
                A,
                MagicCommand::CastSpell { object: creature },
            );
        }
        let target = object_in(
            &engine,
            None,
            if spell_target {
                ZoneKind::Stack
            } else {
                ZoneKind::Battlefield
            },
            TARGET,
        );
        let blue = object_in(&engine, Some(A), ZoneKind::Hand, BLUE);
        let MagicOutcome::Suspended(decision) = submit(
            &mut engine,
            &mut id,
            A,
            MagicCommand::CastSpell { object: blue },
        ) else {
            panic!("target decision")
        };
        roots(&engine, "target decision");
        assert!(decision.choose_single(Target::Player(B)).is_none());
        let choice = decision.choose_single(Target::Object(target)).unwrap();
        commit_issued(&mut engine, &mut id, A, &choice);
        roots(&engine, "target selected");
        resolve(&mut engine, &mut id);
        assert_eq!(
            engine
                .current_characteristics(target)
                .unwrap()
                .colors
                .bits(),
            ManaColor::Blue.runtime_bit()
        );
        roots(&engine, "color applied");
        if spell_target {
            resolve(&mut engine, &mut id);
        }
        let permanent = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
        assert_eq!(
            engine
                .current_characteristics(permanent)
                .unwrap()
                .colors
                .bits(),
            ManaColor::Blue.runtime_bit()
        );
        roots(&engine, "permanent successor");
        finish_turn(&mut engine, &mut id);
        assert_eq!(
            engine
                .current_characteristics(permanent)
                .unwrap()
                .colors
                .bits(),
            0
        );
        roots(&engine, "effect expired");
    }
}

/// Wire-side engine types are distinct from the parent unit-test engine.
/// Exercise the same source-departure boundaries without crossing that type boundary.
#[test]
fn mixed_target_color_ability_source_departure_wire_views_and_roots() {
    let pack = wire_pack(&ability_source());
    let place = |oracle, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(BLUE, A, ZoneKind::Battlefield),
        place(RED, A, ZoneKind::Hand),
        place(TARGET, B, ZoneKind::Battlefield),
        place(LAND, A, ZoneKind::Library),
        place(LAND, B, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([124; 16]),
        [124; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    enter_main(&mut engine, &mut id);
    let source = object_in(&engine, None, ZoneKind::Battlefield, BLUE);
    let target = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
    let outcome = submit(
        &mut engine,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: vizier_magic_wire::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target choice")
    };
    roots(&engine, "ability target choice");
    let choice = decision.choose_single(Target::Object(target)).unwrap();
    commit_issued(&mut engine, &mut id, A, &choice);
    let destroy = object_in(&engine, Some(A), ZoneKind::Hand, RED);
    let MagicOutcome::Suspended(decision) = submit(
        &mut engine,
        &mut id,
        A,
        MagicCommand::CastSpell { object: destroy },
    ) else {
        panic!("destroy target choice")
    };
    let choice = decision.choose_single(Target::Object(source)).unwrap();
    commit_issued(&mut engine, &mut id, A, &choice);
    resolve(&mut engine, &mut id);
    assert!(
        engine
            .state()
            .active_objects()
            .all(|(object, _)| object != source)
    );
    roots(&engine, "ability source departed");
    resolve(&mut engine, &mut id);
    assert_eq!(
        engine
            .current_characteristics(target)
            .unwrap()
            .colors
            .bits(),
        ManaColor::Blue.runtime_bit()
    );
    roots(&engine, "ability resolved after source departure");
}
