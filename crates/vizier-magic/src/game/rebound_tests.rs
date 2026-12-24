//! Focused provenance, delayed registration and stale-incarnation coverage.
use super::rebound;
use super::{MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, Target};
use crate::state::{CastMethod, EffectKind, ObjectReference, ObjectRole, TypedValue, ZoneKind};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

pub(super) const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007288","name":"Generic Rebound Renewal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target player gains 3 life.\nRebound","keywords":["Rebound"]}"#;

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

fn cast() -> (MagicEngine, vizier_core::ObjectId) {
    let pack = crate::CardPack::from_json_lines(SOURCE).unwrap();
    let card = pack
        .id_for_oracle("00000000-0000-4000-8000-000000007288")
        .unwrap();
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"rebound-test-001"),
        [88; 32],
        pack,
        [(a, vec![card; 4]), (b, vec![card; 4])],
        1,
    )
    .unwrap();
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)))[0];
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, a, 1),
        MagicCommand::CastSpell { object: hand },
    ) else {
        panic!("target choice");
    };
    let command = targets.choose_single(Target::Player(a)).unwrap();
    assert!(matches!(
        engine.submit(meta(&engine, a, 1), command),
        MagicOutcome::Committed(_)
    ));
    let stack = *engine.stack_objects().last().unwrap();
    (engine, stack)
}

pub(super) fn replacement_requires_hand_origin_and_an_actual_cast() {
    let (mut engine, stack) = cast();
    assert!(rebound::replacement_move(engine.rules_query(), stack).is_some());
    let graveyard = engine.location(ZoneKind::Graveyard, Some(PlayerId(1)));
    let ObjectRole::Spell(spell) = &mut engine.state.objects_mut().get_mut(stack).unwrap().role
    else {
        panic!("spell");
    };
    let hand = spell.cast_from;
    spell.cast_from = graveyard;
    assert!(rebound::replacement_move(engine.rules_query(), stack).is_none());
    let ObjectRole::Spell(spell) = &mut engine.state.objects_mut().get_mut(stack).unwrap().role
    else {
        panic!("spell");
    };
    spell.cast_from = hand;
    spell.cast_via = CastMethod::Copy;
    assert!(rebound::replacement_move(engine.rules_query(), stack).is_none());
}

