use super::*;
use crate::recipient::knowledge::{HiddenLineage, ZoneKnowledge, apply_unordered};
use crate::state::{MagicEventKind, RuleTag, RulesSource, ZoneKind};
use crate::{
    CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome, SemanticRegionHandle,
};
use vizier_core::{ActorId, ClientCommandId, MatchId};

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009971","name":"Hand Alpha","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009972","name":"Hand Beta","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
);

fn location(region: u64) -> SemanticLocation {
    SemanticLocation {
        region: SemanticRegionHandle(region),
        container: None,
    }
}

fn meta(engine: &MagicEngine, command: u64, origin: CommandOrigin) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin,
    }
}

fn batch(
    engine: &MagicEngine,
    kind: impl Fn(&MagicEventKind) -> Option<ZoneChangeBatch>,
) -> ZoneChangeBatch {
    engine
        .batches()
        .last()
        .expect("batch")
        .events
        .iter()
        .find_map(|event| kind(&event.kind))
        .expect("zone change")
}

#[test]
fn a_revealed_hidden_draw_attributes_its_library_withdrawal() {
    let pack = CardPack::from_json_lines(CARDS).expect("hand pack");
    let alpha = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009971")
        .unwrap();
    let beta = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009972")
        .unwrap();
    // Decks are bottom-to-top: the first player's top card is Beta.
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([4; 16]),
        [3; 32],
        pack,
        [
            (PlayerId(1), vec![alpha, beta, beta]),
            (PlayerId(2), vec![alpha; 3]),
        ],
        0,
    )
    .expect("engine");
    let (library, hand) = (location(4), location(5));
    let bind_hand = |owner| (owner == PlayerId(1)).then_some(hand);
    let bind_library = |owner| (owner == PlayerId(1)).then_some(library);
    // The opponent knows the library's contents but not their order.
    let mut library_knowledge = ZoneKnowledge::new(library, 3).unwrap();
    for (definition, minimum) in [(alpha, 1), (beta, 2)] {
        library_knowledge
            .apply(KnowledgeChange::Membership {
                definition,
                minimum,
            })
            .unwrap();
    }
    let mut hand_knowledge = ZoneKnowledge::new(hand, 0).unwrap();
    let mut lineage = HiddenLineage::new(0);

    let event = super::super::draw::next_card_event(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    let outcome = engine.commit(
        meta(&engine, 1, CommandOrigin::System),
        RulesSource::Rule(RuleTag(504)),
        vec![event],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    let drawn = batch(&engine, |kind| match kind {
        MagicEventKind::CardsDrawn { cards, .. } => Some(cards.clone()),
        _ => None,
    });
    for observation in engine
        .recipient_library_draws(PlayerId(2), &drawn)
        .unwrap()
        .bind(bind_library)
        .unwrap()
    {
        library_knowledge.apply(observation.change).unwrap();
    }
    let [entered] = engine.recipient_hand_moves(PlayerId(2), &drawn).unwrap()[..] else {
        panic!("one card entered the hand");
    };
    assert_eq!(entered.change, KnowledgeChange::Enter { disclosed: None });
    let (observation, origin) = entered.bind(bind_hand, bind_library).unwrap();
    assert_eq!(origin, Some(library));
    assert_eq!(
        apply_unordered(
            &mut hand_knowledge,
            &mut lineage,
            observation.change,
            origin
        ),
        Ok(None)
    );
    // One hidden draw may have taken any single remembered card.
    assert_eq!(library_knowledge.record().withdrawn, 1);
    assert!(library_knowledge.permits_order(&[beta, beta]));
    assert!(!library_knowledge.permits_order(&[alpha, alpha]));

    // Casting the drawn card reveals it, so the library lost that Beta.
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(matches!(
        engine.submit(
            meta(&engine, 2, CommandOrigin::Player),
            MagicCommand::CastSpell { object: card }
        ),
        MagicOutcome::Committed(_)
    ));
    let cast = batch(&engine, |kind| match kind {
        MagicEventKind::ZoneChanged(batch) => Some(batch.clone()),
        _ => None,
    });
    let [left] = engine.recipient_hand_moves(PlayerId(2), &cast).unwrap()[..] else {
        panic!("one card left the hand");
    };
    assert_eq!(
        left.change,
        KnowledgeChange::Leave {
            disclosed: Some(beta)
        }
    );
    let (observation, _) = left.bind(bind_hand, bind_library).unwrap();
    let attribution = apply_unordered(&mut hand_knowledge, &mut lineage, observation.change, None)
        .unwrap()
        .expect("attributed withdrawal");
    assert_eq!(attribution.library, library);
    library_knowledge
        .apply(KnowledgeChange::AttributeWithdrawn {
            definition: attribution.definition,
        })
        .unwrap();
    assert_eq!(library_knowledge.record().withdrawn, 0);
    assert!(library_knowledge.permits_order(&[beta, alpha]));
    assert!(!library_knowledge.permits_order(&[beta, beta]));
}

#[test]
fn unknown_origins_block_attribution() {
    let hand = location(5);
    let mut zone = ZoneKnowledge::new(hand, 1).unwrap();
    // A card of unobserved origin and one drawn from the library.
    let mut lineage = HiddenLineage::new(1);
    let card = vizier_content_magic::CardDefId::from_index(3);
    apply_unordered(
        &mut zone,
        &mut lineage,
        KnowledgeChange::Enter { disclosed: None },
        Some(location(4)),
    )
    .unwrap();
    assert_eq!(
        apply_unordered(
            &mut zone,
            &mut lineage,
            KnowledgeChange::Leave {
                disclosed: Some(card),
            },
            None,
        ),
        Ok(None)
    );
    // A revealed card the zone remembers may be that remembered copy.
    let mut remembered = ZoneKnowledge::new(hand, 0).unwrap();
    let mut single = HiddenLineage::new(0);
    for (change, origin) in [
        (
            KnowledgeChange::Enter {
                disclosed: Some(card),
            },
            None,
        ),
        (
            KnowledgeChange::Enter { disclosed: None },
            Some(location(4)),
        ),
    ] {
        apply_unordered(&mut remembered, &mut single, change, origin).unwrap();
    }
    assert_eq!(
        apply_unordered(
            &mut remembered,
            &mut single,
            KnowledgeChange::Leave {
                disclosed: Some(card),
            },
            None,
        ),
        Ok(None)
    );
}
