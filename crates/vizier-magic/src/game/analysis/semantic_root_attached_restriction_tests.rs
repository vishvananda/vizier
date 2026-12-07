//! Static special-action selections are public facts, not a copied VM cursor.
use super::{
    choice_futures::every_answer, projected_view, truth, try_projected_view_with_projection,
};
use crate::game::attached_restriction_ignore_tests::{fixture, ignore_action};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, MagicOutcome, SemanticObjectChoiceOrigin};
use vizier_core::{MatchId, PlayerId};

pub(super) fn static_restriction_payments_restore_each_prefix_and_refuse_forgery() {
    for sacrifice in [false, true] {
        let (mut engine, mut driver, _, aura) = fixture(sacrifice, ZoneKind::Battlefield);
        let activation = ignore_action(&engine, aura);
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility { activation },
            String::new(),
        );
        assert!(matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)));
        let graph = projected_view(&engine, PlayerId(1))
            .recipient()
            .graph()
            .clone();
        let hypothesis = truth(&engine, &graph);
        for mutation in 0..7 {
            let mut forged = graph.clone();
            let pending = forged.pending_object_choice.as_mut().unwrap();
            match mutation {
                0 => pending.command_player = PlayerId(2),
                1 => pending.decision_player = PlayerId(2),
                2 => {
                    let crate::SemanticPendingSubject::ActivatedAbility {
                        ability_ordinal, ..
                    } = &mut pending.subject
                    else {
                        panic!("static action");
                    };
                    *ability_ordinal += 1;
                }
                3 => {
                    pending.candidates.pop();
                }
                4 => pending.candidates.push(pending.candidates[0]),
                5 => pending.chosen = vec![pending.candidates[0]; 2],
                6 => pending.origin = SemanticObjectChoiceOrigin::EvaluatedSource,
                _ => unreachable!(),
            }
            assert!(
                MagicEngine::from_semantic_graph(
                    MatchId([151; 16]),
                    [151; 32],
                    engine.pack.clone(),
                    &forged,
                    &hypothesis,
                )
                .is_err(),
                "forged prefix {mutation}, sacrifice={sacrifice}"
            );
        }
        for _ in 0..if sacrifice { 1 } else { 3 } {
            let other = projected_view(&engine, PlayerId(2));
            assert!(other.recipient().graph().pending_object_choice.is_none());
            // Each equivalent graveyard card is one semantic answer; the
            // sacrifice offers the host and the other controlled permanent.
            let mut projection = crate::ViewerProjection::for_player_view(PlayerId(1), 7);
            let objects = engine
                .state
                .objects()
                .iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>();
            for object in objects.into_iter().rev() {
                projection.handle(object);
            }
            try_projected_view_with_projection(&engine, PlayerId(1), &mut projection)
                .expect("retained handles do not change the candidate order contract");
            every_answer(&engine, PlayerId(1), if sacrifice { 2 } else { 1 });
            let choice = engine.pending_object_choice_decision().unwrap();
            let outcome = driver.submit(
                &mut engine,
                PlayerId(1),
                choice.choose(choice.candidates[0]).unwrap(),
                String::new(),
            );
            assert!(matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ));
            driver.checkpoint(&engine);
        }
        assert!(engine.in_flight.is_none());
        for player in [PlayerId(1), PlayerId(2)] {
            let graph = projected_view(&engine, player).recipient().graph().clone();
            MagicEngine::from_semantic_graph(
                MatchId([152; 16]),
                [152; 32],
                engine.pack.clone(),
                &graph,
                &truth(&engine, &graph),
            )
            .expect("paid exception remains reconstructible for either recipient");
        }
    }
}
