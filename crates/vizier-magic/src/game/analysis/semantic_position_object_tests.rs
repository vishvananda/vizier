use super::*;
use crate::{SemanticDecisionKind, SimulationActionKind};

fn advance(
    position: &SemanticPosition,
    player: PlayerId,
    kind: SimulationActionKind,
) -> SemanticPosition {
    let SemanticTransition::Complete { position, .. } = position
        .fork_after(&SimulationAction { player, kind }, 4096)
        .unwrap()
    else {
        panic!("work limit")
    };
    *position
}

fn cast(
    position: &SemanticPosition,
    definition: vizier_content_magic::CardDefId,
) -> SemanticPosition {
    let context = position.context(PlayerId(1)).unwrap();
    let handle = hand(context)
        .into_iter()
        .find(|handle| {
            position
                .position
                .engine
                .card_definition(context.object(*handle).unwrap())
                == Some(definition)
        })
        .unwrap();
    let position = advance(position, PlayerId(1), SimulationActionKind::Cast(handle));
    let position = advance(&position, PlayerId(1), SimulationActionKind::Pass);
    advance(&position, PlayerId(2), SimulationActionKind::Pass)
}

fn pending() -> SemanticPosition {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/object-decisions.jsonl"
    )))
    .unwrap();
    let spell = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000941")
        .unwrap();
    let rock = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000967")
        .unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([74; 16]),
        [74; 32],
        pack,
        [
            (PlayerId(1), vec![rock, spell, rock, rock]),
            (PlayerId(2), vec![rock; 4]),
        ],
        3,
    )
    .unwrap();
    let position = HypotheticalPosition::new(engine, 74, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    let position = cast(&position, rock);
    let position = cast(&position, rock);
    cast(&position, spell)
}

#[test]
fn semantic_object_answers_resume_sacrifice_then_library_selection() {
    let position = pending();
    let request = position
        .observe(PlayerId(1))
        .unwrap()
        .object_choice
        .as_ref()
        .unwrap();
    assert_eq!(request.candidates.len(), 2);
    let answers = position.pending_answers(1024).unwrap();
    assert!(answers.complete);
    // The two rocks are alike, so sacrificing either is one answer.
    assert_eq!(answers.choices.len(), 1);
    for answer in &answers.choices {
        let SemanticTransition::Complete {
            position: searching,
            ..
        } = position.fork_after_answer(answer, 4096).unwrap()
        else {
            panic!("work limit")
        };
        let request = searching
            .observe(PlayerId(1))
            .unwrap()
            .object_choice
            .as_ref()
            .unwrap();
        assert_eq!(request.candidates.len(), 1);
        let answers = searching.pending_answers(1024).unwrap();
        assert!(answers.complete);
        assert!(request.cancelable, "filtered search may fail to find");
        assert_eq!(answers.choices.len(), 2);
        assert!(
            answers
                .choices
                .iter()
                .any(|answer| matches!(answer.kind, SemanticDecisionKind::CancelObject))
        );
        for answer in &answers.choices {
            let found = match &answer.kind {
                SemanticDecisionKind::Object(_) => true,
                SemanticDecisionKind::CancelObject => false,
                kind => panic!("unexpected library answer: {kind:?}"),
            };
            let SemanticTransition::Complete {
                position: finished, ..
            } = searching.fork_after_answer(answer, 4096).unwrap()
            else {
                panic!("work limit")
            };
            let view = finished.observe(PlayerId(1)).unwrap();
            assert!(view.object_choice.is_none());
            assert!(view.stack.is_empty());
            assert_eq!(view.battlefield.len(), if found { 2 } else { 1 });
            let player = view
                .players
                .iter()
                .find(|player| player.id == PlayerId(1))
                .unwrap();
            assert_eq!(player.library_size, u32::from(!found));
            assert_eq!(player.graveyard.len(), 2);
        }
    }
    assert_eq!(position.observe(PlayerId(1)).unwrap().battlefield.len(), 2);
}

#[test]
fn semantic_object_prefixes_ignore_candidate_order_and_local_fences() {
    let position = pending();
    let mut first =
        Context::from_engine(&position.position.engine, &BTreeMap::new(), PlayerId(1)).unwrap();
    let mut second =
        Context::from_engine(&position.position.engine, &BTreeMap::new(), PlayerId(1)).unwrap();
    let request = second.view.object_choice.as_mut().unwrap();
    request.candidates.reverse();
    request.id = vizier_core::DecisionId(3000);
    request.revision = vizier_core::StateRevision(9000);
    for limit in [0, 1, 2, 1024] {
        assert_eq!(
            crate::game::analysis::semantic_choices::answers(&first, limit).unwrap(),
            crate::game::analysis::semantic_choices::answers(&second, limit).unwrap()
        );
    }
    // Synthetic cancellation contracts test enumeration/fence binding only;
    // this mandatory spell's real request remains non-cancelable.
    first.view.object_choice.as_mut().unwrap().cancelable = true;
    let answer = crate::game::analysis::semantic_choices::answers(&first, 1).unwrap();
    assert!(!answer.complete);
    assert!(matches!(
        answer.choices[0].kind,
        SemanticDecisionKind::CancelObject
    ));
    assert!(matches!(
        crate::game::analysis::semantic_choices::command(&first, &answer.choices[0]).unwrap(),
        MagicCommand::DecisionCancellation { .. }
    ));
    assert!(
        !position
            .observe(PlayerId(1))
            .unwrap()
            .object_choice
            .as_ref()
            .unwrap()
            .cancelable
    );
}
