use super::*;
use crate::game::command::InitialMutation;
use crate::game::test_support::{FOREST, engine_with_decks, move_batch_to_zone};
use crate::game::{MagicCommandMeta, MagicOutcome};
use crate::state::{CauseRef, RuleTag, RulesSource};
use vizier_core::{ActorId, ClientCommandId, MatchId};

/// A thousand cards give a thousand copies, each where its card is and each
/// made from its own card (rule 707.12).
#[test]
fn a_thousand_cards_each_get_their_own_copy() {
    let deck = [FOREST; 510];
    let mut engine = engine_with_decks(MatchId(*b"card-copies-0001"), &deck, &deck);
    for (command, player) in [(1, 1), (2, 2)] {
        let cards = engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(player))))
            .to_vec();
        move_batch_to_zone(
            &mut engine,
            &cards,
            ZoneKind::Exile,
            None,
            ObjectRole::ZoneCard,
            command,
        );
    }
    let exile = engine.location(ZoneKind::Exile, None);
    let cards = engine.objects_in(exile)[..1_000].to_vec();
    let before = engine.objects_in(exile).len();
    let (events, copies) = creations(&engine, PlayerId(1), &cards, 1).expect("copies");
    assert_eq!((events.len(), copies.len()), (1_000, 1_000));
    // A copy stays only while the offer resolves, so read the creations
    // before any state-based action.
    let (created, _) = engine
        .preview_initial_mutations(
            &engine.state,
            RulesSource::Rule(RuleTag(707_012)),
            CauseRef::Rule(RuleTag(707_012)),
            vec![InitialMutation::Events(events.clone())],
        )
        .expect("creations");
    let after = created.active_flow_context().expect("flow");
    assert_eq!(
        after.objects_in(exile).expect("exile").len(),
        before + 1_000
    );
    for ((event, card), copy) in events.iter().zip(&cards).zip(&copies) {
        let MagicEventKind::ObjectCreated { object, .. } = event else {
            panic!("{event:?}");
        };
        assert_eq!(object.id, *copy);
        assert_eq!(object.location, exile);
        let made = object.representation.card_like().expect("card copy");
        assert!(matches!(
            made.substrate,
            CardSubstrate::Virtual {
                kind: VirtualObjectKind::SpellCopy,
                ..
            }
        ));
        assert_eq!(
            made.copy.as_ref().map(|copy| &copy.copied_from),
            Some(&ObjectReference::Live(*card))
        );
        assert!(!is_card_copy(&engine, *card));
    }
    // Outside a resolution the next state-based check ends every copy
    // (rule 704.5e).
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(3),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(707_012)),
        events,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.objects_in(exile).len(), before);
    for copy in &copies {
        assert!(engine.state.active_object(*copy).is_none());
    }
}
