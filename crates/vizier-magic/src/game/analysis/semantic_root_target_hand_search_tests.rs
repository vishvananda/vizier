use super::*;
use crate::{AbilityActivation, ManaPaymentChoice, PuzzleCard, PuzzleSetup};

const JESTERS_MASK: &str = "bcc797b9-d2e5-4fde-8d80-c890c871f344";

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
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        command,
    )
}

fn target_hand_exchange_fixture() -> (MagicEngine, CardPack, [vizier_content_magic::CardDefId; 4]) {
    let pack = crate::game::test_support::supported_playtest_pack();
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let bears = pack.id_for_oracle(BEARS).expect("Bears");
    let mask = pack.id_for_oracle(JESTERS_MASK).expect("Jester's Mask");
    let card = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(mask, PlayerId(1), ZoneKind::Battlefield),
        card(forest, PlayerId(1), ZoneKind::Battlefield),
    ];
    cards.extend((0..10).map(|_| card(forest, PlayerId(1), ZoneKind::Library)));
    cards.extend((0..2).map(|_| card(bears, PlayerId(2), ZoneKind::Hand)));
    cards.push(card(mountain, PlayerId(2), ZoneKind::Hand));
    cards.extend((0..4).map(|_| card(forest, PlayerId(2), ZoneKind::Library)));
    cards.extend((0..3).map(|_| card(mountain, PlayerId(2), ZoneKind::Library)));
    let engine = MagicEngine::new_puzzle(
        MatchId([231; 16]),
        [232; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("Jester's Mask puzzle");
    (engine, pack, [forest, mountain, bears, mask])
}

#[test]
fn target_hand_exchange_exports_both_choosers_from_their_player_views() {
    let (mut engine, pack, [forest, mountain, bears, mask]) = target_hand_exchange_fixture();
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(mask))
        .expect("Mask on battlefield");
    let outcome = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    let MagicOutcome::Suspended(target) = outcome else {
        panic!("Mask activation should ask for a target: {outcome:?}");
    };
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            target
                .choose_single(Target::Player(PlayerId(2)))
                .expect("target"),
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let payment = engine.pending_payment().expect("payment");
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let outcome = submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    assert!(try_projected_view(&engine, PlayerId(2)).is_ok());
    assert!(try_projected_view(&engine, PlayerId(1)).is_ok());

    for _ in 0..3 {
        let choice = engine.pending_object_choice_decision().expect("hand order");
        assert_eq!(choice.player, PlayerId(2));
        let command_id = engine.in_flight.as_ref().unwrap().meta.command_id.0;
        let outcome = submit(
            &mut engine,
            PlayerId(2),
            command_id,
            choice.choose(choice.candidates[0]).expect("hand card"),
        );
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    let group = engine
        .pending_object_group_decision()
        .expect("library search");
    assert_eq!(group.player, PlayerId(1));
    assert_eq!(group.candidates.len(), 10);
    let view = try_projected_view(&engine, PlayerId(1)).expect("search controller view");
    let graph = view.recipient().graph();
    let pending = graph.pending_object_group.as_ref().expect("search group");
    assert_eq!(pending.inspected.len(), 10);
    assert_eq!(pending.candidates.len(), pending.inspected.len());
    assert!(
        pending
            .inspected
            .iter()
            .all(|card| card.owner == PlayerId(2))
    );
    let other = try_projected_view(&engine, PlayerId(2)).expect("searched player view");
    assert!(other.recipient().graph().pending);
    assert!(other.recipient().graph().pending_object_group.is_none());
    assert!(
        other
            .view()
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
            .is_some_and(|zone| zone.cards.is_empty())
    );

    let constraints = crate::recipient_card_constraints(
        graph,
        view.recipient().knowledge(),
        view.recipient().rights(),
    )
    .expect("recipient constraints");
    assert_eq!(
        constraints.library[&PlayerId(2)],
        BTreeMap::from([(forest, 4), (mountain, 4), (bears, 2)])
    );
    let decks = BTreeMap::from([
        (
            PlayerId(1),
            std::iter::once(mask)
                .chain(std::iter::repeat_n(forest, 11))
                .collect(),
        ),
        (
            PlayerId(2),
            std::iter::repeat_n(forest, 4)
                .chain(std::iter::repeat_n(mountain, 4))
                .chain(std::iter::repeat_n(bears, 2))
                .collect(),
        ),
    ]);
    let hypothesis = crate::sample_root_hypothesis(
        &pack,
        graph,
        view.recipient().knowledge(),
        view.recipient().rights(),
        &decks,
        [233; 32],
    )
    .expect("inspected-library hypothesis");
    let mut wrong_count = graph.clone();
    let forged = wrong_count.pending_object_group.as_mut().unwrap();
    forged.minimum -= 1;
    forged.maximum -= 1;
    assert!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([231; 16]),
            [232; 32],
            pack.clone(),
            &wrong_count,
            &hypothesis,
        )
        .is_err()
    );
    let mut missing = graph.clone();
    missing
        .pending_object_group
        .as_mut()
        .expect("search group")
        .inspected
        .pop();
    assert!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([231; 16]),
            [232; 32],
            pack.clone(),
            &missing,
            &hypothesis,
        )
        .is_err()
    );
    let mut wrong_owner = graph.clone();
    wrong_owner
        .pending_object_group
        .as_mut()
        .expect("search group")
        .inspected[0]
        .owner = PlayerId(1);
    assert!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([231; 16]),
            [232; 32],
            pack.clone(),
            &wrong_owner,
            &hypothesis,
        )
        .is_err()
    );
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([231; 16]),
        [232; 32],
        pack,
        graph,
        &hypothesis,
    )
    .expect("independent root");
    let (context, _) = crate::game::analysis::simulation_actions::Context::semantic_seed(
        &root,
        &bindings,
        PlayerId(1),
    )
    .expect("bound root context");
    assert_eq!(
        super::super::export(&root, &context).expect("bound root graph"),
        *graph
    );
    let rebuilt = HypotheticalPosition::new(root, 231, bindings);
    let answers = rebuilt.pending_answers(128).expect("search answers");
    assert_eq!(answers.choices.len(), 120);
    assert!(matches!(
        rebuilt.fork_after_answer(&answers.choices[0], 100_000),
        Ok(SimulationTransition::Complete { .. })
    ));
}
