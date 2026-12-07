use super::shares_top;
use crate::game::knowledge::{self, ObjectKnowledgeSpec};
use crate::state::{KnowledgeMask, ObjectReference, RuleTag, RulesSource, ZoneKind};
use crate::{
    CardPack, CommandOrigin, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

pub(super) fn creature_type_comparison_and_look_reveal_visibility_are_distinct() {
    let cards = r#"{"oracle_id":"00000000-0000-4000-8000-000000009301","name":"Generic Type Source","layout":"normal","type_line":"Artifact Creature — Wizard Equipment","power":"1","toughness":"2","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000009302","name":"Generic Shared Creature","layout":"normal","type_line":"Creature — Goblin Wizard","power":"2","toughness":"2","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000009303","name":"Generic Shared Kindred","layout":"normal","type_line":"Kindred Enchantment — Wizard","oracle_text":"When this enchantment enters, you gain 1 life."}
{"oracle_id":"00000000-0000-4000-8000-000000009304","name":"Generic Shared Noncreature Subtype","layout":"normal","type_line":"Artifact — Equipment","oracle_text":"{T}: Add {C}."}"#;
    let pack = CardPack::from_json_lines(cards).unwrap();
    for (name, expected) in [
        ("Generic Shared Creature", true),
        ("Generic Shared Kindred", true),
        ("Generic Shared Noncreature Subtype", false),
    ] {
        let card = |name, zone| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut engine = MagicEngine::new_puzzle(
            MatchId([219; 16]),
            [118; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    card("Generic Type Source", ZoneKind::Battlefield),
                    card(name, ZoneKind::Library),
                ],
            },
        )
        .unwrap();
        let library = engine.location(ZoneKind::Library, Some(PlayerId(1)));
        let top = engine.objects_in(library)[0];
        let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
        assert_eq!(
            shares_top(
                engine.rules_query(),
                &ObjectReference::Live(source),
                PlayerId(1)
            ),
            Some(expected)
        );
        for viewer in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                engine.rules_query().object_knowledge(viewer, top),
                KnowledgeMask(0)
            );
        }
        let initial = engine.state.clone();
        let cause = RulesSource::Rule(RuleTag(939));
        let look = crate::game::library_inspection::mutations(
            engine.rules_query(),
            &cause,
            PlayerId(1),
            PlayerId(1),
            1,
        )
        .unwrap();
        commit(&mut engine, &cause, look, 1);
        assert_eq!(
            engine.rules_query().object_knowledge(PlayerId(1), top),
            ObjectKnowledgeSpec::SELECTED_POSITION.facts
        );
        assert_eq!(
            engine.rules_query().object_knowledge(PlayerId(2), top),
            KnowledgeMask(0)
        );
        let reveal = knowledge::objects_mutations(
            engine.rules_query(),
            &cause,
            &[PlayerId(1), PlayerId(2)],
            &[top],
        )
        .unwrap();
        commit(&mut engine, &cause, reveal, 2);
        for viewer in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                engine.rules_query().object_knowledge(viewer, top),
                KnowledgeMask::ALL
            );
        }
        assert_eq!(engine.objects_in(library), [top]);
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).unwrap(),
            engine.state
        );
    }
}

fn commit(
    engine: &mut MagicEngine,
    source: &RulesSource,
    events: Vec<crate::state::MagicEventKind>,
    command: u64,
) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(meta, source.clone(), events),
        MagicOutcome::Committed(_)
    ));
}