pub(super) fn successful_resolution_arms_one_trigger_for_exact_exile_successor() {
    super::resolve_empty_spell_tests::rebound_only_spell_resolves_without_a_spell_program();
    let (mut engine, old) = cast();
    assert!(matches!(
        engine.submit(meta(&engine, PlayerId(1), 2), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(meta(&engine, PlayerId(2), 3), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let exile = engine.objects_in(engine.location(ZoneKind::Exile, None));
    assert_eq!(exile.len(), 1);
    let new = exile[0];
    assert_ne!(new, old);
    let effects = engine
        .state
        .effects()
        .iter()
        .filter(|(_, effect)| matches!(effect.kind, EffectKind::DelayedTrigger(_)))
        .collect::<Vec<_>>();
    assert_eq!(effects.len(), 1);
    let delayed = effects[0].1;
    assert_eq!(
        delayed.captured,
        vec![TypedValue::Object(ObjectReference::Live(new))]
    );
    assert_eq!(delayed.controller, Some(PlayerId(1)));
    assert!(engine.state.active_object(old).is_none());
    assert!(rebound::cast_context(&engine, new, PlayerId(1)).is_none());
}

pub(super) fn leaving_and_returning_to_exile_cannot_restore_the_delayed_cast() {
    use super::command::BoundaryPlan;
    use crate::state::{RegionPlacement, RuleTag, RulesSource, ZoneChangeRequest};
    let (mut engine, _) = cast();
    for (player, command) in [(PlayerId(1), 2), (PlayerId(2), 3)] {
        assert!(matches!(
            engine.submit(meta(&engine, player, command), MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    let original = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
    let game = engine.state.active_game_id();
    let hand = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    let request = ZoneChangeRequest::move_to(
        original,
        game,
        hand,
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    assert!(matches!(
        engine.commit_with_state_based_plan(
            meta(&engine, PlayerId(1), 4),
            RulesSource::Rule(RuleTag(70_288)),
            BoundaryPlan {
                zone_change_batches: vec![vec![request]],
                ..Default::default()
            },
            PlayerId(1)
        ),
        MagicOutcome::Committed(_)
    ));
    let returned = *engine.objects_in(hand).last().unwrap();
    let request = ZoneChangeRequest::move_to(
        returned,
        game,
        engine.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    assert!(matches!(
        engine.commit_with_state_based_plan(
            meta(&engine, PlayerId(1), 5),
            RulesSource::Rule(RuleTag(70_288)),
            BoundaryPlan {
                zone_change_batches: vec![vec![request]],
                ..Default::default()
            },
            PlayerId(1)
        ),
        MagicOutcome::Committed(_)
    ));
    let effect = engine
        .state
        .effects()
        .iter()
        .find(|(_, effect)| matches!(effect.kind, EffectKind::DelayedTrigger(_)))
        .unwrap()
        .1
        .clone();
    assert!(matches!(
        effect.captured.as_slice(),
        [TypedValue::Object(ObjectReference::LastKnown(_))]
    ));
    let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
        panic!("delayed");
    };
    let RulesSource::Object(source) = effect.source else {
        panic!("source");
    };
    let ability = engine
        .pack
        .catalog()
        .ability(delayed.ability)
        .unwrap()
        .clone();
    let events = super::triggers::enqueue_triggers(
        &engine.state,
        vec![super::triggers::ObservedTrigger {
            address: engine.state.active_flow_address(),
            ability,
            source,
            controller: PlayerId(1),
            caused_by: vizier_core::EventSeq(1),
            captured: effect.captured,
        }],
    )
    .unwrap();
    assert!(matches!(
        engine.commit_with_state_based(
            meta(&engine, PlayerId(1), 6),
            RulesSource::Rule(RuleTag(70_288)),
            events,
            PlayerId(1)
        ),
        MagicOutcome::Committed(_)
    ));
    let stack = *engine.stack_objects().last().unwrap();
    assert_eq!(
        super::delayed_free_cast::current_candidates(&engine, stack),
        Some(Vec::new())
    );
    assert!(matches!(
        engine.submit(meta(&engine, PlayerId(1), 7), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(meta(&engine, PlayerId(2), 8), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(engine.stack_objects().is_empty());
}

#[test]
fn concurrent_rebound_triggers_grant_only_their_resolving_exact_source() {
    use crate::state::{RuleTag, RulesSource};
    let (mut engine, _) = cast();
    for (player, command) in [(PlayerId(1), 2), (PlayerId(2), 3)] {
        assert!(matches!(
            engine.submit(meta(&engine, player, command), MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    let card = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
    let effect = engine
        .state
        .effects()
        .iter()
        .find(|(_, effect)| matches!(effect.kind, EffectKind::DelayedTrigger(_)))
        .unwrap()
        .1
        .clone();
    let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
        panic!("delayed trigger");
    };
    let RulesSource::Object(source) = effect.source else {
        panic!("object source");
    };
    let observed = super::triggers::ObservedTrigger {
        address: engine.state.active_flow_address(),
        ability: engine
            .pack
            .catalog()
            .ability(delayed.ability)
            .unwrap()
            .clone(),
        source,
        controller: PlayerId(1),
        caused_by: engine.state.next_event,
        captured: effect.captured,
    };
    // Copying the delayed ability produces independent stack instances bound
    // to the same incarnation. Resolving one must not unlock the other early.
    let events =
        super::triggers::enqueue_triggers(&engine.state, vec![observed.clone(), observed]).unwrap();
    assert!(matches!(
        engine.commit_with_state_based(
            meta(&engine, PlayerId(1), 4),
            RulesSource::Rule(RuleTag(70_288)),
            events,
            PlayerId(1)
        ),
        MagicOutcome::Committed(_)
    ));
    let order = engine
        .pending_trigger_order_decision()
        .expect("two copied triggers need ordering");
    let event =
        super::trigger_placement::ordered_event(&engine.state, PlayerId(1), &order.candidates)
            .unwrap();
    engine.in_flight = None;
    assert!(matches!(
        engine.commit_with_state_based(
            meta(&engine, PlayerId(1), 5),
            RulesSource::Rule(RuleTag(70_288)),
            vec![event],
            PlayerId(1)
        ),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(engine.stack_objects().len(), 2);
    assert!(super::delayed_free_cast::cast_context(&engine, card, PlayerId(1)).is_none());
    assert!(matches!(
        engine.submit(
            meta(&engine, PlayerId(1), 6),
            MagicCommand::CastSpell { object: card }
        ),
        MagicOutcome::Rejected(_)
    ));
    assert!(matches!(
        engine.submit(meta(&engine, PlayerId(1), 7), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let MagicOutcome::SuspendedObjectChoice(choice) =
        engine.submit(meta(&engine, PlayerId(2), 8), MagicCommand::PassPriority)
    else {
        panic!("resolving choice");
    };
    assert_eq!(choice.candidates, [card]);
    let command = choice.choose(card).unwrap();
    let mut resume = engine.in_flight.as_ref().unwrap().meta;
    resume.player = PlayerId(1);
    resume.base_revision = engine.state.revision;
    let MagicOutcome::Suspended(targets) = engine.submit(resume, command) else {
        panic!("cast target");
    };
    let command = targets.choose_single(Target::Player(PlayerId(1))).unwrap();
    assert!(matches!(
        engine.submit(resume, command),
        MagicOutcome::Committed(_)
    ));
    assert!(engine.state.active_object(card).is_none());
    assert_eq!(engine.stack_objects().len(), 2);
    for (player, command) in [(PlayerId(1), 9), (PlayerId(2), 10)] {
        assert!(matches!(
            engine.submit(meta(&engine, player, command), MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    let remaining = engine.stack_objects()[0];
    assert_eq!(
        super::delayed_free_cast::current_candidates(&engine, remaining),
        Some(Vec::new())
    );
    for (player, command) in [(PlayerId(1), 11), (PlayerId(2), 12)] {
        assert!(matches!(
            engine.submit(meta(&engine, player, command), MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    assert!(engine.stack_objects().is_empty());
}

#[test]
fn printed_cast_through_time_grants_rebound_only_while_controlled() {
    use super::test_support::{Driver, engine_with_card_source_and_opening, object_in};
    const GRANT: &str = "0a911cb2-caae-4378-bf09-1c5b0751dd35";
    const SPELL: &str = "00000000-0000-4000-8000-000000007289";
    let sources = [
        serde_json::json!({"oracle_id":GRANT,"name":"Cast Through Time","layout":"normal","type_line":"Enchantment","mana_cost":"{4}{U}{U}{U}","oracle_text":"Instant and sorcery spells you control have rebound. (Exile the spell as it resolves if you cast it from your hand. At the beginning of your next upkeep, you may cast that card from exile without paying its mana cost.)"}),
        serde_json::json!({"oracle_id":SPELL,"name":"Granted Life Spell","layout":"normal","type_line":"Instant","mana_cost":"{U}","oracle_text":"You gain 3 life."}),
    ].map(|row| row.to_string()).join("\n");
    let opening = [GRANT, SPELL, SPELL, SPELL, SPELL, SPELL, SPELL];
    let mut game =
        engine_with_card_source_and_opening(MatchId([182; 16]), &sources, &opening, &opening, 7);
    let a = PlayerId(1);
    let b = PlayerId(2);
    game.state
        .instances
        .get_mut(game.state.root_game)
        .unwrap()
        .players
        .get_mut(&a)
        .unwrap()
        .unlimited_mana = true;
    game.state
        .instances
        .get_mut(game.state.root_game)
        .unwrap()
        .players
        .get_mut(&b)
        .unwrap()
        .unlimited_mana = true;
    game.initial_state = crate::game::share_state(game.state.clone());
    let mut driver = Driver::new();
    let source = object_in(&game, Some(a), ZoneKind::Hand, GRANT);
    driver.commit(&mut game, a, MagicCommand::CastSpell { object: source });
    driver.resolve(&mut game);
    let card = object_in(&game, Some(a), ZoneKind::Hand, SPELL);
    driver.commit(&mut game, a, MagicCommand::CastSpell { object: card });
    let spell = *game.stack_objects().last().unwrap();
    assert!(rebound::replacement_move(game.rules_query(), spell).is_some());
    driver.resolve(&mut game);
    assert_eq!(
        game.objects_in(game.location(ZoneKind::Exile, None)).len(),
        1
    );
    assert_eq!(
        game.state
            .effects()
            .iter()
            .filter(|(_, effect)| matches!(effect.kind, EffectKind::DelayedTrigger(_)))
            .count(),
        1
    );
    driver.checkpoint(&game);
    // An opposing spell on the same stack must not acquire A's grant.
    driver.commit(&mut game, a, MagicCommand::PassPriority);
    let card = object_in(&game, Some(b), ZoneKind::Hand, SPELL);
    driver.commit(&mut game, b, MagicCommand::CastSpell { object: card });
    let spell = *game.stack_objects().last().unwrap();
    assert!(rebound::replacement_move(game.rules_query(), spell).is_none());
}
