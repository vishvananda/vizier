use super::*;
use crate::recipient::knowledge::ZoneKnowledge;
use crate::state::{
    MagicEventKind, ObjectRole, RegionPlacement, RuleTag, RulesSource, ZoneChangeRequest,
};
use crate::{
    CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome, SemanticRegionHandle,
};
use vizier_content_magic::CardDefId;
use vizier_core::{ActorId, ClientCommandId, MatchId};

#[path = "recipient_knowledge_publisher_tests.rs"]
mod publisher;

#[path = "recipient_library_placement_tests.rs"]
mod placement;

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009971","name":"Library Alpha","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009972","name":"Library Beta","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
);

fn definition(engine: &MagicEngine, suffix: &str) -> CardDefId {
    engine
        .pack
        .id_for_oracle(&format!("00000000-0000-4000-8000-{suffix:0>12}"))
        .expect("card")
}

/// Decks are bottom-to-top; each player keeps `hand` cards.
fn engine(first: &[&str], hand: usize) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("library pack");
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|suffix| {
                pack.id_for_oracle(&format!("00000000-0000-4000-8000-{suffix:0>12}"))
                    .expect("card")
            })
            .collect::<Vec<_>>()
    };
    MagicEngine::new_with_opening_hands(
        MatchId([8; 16]),
        [5; 32],
        pack.clone(),
        [
            (PlayerId(1), deck(first)),
            (PlayerId(2), deck(&["9971"; 4])),
        ],
        hand,
    )
    .expect("engine")
}

fn commit(engine: &mut MagicEngine, kind: MagicEventKind) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    let outcome = engine.commit(meta, RulesSource::Rule(RuleTag(504)), vec![kind]);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn draw(engine: &mut MagicEngine) -> ZoneChangeBatch {
    let event = super::super::draw::next_card_event(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        PlayerId(1),
    )
    .expect("draw proposal")
    .expect("library card");
    let MagicEventKind::CardsDrawn { cards, .. } = event.clone() else {
        panic!("draw event");
    };
    commit(engine, event);
    cards
}

/// Moves the first player's card at `index` (bottom-based) in `from` to `to`.
fn move_card(
    engine: &mut MagicEngine,
    from: ZoneKind,
    index: usize,
    to: ZoneKind,
    placement: RegionPlacement,
) -> ZoneChangeBatch {
    let object = engine.objects_in(engine.location(from, Some(PlayerId(1))))[index];
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(to, Some(PlayerId(1))),
        placement,
        ObjectRole::ZoneCard,
    );
    let batch = engine.zone_batch(&[request]).expect("move");
    commit(engine, MagicEventKind::ZoneChanged(batch.clone()));
    batch
}

fn library() -> SemanticLocation {
    SemanticLocation {
        region: SemanticRegionHandle(4),
        container: None,
    }
}

/// The first player's library from the top, as definitions.
fn truth(engine: &MagicEngine) -> Vec<CardDefId> {
    engine
        .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
        .iter()
        .rev()
        .map(|object| engine.card_definition(*object).expect("card"))
        .collect()
}

fn apply(knowledge: &mut ZoneKnowledge, moves: &ObservedLibraryMoves) {
    for observation in moves
        .bind(|owner| (owner == PlayerId(1)).then(library))
        .unwrap()
    {
        knowledge.apply(observation.change).unwrap();
    }
}

#[test]
fn draws_disclose_the_card_only_to_recipients_who_see_it() {
    crate::game::library_top_permission_tests::permissions_follow_live_control_and_phasing();
    crate::game::library_top_permission_tests::looking_and_casting_are_independent_permissions();
    let mut first = engine(&["9971", "9971", "9972"], 0);
    let mut second = engine(&["9972", "9972", "9971"], 0);
    let (first_draw, second_draw) = (draw(&mut first), draw(&mut second));
    let beta = definition(&first, "9972");
    assert_eq!(
        first
            .recipient_library_draws(PlayerId(1), &first_draw)
            .unwrap(),
        ObservedLibraryMoves(vec![ObservedLibraryMove {
            owner: PlayerId(1),
            change: KnowledgeChange::Withdraw {
                position: 0,
                disclosed: Some(beta),
            },
        }])
    );
    // The opponent learns that the top card left, not which card it was, and
    // cannot tell hidden-library twins apart.
    let opponent = first
        .recipient_library_draws(PlayerId(2), &first_draw)
        .unwrap();
    assert_eq!(
        opponent,
        second
            .recipient_library_draws(PlayerId(2), &second_draw)
            .unwrap()
    );
    assert!(matches!(
        opponent.0[0].change,
        KnowledgeChange::Withdraw {
            disclosed: None,
            ..
        }
    ));
}

