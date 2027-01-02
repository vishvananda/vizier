use crate::first_token::{
    A, AURA, AXE, B, BEAR, PROCESSION, answer, attach, branches, create, game, tokens,
};
use crate::knight::{root, root_with_graph};
use vizier_magic_wire::{MagicOutcome, ViewerProjection};

const SOURCE: &str = include_str!("moonlit_meditation.jsonl");

#[test]
fn copies_a_noncreature_artifact_or_keeps_the_soldiers() {
    branches(SOURCE, AURA, AXE);
}

#[test]
fn copies_a_creature_without_its_counter_or_tapped_state() {
    branches(SOURCE, AURA, BEAR);
}

#[test]
fn doubling_and_optional_copy_use_one_creation_in_either_order() {
    let mut game = game(SOURCE, AURA, true);
    let mut id = 100;
    attach(&mut game, &mut id, AURA, AXE);
    let MagicOutcome::SuspendedReplacement(choice) = create(&mut game, &mut id, A) else {
        panic!("the two rules can be ordered");
    };
    assert_eq!(choice.options.len(), 2);
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(A, 7),
            A,
            &choice.choose(0).unwrap()
        )
        .is_err()
    );
    let mut copied = root(&game, A).unwrap();
    assert!(matches!(
        answer(&mut copied, Some(AURA)),
        MagicOutcome::Committed(_)
    ));
    tokens(&copied, A, Some(AXE), 4);
    assert!(matches!(
        answer(&mut game, Some(PROCESSION)),
        MagicOutcome::SuspendedReplacement(_)
    ));
    assert!(
        root_with_graph(&game, A, |graph| {
            graph
                .pending_life_gain_replacement
                .as_mut()
                .unwrap()
                .prior
                .clear();
        })
        .is_err()
    );
    for selected in [None, Some(AURA)] {
        let mut copy = root(&game, A).unwrap();
        assert!(matches!(
            answer(&mut copy, selected),
            MagicOutcome::Committed(_)
        ));
        for viewer in [A, B] {
            let after = root(&copy, viewer).unwrap();
            tokens(&after, A, selected.map(|_| AXE), 4);
        }
    }
}

#[test]
fn predicate_is_rechecked_after_copying_a_noncreature() {
    const VISITATION: &str = "5917216f-5b42-41fa-8976-401bdbeb782e";
    let mut game = crate::first_token::with_change(SOURCE, AURA, Some(VISITATION));
    let mut id = 100;
    attach(&mut game, &mut id, AURA, AXE);
    let MagicOutcome::SuspendedReplacement(initial) = create(&mut game, &mut id, A) else {
        panic!("creature tokens can be changed by either rule");
    };
    assert_eq!(initial.options.len(), 2);
    let mut first = root(&game, A).unwrap();
    assert!(matches!(
        answer(&mut first, Some(AURA)),
        MagicOutcome::Committed(_)
    ));
    for viewer in [A, B] {
        tokens(&root(&first, viewer).unwrap(), A, Some(AXE), 2);
    }
    let MagicOutcome::SuspendedReplacement(second) = answer(&mut game, Some(VISITATION)) else {
        panic!("the creator can copy instead of making Angels");
    };
    assert_eq!(second.options.len(), 1);
    let mut other = root(&game, A).unwrap();
    assert!(matches!(
        answer(&mut other, Some(AURA)),
        MagicOutcome::Committed(_)
    ));
    tokens(&other, A, Some(AXE), 2);
    assert!(matches!(
        answer(&mut game, None),
        MagicOutcome::Committed(_)
    ));
    for viewer in [A, B] {
        let after = root(&game, viewer).unwrap();
        let mut angels = 0;
        for (id, object) in after.state().active_flow_context().unwrap().objects() {
            if object.is_token() {
                let values = after.current_characteristics(id).unwrap();
                assert_eq!(values.power.unwrap().get(), 4);
                assert_eq!(values.toughness.unwrap().get(), 4);
                angels += 1;
            }
        }
        assert_eq!(angels, 2);
    }
}

