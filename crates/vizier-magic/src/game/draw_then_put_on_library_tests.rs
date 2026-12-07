use super::*;
use vizier_core::{ActorId, ClientCommandId, MatchId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CARDS: &str = concat!(
    r#"{"oracle_id":"36cd2364-d113-47d1-b2c4-b088d9eb88dd","name":"Brainstorm","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Draw three cards, then put two cards from your hand on top of your library in any order."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"First Drawn Card","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Second Drawn Card","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Third Drawn Card","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#,
);

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    }
}

pub(in crate::game) fn brainstorm_draws_before_the_ordered_hand_choice_and_puts_the_first_card_on_top()
 {
    let pack = crate::CardPack::from_json_lines(CARDS).expect("Brainstorm pack");
    let brainstorm = pack.id_for_name("Brainstorm").expect("Brainstorm");
    let first = pack.id_for_name("First Drawn Card").expect("first card");
    let second = pack.id_for_name("Second Drawn Card").expect("second card");
    let third = pack.id_for_name("Third Drawn Card").expect("third card");
    let deck = vec![first, second, third, brainstorm];
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"brainstorm-test!"),
        [19; 32],
        pack,
        [(A, deck.clone()), (B, deck)],
        1,
    )
    .expect("engine");
    let hand = engine.location(crate::state::ZoneKind::Hand, Some(A));
    let spell = engine
        .objects_in(hand)
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(brainstorm))
        .expect("Brainstorm in opening hand");

    assert!(matches!(
        engine.submit(
            meta(&engine, A, 1),
            MagicCommand::CastSpell { object: spell }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(meta(&engine, A, 2), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let outcome = engine.submit(meta(&engine, B, 3), MagicCommand::PassPriority);
    let MagicOutcome::SuspendedObjectGroup(decision) = outcome else {
        panic!("Brainstorm choice: {outcome:?}");
    };
    assert!(decision.ordered);
    assert_eq!((decision.minimum, decision.maximum), (2, 2));
    assert_eq!(decision.candidates.len(), 3);
    let selected = decision.candidates[..2].to_vec();
    let selected_definitions = selected
        .iter()
        .map(|object| {
            engine
                .card_definition(*object)
                .expect("selected definition")
        })
        .collect::<Vec<_>>();
    let answer = decision.choose(selected).expect("ordered choice");
    let pending_command = engine.pending_command_id().expect("pending command").0;
    let outcome = engine.submit(meta(&engine, A, pending_command), answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");

    let returned = engine
        .batches()
        .last()
        .unwrap()
        .events
        .iter()
        .find_map(|event| {
            if let crate::state::MagicEventKind::ZoneChanged(batch) = &event.kind
                && batch
                    .transitions
                    .iter()
                    .any(|transition| transition.library_placement.is_some())
            {
                Some(batch)
            } else {
                None
            }
        })
        .expect("typed return placement");
    assert!(
        returned
            .transitions
            .iter()
            .all(|transition| transition.library_placement
                == Some(crate::state::LibraryPlacementEvidence {
                    edge: crate::state::LibraryEdge::Top,
                    order: crate::state::LibraryPlacementOrder::ChosenBy(A),
                }))
    );
    assert!(
        engine
            .recipient_library_moves(A, returned)
            .unwrap()
            .0
            .iter()
            .all(|movement| matches!(
                movement.change,
                crate::recipient::knowledge::KnowledgeChange::Insert {
                    position: 0,
                    disclosed: Some(_)
                }
            ))
    );
    assert!(
        engine
            .recipient_library_moves(B, returned)
            .unwrap()
            .0
            .iter()
            .all(|movement| matches!(
                movement.change,
                crate::recipient::knowledge::KnowledgeChange::Insert {
                    position: 0,
                    disclosed: None
                }
            ))
    );

    let library = engine.location(crate::state::ZoneKind::Library, Some(A));
    let library_objects = engine.objects_in(library);
    assert_eq!(library_objects.len(), 2);
    let library_definitions = library_objects
        .iter()
        .map(|object| engine.card_definition(*object).expect("library definition"))
        .collect::<Vec<_>>();
    assert_eq!(
        library_definitions,
        selected_definitions.into_iter().rev().collect::<Vec<_>>()
    );
    assert_eq!(engine.stack_objects().len(), 0);
}