#[test]
fn moves_and_reorders_keep_the_opponents_knowledge_sound() {
    let mut engine = engine(&["9971", "9972", "9971", "9972", "9971"], 1);
    // The opponent once saw the whole library.
    let mut knowledge = ZoneKnowledge::new(library(), 4).unwrap();
    for (position, card) in truth(&engine).into_iter().enumerate() {
        knowledge
            .apply(KnowledgeChange::Position {
                position: u32::try_from(position).expect("small library"),
                definition: card,
            })
            .unwrap();
    }
    assert!(knowledge.permits_order(&truth(&engine)));

    // A hidden draw of a known top card needs no disclosure.
    let drawn = draw(&mut engine);
    apply(
        &mut knowledge,
        &engine.recipient_library_draws(PlayerId(2), &drawn).unwrap(),
    );
    assert_eq!(knowledge.record().withdrawn, 0);
    assert!(knowledge.permits_order(&truth(&engine)));

    // A card milled from the bottom is public in the graveyard.
    let milled = move_card(
        &mut engine,
        ZoneKind::Library,
        0,
        ZoneKind::Graveyard,
        RegionPlacement::Top,
    );
    let moves = engine
        .recipient_library_moves(PlayerId(2), &milled)
        .unwrap();
    assert!(matches!(
        moves.0[0].change,
        KnowledgeChange::WithdrawUnpositioned { disclosed: Some(_) }
    ));
    apply(&mut knowledge, &moves);
    assert!(knowledge.permits_order(&truth(&engine)));

    // A card put on top from hand is disclosed to its owner only.
    let placed = move_card(
        &mut engine,
        ZoneKind::Hand,
        0,
        ZoneKind::Library,
        RegionPlacement::Top,
    );
    let own = engine
        .recipient_library_moves(PlayerId(1), &placed)
        .unwrap();
    assert!(matches!(
        own.0[0].change,
        KnowledgeChange::InsertUnpositioned { disclosed: Some(_) }
    ));
    let moves = engine
        .recipient_library_moves(PlayerId(2), &placed)
        .unwrap();
    assert_eq!(
        moves.0[0].change,
        KnowledgeChange::InsertUnpositioned { disclosed: None }
    );
    apply(&mut knowledge, &moves);
    assert!(knowledge.permits_order(&truth(&engine)));

    // A new observation establishes positions after the concealed movements.
    for (position, definition) in truth(&engine).into_iter().enumerate() {
        knowledge
            .apply(KnowledgeChange::Position {
                position: u32::try_from(position).unwrap(),
                definition,
            })
            .unwrap();
    }

    // A concealed reorder of the top two forgets only their positions.
    let region = engine.active_game().players[&PlayerId(1)].regions.library;
    let state = engine.active_game().regions.get(region).expect("library");
    let before = state.loose_objects.to_vec();
    let mut after = before.clone();
    let size = after.len();
    after.swap(size - 1, size - 2);
    let reorder = RegionReorderEvent {
        game: engine.state.active_game_id(),
        region,
        before: before.clone(),
        after,
        affected: before[size - 2..].to_vec(),
        before_identity_epoch: state.identity_epoch,
        after_identity_epoch: state.identity_epoch + 1,
    };
    commit(
        &mut engine,
        MagicEventKind::RegionReordered(reorder.clone()),
    );
    let observed = engine
        .recipient_library_reorder(PlayerId(2), &reorder)
        .unwrap();
    assert_eq!((observed.start, observed.len), (0, 2));
    knowledge
        .apply(
            observed
                .bind(|owner| (owner == PlayerId(1)).then(library))
                .unwrap()
                .change,
        )
        .unwrap();
    assert!(knowledge.permits_order(&truth(&engine)));
    assert!(!knowledge.record().positions.contains_key(&0));
    assert!(knowledge.record().positions.contains_key(&2));
}

