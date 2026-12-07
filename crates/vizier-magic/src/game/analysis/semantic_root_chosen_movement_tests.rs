//! A committed chosen return survives recipient reconstruction at surveil.
use super::library_inspection::{answer, assert_parity, graph_and_bindings};
use crate::game::analysis::simulation_actions::Context;
use std::collections::BTreeMap;

pub(super) fn chosen_return_surveil_rebuilds_without_repeating_the_return() {
    crate::game::resolution_evaluation::exercise_chosen_movement(|engine| {
        let resolving = engine
            .active_flow()
            .stack
            .live_resolving()
            .expect("ability");
        let ability = engine
            .rules_query()
            .resolution_ability(resolving)
            .expect("resolving ability")
            .into_owned();
        assert!(
            crate::game::analysis::semantic_announcement_visibility::public_trigger_selection(
                engine, &ability,
            )
        );
        let mut forged = ability.clone();
        forged.choices.ordered_objects.clear();
        assert!(
            !crate::game::analysis::semantic_announcement_visibility::public_trigger_selection(
                engine, &forged,
            )
        );
        let (graph, bindings) = graph_and_bindings(engine);
        let choice = graph.pending_object_group.as_ref().expect("surveil");
        let native = crate::HypotheticalPosition::new(engine.clone(), 1, bindings);
        let view = super::projected_view(engine, graph.viewer);
        // The other recipient also exports successfully while the chooser looks.
        super::projected_view(engine, vizier_core::PlayerId(2));
        let decks = engine
            .participating_players()
            .into_iter()
            .map(|owner| {
                let cards = engine
                    .state
                    .objects()
                    .iter()
                    .filter_map(|(object, _)| {
                        (engine.owner(object) == Some(owner))
                            .then(|| engine.card_definition(object))
                            .flatten()
                    })
                    .collect::<Vec<_>>();
                (owner, cards)
            })
            .collect::<BTreeMap<_, _>>();
        for seed in [[237; 32], [238; 32]] {
            let hypothesis = crate::sample_root_hypothesis(
                engine.card_pack(),
                &graph,
                view.recipient().knowledge(),
                view.recipient().rights(),
                &decks,
                seed,
            )
            .expect("recipient-permitted hypothesis");
            let (root, bindings) = crate::MagicEngine::from_semantic_graph_with_bindings(
                vizier_core::MatchId([239; 16]),
                seed,
                engine.card_pack().clone(),
                &graph,
                &hypothesis,
            )
            .expect("independent chosen-return root");
            let (context, _) =
                Context::semantic_seed(&root, &bindings, graph.viewer).expect("recipient bindings");
            assert_eq!(
                super::super::export(&root, &context).expect("re-export"),
                graph
            );
            let rebuilt = crate::HypotheticalPosition::new(root, 2, bindings);
            assert_eq!(
                native.pending_answers(64).expect("native answers"),
                rebuilt.pending_answers(64).expect("recipient answers"),
            );
            for selected in [Vec::new(), choice.candidates.clone()] {
                let actual = answer(&native, &graph, selected.clone());
                let restored = answer(&rebuilt, &graph, selected);
                assert_parity(&actual, &restored);
                assert!(restored.engine.pending_object_group_decision().is_none());
            }
        }
    });
}
