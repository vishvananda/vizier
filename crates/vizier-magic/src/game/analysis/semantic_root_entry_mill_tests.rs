//! A public graveyard choice retains no knowledge of the library milling prefix.
use super::library_inspection::{answer, assert_parity, graph_and_bindings, independent};
use super::projected_view;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    CardPack, HypotheticalPosition, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup,
};
use vizier_core::{MatchId, PlayerId};

fn pending(hidden_twin: bool) -> MagicEngine {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/entry-mill-recovery.jsonl"
    ));
    let pack = CardPack::from_json_lines(source).expect("generic recovering mill pack");
    let hidden = if hidden_twin {
        "Generic Hidden Twin"
    } else {
        "Generic Filler"
    };
    let cards = [
        ("Generic Recovering Miller", PlayerId(1), ZoneKind::Hand),
        ("Generic Land", PlayerId(1), ZoneKind::Graveyard),
        ("Generic Land", PlayerId(2), ZoneKind::Graveyard),
        (hidden, PlayerId(1), ZoneKind::Library),
        ("Generic Filler", PlayerId(1), ZoneKind::Library),
        ("Generic Filler", PlayerId(1), ZoneKind::Library),
        ("Generic Land", PlayerId(1), ZoneKind::Library),
        (hidden, PlayerId(2), ZoneKind::Library),
    ]
    .map(|(name, owner, zone)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([211; 16]),
        [212; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    projected_view(&engine, PlayerId(1));
    projected_view(&engine, PlayerId(2));
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    for _ in 0..8 {
        if engine.pending_object_group_decision().is_some() {
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
                    .len(),
                1
            );
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                    .len(),
                4
            );
            let restored = MagicEngine::from_serialization_record(
                engine.card_pack().clone(),
                engine.serialization_record(),
            )
            .expect("pending checkpoint");
            assert_eq!(
                restored.serialization_record(),
                engine.serialization_record()
            );
            return engine;
        }
        let outcome = driver.pass_holder(&mut engine);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("recovering mill did not suspend");
}

pub(super) fn entry_mill_choice_roots_preserve_new_old_and_decline() {
    let engine = pending(false);
    let twin = pending(true);
    let (graph, bindings) = graph_and_bindings(&engine);
    assert_eq!(
        graph,
        graph_and_bindings(&twin).0,
        "unmilled cards remain private"
    );
    let choice = graph.pending_object_group.as_ref().expect("land choice");
    assert_eq!((choice.minimum, choice.maximum), (0, 1));
    assert_eq!(choice.candidates.len(), 2, "old and newly milled lands");
    assert!(choice.inspected.is_empty());
    assert!(graph.visible_library.is_empty());
    let opponent = projected_view(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending_object_group.is_none());
    assert!(opponent.recipient().graph().visible_library.is_empty());
    let native = HypotheticalPosition::new(engine.clone(), 1, bindings);
    let root = independent(&engine, &graph);
    assert_eq!(
        native.pending_answers(64).unwrap(),
        root.pending_answers(64).unwrap()
    );
    for selected in [
        vec![],
        vec![choice.candidates[0]],
        vec![choice.candidates[1]],
    ] {
        let recovered = usize::from(!selected.is_empty());
        let actual = answer(&native, &graph, selected.clone());
        let rebuilt = answer(&root, &graph, selected);
        assert_parity(&actual, &rebuilt);
        assert_eq!(
            rebuilt
                .engine
                .objects_in(
                    rebuilt
                        .engine
                        .location(ZoneKind::Library, Some(PlayerId(1)))
                )
                .len(),
            1 + recovered
        );
        assert_eq!(
            rebuilt
                .engine
                .objects_in(
                    rebuilt
                        .engine
                        .location(ZoneKind::Graveyard, Some(PlayerId(1)))
                )
                .len(),
            4 - recovered
        );
        assert!(rebuilt.engine.stack_objects().is_empty());
        projected_view(&rebuilt.engine, PlayerId(1));
        projected_view(&rebuilt.engine, PlayerId(2));
    }
}