#[test]
fn library_adapters_reject_foreign_recipients_games_and_domains() {
    let mut engine = engine(&["9971", "9971", "9972"], 0);
    let cards = draw(&mut engine);
    assert_eq!(
        engine.recipient_library_moves(PlayerId(9), &cards),
        Err(RecipientLibraryError::InvalidRecipient)
    );
    let mut foreign = cards.clone();
    foreign.game = crate::state::GameInstanceId::from_index(7);
    assert_eq!(
        engine.recipient_library_moves(PlayerId(1), &foreign),
        Err(RecipientLibraryError::DifferentGame)
    );
    let moves = engine.recipient_library_moves(PlayerId(1), &cards).unwrap();
    assert_eq!(
        moves.bind(|_| Some(SemanticLocation {
            region: SemanticRegionHandle(4),
            container: Some(crate::SemanticContainerHandle(1)),
        })),
        None
    );
}

#[test]
fn an_ordinary_library_choice_cannot_be_exported_as_a_top_draw() {
    let mut game = engine(&["9971", "9972", "9971"], 0);
    let cards = move_card(
        &mut game,
        ZoneKind::Library,
        0,
        ZoneKind::Hand,
        RegionPlacement::Top,
    );
    assert_eq!(
        game.recipient_library_draws(PlayerId(2), &cards),
        Err(RecipientLibraryError::UnsupportedDomain)
    );
    assert_eq!(
        game.recipient_library_moves(PlayerId(2), &cards).unwrap().0[0].change,
        KnowledgeChange::WithdrawUnpositioned { disclosed: None }
    );
}

const SELECTION: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009921","name":"Test Selection","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009971","name":"Library Alpha","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009972","name":"Library Beta","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
);

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    }
}

#[test]
fn a_chosen_partial_reorder_reveals_positions_only_to_the_chooser() {
    let pack = CardPack::from_json_lines(SELECTION).expect("selection pack");
    let card = |suffix: &str| {
        pack.id_for_oracle(&format!("00000000-0000-4000-8000-{suffix:0>12}"))
            .expect("card")
    };
    let (alpha, beta, selection) = (card("9971"), card("9972"), card("9921"));
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([9; 16]),
        [6; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![alpha, beta, alpha, beta, selection]),
            (PlayerId(2), vec![alpha; 5]),
        ],
        1,
    )
    .expect("engine");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(p1)))[0];
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("selection target");
    };
    let answer = targets
        .choose_single(crate::Target::Player(p1))
        .expect("own library");
    assert!(matches!(
        engine.submit(meta(&engine, p1, 1), answer),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let mut outcome = engine.submit(meta(&engine, p2, 3), MagicCommand::PassPriority);
    for _ in 0..2 {
        let MagicOutcome::SuspendedObjectChoice(order) = outcome else {
            panic!("order choice: {outcome:?}");
        };
        let answer = order.choose(order.candidates[0]).expect("offered card");
        outcome = engine.submit(meta(&engine, p1, 3), answer);
    }
    let MagicOutcome::Committed(reorder_batch) = outcome else {
        panic!("reorder commitment: {outcome:?}");
    };
    let finish = engine
        .pending_object_choice_decision()
        .expect("shuffle choice");
    assert!(matches!(
        engine.submit(meta(&engine, p1, 3), finish.cancel()),
        MagicOutcome::Committed(_)
    ));

    let events = &reorder_batch.events;
    let reorder = events
        .iter()
        .find_map(|event| match &event.kind {
            MagicEventKind::RegionReordered(reorder) => Some(reorder.clone()),
            _ => None,
        })
        .expect("reorder event");
    let (granted_to, grants) = events
        .iter()
        .find_map(|event| match &event.kind {
            MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. } => {
                Some((*viewer, grants.clone()))
            }
            _ => None,
        })
        .expect("chooser's grants");
    assert_eq!(granted_to, p1);
    for (viewer, expected) in [(p1, 3), (p2, 0)] {
        let mut knowledge = ZoneKnowledge::new(library(), 4).unwrap();
        let reorder = engine.recipient_library_reorder(viewer, &reorder).unwrap();
        knowledge
            .apply(reorder.bind(|_| Some(library())).unwrap().change)
            .unwrap();
        let reveals = engine
            .recipient_library_reveals(viewer, granted_to, &grants)
            .unwrap();
        assert_eq!(reveals.len(), expected);
        for reveal in reveals {
            assert_eq!(reveal.owner, p1);
            knowledge.apply(reveal.change).unwrap();
        }
        assert_eq!(knowledge.record().positions.len(), expected);
        assert!(knowledge.permits_order(&truth(&engine)));
    }
}
