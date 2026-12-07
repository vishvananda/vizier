//! A recipient root conditions a visible random discard without host RNG.

use super::*;
use crate::{PuzzleCard, PuzzleSetup};

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/random-discard-placement.jsonl"
));

fn card(definition: crate::DefinitionId, owner: PlayerId, zone: ZoneKind) -> PuzzleCard {
    PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }
}

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    command_id: u64,
    command: MagicCommand,
) -> MagicOutcome {
    engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command_id),
            actor: ActorId(100 + u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        command,
    )
}

fn pending() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("random pack");
    let random = pack.id_for_name("Random Test").expect("random spell");
    let leng = pack.id_for_name("Library of Leng").expect("Leng");
    let bears = pack.id_for_name("Grizzly Bears").expect("Bears");
    let mut cards = vec![
        card(random, PlayerId(1), ZoneKind::Hand),
        card(leng, PlayerId(2), ZoneKind::Battlefield),
    ];
    cards.extend((0..3).map(|_| card(bears, PlayerId(2), ZoneKind::Hand)));
    for player in [PlayerId(1), PlayerId(2)] {
        cards.extend((0..10).map(|_| card(bears, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("random puzzle");
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let MagicOutcome::Suspended(targets) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("target choice")
    };
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            targets
                .choose_single(Target::Player(PlayerId(2)))
                .expect("target"),
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority),
        MagicOutcome::SuspendedDiscardPlacement(_)
    ));
    engine
}

#[test]
fn random_placement_uses_recipient_observation_and_independent_draws() {
    let engine = pending();
    let viewer = PlayerId(2);
    let view = projected_view(&engine, viewer);
    let presented = view.recipient().graph();
    let choice = presented
        .pending_discard_placement
        .as_ref()
        .expect("continuation");
    assert_eq!(choice.random_count, 2);
    assert!(choice.prior.is_empty());
    assert_eq!(choice.cards.len(), 2);
    assert_eq!(
        view.view()
            .discard_placement
            .as_ref()
            .expect("visible")
            .cards,
        choice
            .cards
            .iter()
            .map(|handle| handle.0)
            .collect::<Vec<_>>()
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("opponent graph");
    assert!(opponent.pending && opponent.pending_discard_placement.is_none());
    let graph = engine
        .semantic_reference_graph(viewer)
        .expect("search graph");
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([92; 16]),
        [92; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent random root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    assert_ne!(root.state.rng, engine.state.rng, "host RNG stayed private");
    let original = HypotheticalPosition::new(engine.clone(), 91, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 92, bindings);
    let actions = original.legal_actions(16).expect("placement actions");
    assert_eq!(
        rebuilt.legal_actions(16).expect("root actions").actions,
        actions.actions
    );
    let answers = original.pending_answers(16).expect("answers");
    assert_eq!(rebuilt.pending_answers(16).expect("root answers"), answers);
    let answer = answers.choices.last().expect("placement answer");
    let (
        SimulationTransition::Complete {
            position: actual, ..
        },
        SimulationTransition::Complete {
            position: hypothetical,
            ..
        },
    ) = (
        original
            .fork_after_answer(answer, 100_000)
            .expect("original"),
        rebuilt.fork_after_answer(answer, 100_000).expect("root"),
    )
    else {
        panic!("placement answer did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
    assert_changed_decision_rejected(
        engine.card_pack(),
        &view,
        "decision.discard_placement.cards",
        |visible| {
            visible
                .discard_placement
                .as_mut()
                .expect("choice")
                .cards
                .reverse();
        },
    );
    let mut forged = view.recipient().graph().clone();
    forged
        .pending_discard_placement
        .as_mut()
        .expect("continuation")
        .cards
        .reverse();
    let forged = crate::RecipientCheckpoint::new(
        view.recipient().knowledge().clone(),
        forged,
        view.recipient().rights().clone(),
    )
    .expect("checkpoint structure");
    assert_eq!(
        crate::PlayerView::from_parts(
            engine.card_pack(),
            view.match_id(),
            view.projection_epoch(),
            view.view().clone(),
            forged,
            (
                view.text_recipes().clone(),
                view.trigger_text_recipes().clone(),
            ),
            view.decision_parent(),
        ),
        Err(crate::PlayerViewError::InconsistentFact(
            "decision.discard_placement.cards"
        ))
    );
}
