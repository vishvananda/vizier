//! Counter plans preserve interleaved events and replay in both execution modes.
use super::*;
use crate::CardPack;
use crate::game::{ExecutionMode, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{RuleTag, RulesSource};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

pub(in crate::game) fn repeated_counter_changes_preserve_events_and_replay() {
    vizier_engine_testkit::counter::check_ordered_changes();
    let mut results = Vec::new();
    for mode in [ExecutionMode::Checked, ExecutionMode::Production] {
        let pack = CardPack::from_json_lines(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009976","name":"Generic Counter Sequence Fixture","layout":"normal","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#,
        ).unwrap();
        let card = pack
            .id_for_name("Generic Counter Sequence Fixture")
            .unwrap();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"counter-seq-0001"),
            [19; 32],
            pack,
            [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
            1,
        )
        .unwrap();
        engine.set_execution_mode(mode);
        let initial = engine.state.clone();
        let object = engine.state.objects().iter().next().unwrap().1.id;
        let plus = vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag();
        let minus = vizier_content_magic::CounterKind::MinusOneMinusOne.runtime_tag();
        let mut events = Vec::new();
        let changes = [
            (TargetRef::Object(object), plus, 1),
            (TargetRef::Player(PlayerId(1)), plus, 1),
            (TargetRef::Object(object), minus, 2),
            (TargetRef::Object(object), plus, 1),
            (TargetRef::Player(PlayerId(2)), plus, 3),
            (TargetRef::Player(PlayerId(1)), plus, 1),
            (TargetRef::Object(object), plus, -8),
            (TargetRef::Player(PlayerId(1)), plus, -8),
        ];
        for (target, kind, amount) in &changes {
            change_target(engine.rules_query(), target, *kind, *amount, &mut events).unwrap();
        }
        // Include pre-existing proposals before the simultaneous batch. The
        // later changes must use the most recent planned quantity for each kind.
        let mut batched = events[..3].to_vec();
        plan_effect(
            engine.rules_query(),
            &crate::game::evaluator::ProgramEffect::Proposal(
                crate::state::EvaluatedProposal::CounterChangeBatch {
                    changes: changes[3..].to_vec(),
                },
            ),
            &mut batched,
        )
        .unwrap();
        assert_eq!(batched, events);
        let quantities = events
            .iter()
            .map(|event| match event {
                MagicEventKind::ObjectCounterChanged { before, after, .. }
                | MagicEventKind::PlayerCounterChanged { before, after, .. } => {
                    (before.get(), after.get())
                }
                _ => panic!("counter event expected"),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            quantities,
            [
                (0, 1),
                (0, 1),
                (0, 2),
                (1, 2),
                (0, 3),
                (1, 2),
                (2, 0),
                (2, 0)
            ]
        );
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(101),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::Player,
        };
        assert!(matches!(
            engine.commit(meta, RulesSource::Rule(RuleTag(998)), events),
            MagicOutcome::Committed(_)
        ));
        let replay = MagicEngine::production_replay(initial, engine.batches()).unwrap();
        assert_eq!(replay, engine.state);
        assert_eq!(replay.canonical_hash(), engine.state.canonical_hash());
        results.push((engine.state.clone(), engine.batches().to_vec()));
    }
    assert_eq!(results[0], results[1]);
}
