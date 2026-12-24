use super::*;
use crate::CardPack;
use vizier_core::MatchId;

fn engine() -> MagicEngine {
    let source = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ae11","name":"Generic Lesson","layout":"normal","type_line":"Sorcery — Lesson","oracle_text":"Draw a card."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ae12","name":"Generic Near Miss","layout":"normal","type_line":"Sorcery","oracle_text":"Draw a card."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ae13","name":"Generic Hand Lesson","layout":"normal","type_line":"Sorcery — Lesson","oracle_text":"Draw a card."}"#,
    );
    let pack = CardPack::from_json_lines(source).expect("pack");
    let lesson = pack.id_for_name("Generic Lesson").expect("lesson");
    let other = pack.id_for_name("Generic Near Miss").expect("other");
    let hand = pack.id_for_name("Generic Hand Lesson").expect("hand");
    MagicEngine::new_shuffled_playtest_match_with_outside_game(
        MatchId([48; 16]),
        [49; 32],
        pack,
        [
            (PlayerId(1), vec![hand; 10]),
            (PlayerId(2), vec![other; 10]),
        ],
        [
            (PlayerId(1), vec![lesson, other]),
            (PlayerId(2), vec![lesson]),
        ],
        3,
    )
    .expect("match")
}

/// The Lessons that a player may choose from outside the game.
fn candidates(engine: &MagicEngine, player: PlayerId) -> Result<Vec<CardComponentId>, EngineFault> {
    crate::game::outside_game_choice::candidates(
        &engine.rules_query(),
        player,
        &vizier_rules::ObjectPredicate::Subtype(0),
        &[crate::game::evaluator::PredicateInput::SubtypeName(
            "Lesson",
        )],
        &[],
        &[],
    )
    .ok_or(EngineFault::ProgramEvaluation)
}

fn revealed_entry(
    engine: &MagicEngine,
    events: &mut Vec<MagicEventKind>,
    player: PlayerId,
    component: CardComponentId,
) -> Result<(), EngineFault> {
    entry(
        engine,
        events,
        &OutsideCardInstruction {
            player,
            candidates: vec![component],
            reveal: true,
            top_of_library: false,
        },
        component,
    )
}

pub(crate) fn lesson_candidates_exclude_nonlessons_other_owners_and_cards_in_the_game() {
    let engine = engine();
    for player in [PlayerId(1), PlayerId(2)] {
        let selected = candidates(&engine, player).expect("complete inventory");
        assert_eq!(selected.len(), 1);
        assert_eq!(engine.state.component_owner(selected[0]), Some(player));
        let definition = engine
            .component_definition(selected[0])
            .expect("definition");
        assert_eq!(engine.pack.id_for_name("Generic Lesson"), Some(definition));
    }
}

pub(crate) fn learned_lesson_is_revealed_to_both_players_and_keeps_its_physical_component() {
    let engine = engine();
    let selected = candidates(&engine, PlayerId(1)).expect("choices")[0];
    let mut events = Vec::new();
    revealed_entry(&engine, &mut events, PlayerId(1), selected).expect("entry");
    let mut state = engine.state.clone();
    let mut transaction = crate::state::EventTransaction::new(
        &mut state,
        crate::game::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    );
    for kind in events {
        let state = transaction.state();
        let visibility = if let MagicEventKind::ObjectKnowledgeGranted { viewer, .. } = &kind {
            crate::state::VisibilityScope::Players(vec![*viewer])
        } else {
            crate::state::VisibilityScope::Private
        };
        let event = crate::state::CommittedEvent {
            sequence: state.next_event,
            provenance: crate::state::EventProvenance {
                source: RulesSource::Rule(crate::state::RuleTag(400)),
                cause: CauseRef::Rule(crate::state::RuleTag(400)),
                parent: None,
                transaction: state.next_transaction,
            },
            visibility,
            kind,
        };
        transaction
            .stage(&event)
            .expect("stage reveal with recipient visibility");
    }
    let state = transaction.state();
    let object = state
        .components
        .get(selected)
        .expect("component")
        .current_object
        .expect("entered");
    assert_eq!(
        state.objects().get(object).expect("object").location,
        engine.location(crate::state::ZoneKind::Hand, Some(PlayerId(1)))
    );
    for player in [PlayerId(1), PlayerId(2)] {
        assert!(
            crate::game::query::active_game(state)
                .knowledge
                .viewers
                .get(&player)
                .is_some_and(|knowledge| knowledge
                    .object_grants
                    .iter()
                    .any(|grant| grant.object == object))
        );
    }
    assert_eq!(state.component_owner(selected), Some(PlayerId(1)));
    let mut rejected = Vec::new();
    assert!(revealed_entry(&engine, &mut rejected, PlayerId(2), selected).is_err());
}

pub(crate) fn lesson_choice_refuses_an_unobserved_outside_inventory() {
    let mut engine = engine();
    engine
        .install_cost_outside_game_counts(std::collections::BTreeMap::from([(PlayerId(1), 3)]))
        .expect("sparse domain");
    assert_eq!(
        candidates(&engine, PlayerId(1)),
        Err(EngineFault::ProgramEvaluation)
    );
}
