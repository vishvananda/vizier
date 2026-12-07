//! Chosen hand cards stay private until the typed reveal commits.
use super::{projected_view, truth, try_projected_view_with_projection};
use crate::state::ZoneKind;
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
    ViewerProjection,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

fn scene() -> MagicEngine {
    let cards = [
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008101","name":"Generic Revealer","layout":"normal","type_line":"Sorcery","mana_cost":"{1}{G}","oracle_text":"Chroma — Reveal any number of cards in your hand. You gain 2 life for each green mana symbol in those cards' mana costs.","keywords":["Chroma"]}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008102","name":"Generic Double Green","layout":"normal","type_line":"Creature","mana_cost":"{G}{G}","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008103","name":"Generic Single Green","layout":"normal","type_line":"Creature","mana_cost":"{G}","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008104","name":"Generic Unrevealed Green","layout":"normal","type_line":"Creature","mana_cost":"{G}{G}{G}{G}{G}","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008105","name":"Generic Mana Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}),
    ];
    let pack = CardPack::from_json_lines(
        &cards
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let rows = [
        ("Generic Revealer", PlayerId(1), ZoneKind::Hand),
        ("Generic Double Green", PlayerId(1), ZoneKind::Hand),
        ("Generic Single Green", PlayerId(1), ZoneKind::Hand),
        ("Generic Unrevealed Green", PlayerId(1), ZoneKind::Hand),
        ("Generic Unrevealed Green", PlayerId(2), ZoneKind::Hand),
        ("Generic Mana Land", PlayerId(1), ZoneKind::Battlefield),
        ("Generic Mana Land", PlayerId(1), ZoneKind::Battlefield),
    ];
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: rows
            .into_iter()
            .map(|(name, owner, zone)| PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
    };
    MagicEngine::new_puzzle(MatchId([93; 16]), [1; 32], pack, &setup).unwrap()
}

fn issued(
    engine: &mut MagicEngine,
    projection: &mut ViewerProjection,
    command: &MagicCommand,
    id: u64,
) -> MagicOutcome {
    let action = engine
        .player_view_action_for_command(projection, projection.viewer(), command)
        .unwrap_or_else(|error| panic!("issued {command:?}: {error:?}"));
    let (meta, command) = engine
        .player_view_dispatch(
            projection,
            &action,
            ActorId(100 + u64::from(projection.viewer().0)),
            ClientCommandId(id),
        )
        .unwrap();
    engine.submit(meta, command)
}

fn prove(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let _view = projected_view(engine, viewer);
        let graph = &engine.semantic_reference_graph(viewer).unwrap();
        if graph.pending && viewer == PlayerId(2) {
            assert!(graph.pending_payment.is_none());
            assert!(graph.pending_object_group.is_none());
            assert!(
                MagicEngine::from_semantic_graph(
                    MatchId([94; 16]),
                    [2; 32],
                    engine.pack.clone(),
                    graph,
                    &truth(engine, graph)
                )
                .is_err()
            );
            continue;
        }
        let root=MagicEngine::from_semantic_graph(MatchId([94;16]),[2;32],engine.pack.clone(),graph,&truth(engine,graph)).unwrap_or_else(|error| panic!("independent chroma recipient root {viewer:?}: {error:?}; pending={} payment={} group={} stack={}",graph.pending,graph.pending_payment.is_some(),graph.pending_object_group.is_some(),graph.stack.len()));
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), *graph);
    }
}

pub(super) fn selected_reveal_binds_recipient_handles_and_rebuilds() {
    for empty in [false, true] {
        let mut engine = scene();
        let mut projections = [
            ViewerProjection::for_player_view(PlayerId(1), 7),
            ViewerProjection::for_player_view(PlayerId(2), 7),
        ];
        prove(&engine);
        let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
        for (i, viewer) in [PlayerId(1), PlayerId(2)].into_iter().enumerate() {
            try_projected_view_with_projection(&engine, viewer, &mut projections[i]).unwrap();
        }
        let MagicOutcome::SuspendedPayment(payment) = issued(
            &mut engine,
            &mut projections[0],
            &MagicCommand::CastSpell { object: spell },
            1,
        ) else {
            panic!("cast payment");
        };
        prove(&engine);
        try_projected_view_with_projection(&engine, PlayerId(1), &mut projections[0]).unwrap();
        let sources = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .map(|source| crate::ManaAbilityActivation {
                source: *source,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            })
            .collect();
        assert!(matches!(
            issued(
                &mut engine,
                &mut projections[0],
                &MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::Pay(crate::PaymentSelection {
                        sources,
                        ..Default::default()
                    })
                },
                1
            ),
            MagicOutcome::Committed(_)
        ));
        prove(&engine);
        for (i, viewer) in [PlayerId(1), PlayerId(2)].into_iter().enumerate() {
            try_projected_view_with_projection(&engine, viewer, &mut projections[i]).unwrap();
            let outcome = issued(
                &mut engine,
                &mut projections[i],
                &MagicCommand::PassPriority,
                2 + i as u64,
            );
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
                ),
                "{outcome:?}"
            );
        }
        prove(&engine);
        let choice = engine.pending_object_group_decision().unwrap();
        assert_eq!((choice.minimum, choice.maximum), (0, 3));
        let selected = if empty {
            vec![]
        } else {
            choice.candidates[..2].to_vec()
        };
        let command = MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: selected,
        };
        try_projected_view_with_projection(&engine, PlayerId(1), &mut projections[0]).unwrap();
        let stale = engine
            .player_view_action_for_command(&mut projections[0], PlayerId(1), &command)
            .unwrap();
        assert!(matches!(
            issued(&mut engine, &mut projections[0], &command, 3),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(
            engine.active_game().players[&PlayerId(1)].life.get(),
            if empty { 20 } else { 26 }
        );
        prove(&engine);
        assert!(
            engine
                .player_view_dispatch(
                    &mut projections[0],
                    &stale,
                    ActorId(101),
                    ClientCommandId(4)
                )
                .is_err()
        );
    }
}
