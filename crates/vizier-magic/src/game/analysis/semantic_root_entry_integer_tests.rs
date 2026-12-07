//! A public resolving effect resumes Read Ahead in an independent recipient.
use super::*;
use crate::game::resolution_evaluation::effect_entry_pending;

#[test]
fn effect_entry_integer_roots_preserve_every_chapter_and_reject_forgery() {
    let (engine, _, _) = effect_entry_pending();
    let chooser = PlayerId(1);
    let graph = projected_view(&engine, chooser).recipient().graph().clone();
    assert!(graph.pending_variables.as_ref().unwrap().effect_entry);
    assert!(
        graph
            .pending_variables
            .as_ref()
            .unwrap()
            .entry_integers
            .is_empty()
    );
    assert!(
        projected_view(&engine, PlayerId(2))
            .recipient()
            .graph()
            .pending_variables
            .is_none()
    );
    for future in choice_futures::every_answer(&engine, chooser, 3) {
        assert!(future.pending_variable_decision().is_none());
        assert_eq!(
            future
                .objects_in(future.location(ZoneKind::Battlefield, None))
                .len(),
            1
        );
    }
    for mutation in 0..5 {
        let mut forged = graph.clone();
        let variables = forged.pending_variables.as_mut().unwrap();
        match mutation {
            0 => variables.entry_integers.push(2.into()),
            1 => variables.variables[0].maximum = 4.into(),
            2 => variables.effect_entry = false,
            3 => variables.decision_player = PlayerId(2),
            4 => variables
                .announcement
                .choices
                .as_mut()
                .unwrap()
                .variables
                .push((crate::state::VariableId(0), 2.into())),
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([72; 16]),
                [72; 32],
                engine.pack.clone(),
                &forged,
                &truth(&engine, &forged),
            )
            .is_err(),
            "forgery {mutation}"
        );
    }
}