#[test]
fn populate_retains_the_chosen_token_before_replacing_its_copy() {
    use crate::common::{advance_quietly, issued, pass};
    use vizier_magic_wire::state::PhaseKind;

    const DEFENSES: &str = "04046ae4-5c51-434b-930c-f3b1d348bf4b";
    let mut game = crate::first_token::with_spell(SOURCE, AURA, None, Some(DEFENSES));
    let mut id = 100;
    // The one blue source stays untapped for the Aura.
    crate::knight::tap_mana(&mut game, &mut id, A, crate::first_token::PLAINS, 2);
    assert!(matches!(
        create(&mut game, &mut id, A),
        MagicOutcome::Committed(_)
    ));
    attach(&mut game, &mut id, AURA, AXE);
    for _ in 0..80 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.normal_turn_player == B
            && flow.flow().turn.phase == PhaseKind::PrecombatMain
        {
            break;
        }
        assert!(matches!(
            advance_quietly(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = crate::first_token::cast_and_pass(&mut game, &mut id, A, DEFENSES);
    assert!(matches!(
        outcome,
        MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
    ));
    let choice = game.pending_object_choice_decision().unwrap();
    assert_eq!(choice.candidates.len(), 2);
    let command = choice.choose(choice.candidates[0]).unwrap();
    let mut next = game.pending_command_id().unwrap().0;
    let answer_token = issued(&mut game, &mut next, A, &command);
    assert!(matches!(
        answer_token,
        MagicOutcome::SuspendedReplacement(_)
    ));
    tokens(&game, A, None, 2);
    assert!(
        root_with_graph(&game, A, |graph| {
            graph
                .pending_life_gain_replacement
                .as_mut()
                .unwrap()
                .token_input = None;
        })
        .is_err()
    );
    assert!(
        root_with_graph(&game, A, |graph| {
            graph
                .pending_life_gain_replacement
                .as_mut()
                .unwrap()
                .populate_remaining += 1;
        })
        .is_err()
    );
    for selected in [None, Some(AURA)] {
        let mut rebuilt = root(&game, A).unwrap();
        let mut native = game.clone();
        for current in [&mut rebuilt, &mut native] {
            assert!(matches!(
                answer(current, selected),
                MagicOutcome::Committed(_)
            ));
            for viewer in [A, B] {
                let after = root(current, viewer).unwrap();
                let mut powers = after
                    .state()
                    .active_flow_context()
                    .unwrap()
                    .objects()
                    .filter(|(_, object)| object.is_token())
                    .map(|(id, _)| {
                        after
                            .current_characteristics(id)
                            .unwrap()
                            .power
                            .map(vizier_core::CheckedI64::get)
                    })
                    .collect::<Vec<_>>();
                powers.sort();
                assert_eq!(powers, [selected.is_none().then_some(1), Some(1), Some(1)]);
            }
        }
    }
}

#[test]
fn copying_a_creature_makes_a_clue_creation_match_the_creature_rule() {
    use crate::common::pass;
    const INSPECTOR: &str = "caa02547-66e3-4e27-a2d3-5e94f3e7a069";
    const VISITATION: &str = "5917216f-5b42-41fa-8976-401bdbeb782e";
    let mut game = crate::first_token::with_spell(SOURCE, AURA, Some(VISITATION), Some(INSPECTOR));
    let mut id = 100;
    attach(&mut game, &mut id, AURA, BEAR);
    assert!(matches!(
        crate::first_token::cast_and_pass(&mut game, &mut id, A, INSPECTOR),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let MagicOutcome::SuspendedReplacement(choice) = pass(&mut game, &mut id) else {
        panic!("investigating proposes a Clue");
    };
    assert_eq!(choice.options.len(), 1);
    assert_eq!(
        choice.options[0].kind,
        vizier_magic_wire::ReplacementChoiceKind::CopyAttachedTokens
    );
    for selected in [None, Some(AURA)] {
        let mut restored = root(&game, A).unwrap();
        assert!(matches!(
            answer(&mut restored, selected),
            MagicOutcome::Committed(_)
        ));
        for viewer in [A, B] {
            let after = root(&restored, viewer).unwrap();
            let powers = after
                .state()
                .active_flow_context()
                .unwrap()
                .objects()
                .filter(|(_, object)| object.is_token())
                .map(|(id, _)| {
                    after
                        .current_characteristics(id)
                        .unwrap()
                        .power
                        .map(vizier_core::CheckedI64::get)
                })
                .collect::<Vec<_>>();
            assert_eq!(powers, [selected.map(|_| 4)]);
        }
    }
}
