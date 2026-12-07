use super::*;
use crate::state::{TriggerPlacement, VariableId};

const TETRAVUS: &str = "85255c26-4e74-4cf0-91a6-78ddba5abdc6";
const CARDS: &str = include_str!("../../../../fixtures/cards/token-counter-conversion.jsonl");
const AURA: &str = "00000000-0000-4000-8000-000000000956";
const AURA_SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000956","name":"Any Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+1."}"#;

fn engine(cards: &str) -> MagicEngine {
    let pack = CardPack::from_json_lines(&format!("{cards}\n{AURA_SOURCE}")).expect("trigger pack");
    let card = pack.id_for_oracle(TETRAVUS).expect("source");
    // Two opening cards and at most one turn of draws; larger libraries only
    // multiply unrelated checkpoint and replay work in the choice matrix.
    let mut deck = vec![card; 4];
    deck.push(pack.id_for_oracle(AURA).expect("Aura"));
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"trigger-order---"),
        [94; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        2,
    )
    .expect("engine");
    for player in engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine
}

fn cast(engine: &mut MagicEngine, command: &mut u64, player: PlayerId) -> ObjectId {
    let object = object_in(engine, Some(player), ZoneKind::Hand, TETRAVUS);
    submit(engine, player, command, MagicCommand::CastSpell { object });
    pass(engine, player, command);
    pass(engine, engine.next_player(player), command);
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| engine.controller(*id) == Some(player))
        .expect("source")
}

fn reach_order(engine: &mut MagicEngine, command: &mut u64) {
    for _ in 0..128 {
        if engine.pending_trigger_order_decision().is_some() {
            return;
        }
        let active = engine.active_player().expect("active");
        match engine.active_flow().priority {
            PriorityState::Window { holder, .. } => pass(engine, holder, command),
            PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(StepKind::DeclareAttackers) => submit(
                    engine,
                    active,
                    command,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: vec![],
                        defender: engine.next_player(active),
                        bands: vec![],
                    },
                ),
                Some(StepKind::DeclareBlockers) => submit(
                    engine,
                    engine.next_player(active),
                    command,
                    MagicCommand::DeclareBlockers { blocks: vec![] },
                ),
                step => panic!("unexpected step {step:?}"),
            },
            PriorityState::TriggerPlacement { .. } => panic!("missing ordering cursor"),
        }
    }
    panic!("no upkeep order");
}

fn answer_meta(engine: &MagicEngine, player: PlayerId) -> MagicCommandMeta {
    meta(
        engine,
        player,
        engine.in_flight.as_ref().expect("cursor").meta.command_id.0,
    )
}

fn order(engine: &mut MagicEngine, reverse: bool) -> (MagicCommandMeta, MagicCommand) {
    let pending = engine.pending_trigger_order_decision().expect("order");
    let mut candidates = pending.candidates.clone();
    if reverse {
        candidates.reverse();
    }
    let command = pending.choose(candidates).expect("permutation");
    let meta = answer_meta(engine, pending.player);
    committed(&engine.submit(meta, command.clone()));
    (meta, command)
}

fn resolve_top(engine: &mut MagicEngine, command: &mut u64) -> MagicOutcome {
    let holder = engine.priority_holder().expect("priority");
    pass(engine, holder, command);
    let holder = engine.priority_holder().expect("priority");
    let outcome = engine.submit(meta(engine, holder, *command), MagicCommand::PassPriority);
    *command += 1;
    outcome
}

#[test]
fn child_trigger_order_and_source_projection_leave_parent_unchanged() {
    let mut engine = engine(CARDS);
    let player = PlayerId(1);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, TETRAVUS);
    let library_cards = engine
        .players()
        .into_iter()
        .flat_map(|player| {
            engine
                .objects_in(engine.location(ZoneKind::Library, Some(player)))
                .iter()
                .copied()
                .take(8)
        })
        .collect::<Vec<_>>();
    let child = super::instance_isolation::select_child(&mut engine);
    super::instance_isolation::move_card(&mut engine, object, ZoneKind::Hand);
    for card in library_cards {
        super::instance_isolation::move_card(&mut engine, card, ZoneKind::Library);
    }
    for player in engine
        .state
        .instances
        .get_mut(child.game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let parent = engine.state.root_instance().clone();
    let mut command = 1;
    cast(&mut engine, &mut command, player);
    reach_order(&mut engine, &mut command);
    assert_eq!(
        engine.in_flight.as_ref().unwrap().subject,
        super::super::in_flight::InFlightSubject::TriggerPlacement(child)
    );
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore child trigger order");
    let (answer_meta, answer) = order(&mut engine, false);
    committed(&restored.submit(answer_meta, answer.clone()));
    assert!(restored.submit_tracked(answer_meta, answer).replayed);
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    let view = engine.project(player);
    assert_eq!(view.stack.len(), 2);
    assert!(view.stack.iter().all(|ability| {
        ability.object_kind == Some(super::super::VisibleStackObjectKind::TriggeredAbility)
            && ability.source.is_some()
            && ability.source_definition == engine.pack.id_for_oracle(TETRAVUS)
            && ability.rules_text_complete
            && !ability.rules_text.is_empty()
    }));
    assert_eq!(engine.state.root_instance(), &parent);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("child trigger event replay"),
        engine.state
    );
}

#[test]
fn tetravus_both_upkeep_orders_use_current_created_tokens() {
    let mut prepared = engine(CARDS);
    let mut prepared_command = 1;
    let source = cast(&mut prepared, &mut prepared_command, PlayerId(1));
    assert_eq!(
        prepared
            .current_characteristics(source)
            .expect("characteristics")
            .power,
        Some(4_i64.into())
    );
    reach_order(&mut prepared, &mut prepared_command);
    // Verify the shared setup history and pending decision once. Each branch
    // restores and replays its own suffix from this validated snapshot, keeping
    // the pending command's idempotency record for its ordering answer and retry.
    prepared = MagicEngine::from_serialization_record(
        prepared.pack.clone(),
        prepared.serialization_record(),
    )
    .expect("restore shared upkeep ordering snapshot");
    prepared.initial_state = crate::game::share_state(prepared.state.clone());
    prepared.batches.clear();
    for (create_first, amount) in [false, true]
        .into_iter()
        .flat_map(|order| [0, 1, 3].map(|n| (order, n)))
    {
        let count = usize::try_from(amount).expect("nonnegative test quantity");
        // All six independent answers start from the same canonical pending decision.
        let mut engine = prepared.clone();
        let mut command = prepared_command;
        let pending = engine.pending_trigger_order_decision().expect("order");
        assert_eq!(pending.candidates.len(), 2);
        let view = engine.project(PlayerId(1));
        assert!(
            view.actions
                .iter()
                .all(|offer| offer.kind == crate::VisibleActionKind::Concede)
        );
        let visible = view.trigger_order.expect("visible order");
        assert!(
            visible
                .candidates
                .iter()
                .all(|candidate| candidate.rules_text_complete && !candidate.rules_text.is_empty())
        );
        assert!(engine.project(PlayerId(2)).trigger_order.is_none());
        let (answer_meta, answer) = order(&mut engine, create_first);
        assert!(engine.active_flow().pending_triggers.is_empty());
        assert_eq!(engine.stack_objects().len(), 2);
        for index in 0..2 {
            let result = resolve_top(&mut engine, &mut command);
            let creates = (index == 0) == create_first;
            let choice = if creates {
                let MagicOutcome::SuspendedVariables(choice) = result else {
                    panic!("{result:?}");
                };
                choice
                    .choose(VariableId(1), amount.into())
                    .expect("chosen counters")
            } else {
                let MagicOutcome::SuspendedObjectGroup(choice) = result else {
                    panic!("{result:?}");
                };
                assert_eq!(
                    choice.candidates.len(),
                    if create_first { count } else { 0 }
                );
                choice
                    .choose(choice.candidates.clone())
                    .expect("reclaim available tokens")
            };
            let mut restored = MagicEngine::from_serialization_record(
                engine.pack.clone(),
                engine.serialization_record(),
            )
            .expect("restore upkeep payment");
            let meta = self::answer_meta(&engine, PlayerId(1));
            committed(&engine.submit(meta, choice.clone()));
            committed(&restored.submit(meta, choice));
            assert_eq!(
                engine.serialization_record(),
                restored.serialization_record()
            );
        }
        assert_eq!(
            engine
                .state
                .objects()
                .get(source)
                .expect("source")
                .counters
                .get(&super::super::PLUS_ONE_PLUS_ONE_COUNTER)
                .copied()
                .unwrap_or(crate::state::GameInt::ZERO)
                .get(),
            if create_first { 3 } else { 3 - amount }
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .len(),
            if create_first { 1 } else { 1 + count }
        );
        assert_tetravite_characteristics_and_restrictions(&engine, source);
        assert!(engine.submit_tracked(answer_meta, answer).replayed);
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("replay"),
            engine.state
        );
    }
}

fn assert_tetravite_characteristics_and_restrictions(engine: &MagicEngine, source: ObjectId) {
    let aura = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, AURA);
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .expect("Flying");
    for &permanent in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let values = engine
            .current_characteristics(permanent)
            .expect("characteristics");
        assert!(values.keywords.contains(&flying));
        let is_token = permanent != source;
        if is_token {
            assert_eq!(values.power, Some(1_i64.into()));
            assert_eq!(values.toughness, Some(1_i64.into()));
            assert_eq!(values.colors, vizier_content_magic::ColorSet::default());
        }
        assert_eq!(
            crate::state::aura_attachment_prohibited(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                permanent,
                aura,
                true,
            )
            .expect("existing Aura attachment"),
            is_token,
        );
    }
}

#[test]
fn trigger_order_rejects_invalid_answers_and_restores_a_full_permutation() {
    let mut engine = engine(CARDS);
    let mut command = 1;
    cast(&mut engine, &mut command, PlayerId(1));
    reach_order(&mut engine, &mut command);
    let pending = engine.pending_trigger_order_decision().expect("order");
    let before = engine.serialization_record();
    for (player, indices) in [
        (PlayerId(2), vec![1, 2]),
        (PlayerId(1), vec![1]),
        (PlayerId(1), vec![1, 1]),
        (PlayerId(1), vec![0, 2]),
        (PlayerId(1), vec![1, 3]),
    ] {
        let answer = MagicCommand::ChooseTriggerOrder {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            order: indices,
        };
        assert!(matches!(
            engine.submit(answer_meta(&engine, player), answer),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.serialization_record(), before);
    }
    assert!(matches!(
        engine.submit(
            meta(&engine, PlayerId(1), command),
            MagicCommand::PassPriority
        ),
        MagicOutcome::Rejected(_)
    ));
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore ordering cursor");
    let (meta, answer) = order(&mut engine, true);
    committed(&restored.submit(meta, answer.clone()));
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    assert!(restored.submit_tracked(meta, answer).replayed);
    assert!(
        engine
            .active_flow()
            .pending_triggers
            .iter()
            .all(|trigger| trigger.placement != TriggerPlacement::Ready)
    );
}

#[test]
fn trigger_orders_follow_apnap_and_retry_each_players_answer_after_restore() {
    let mut engine = engine(CARDS);
    let definition = engine.pack.id_for_oracle(TETRAVUS).expect("source");
    let abilities = engine
        .pack
        .default_face(definition)
        .expect("face")
        .abilities
        .iter()
        .filter_map(|id| engine.pack.catalog().ability(*id))
        .filter(|ability| ability.trigger.is_some())
        .cloned()
        .collect::<Vec<_>>();
    let mut observed = Vec::new();
    for player in [PlayerId(2), PlayerId(1)] {
        let source = object_in(&engine, Some(player), ZoneKind::Hand, TETRAVUS);
        for ability in &abilities {
            observed.push(super::super::triggers::ObservedTrigger {
                address: engine.state.active_flow_address(),
                ability: ability.clone(),
                source: ObjectReference::Live(source),
                controller: player,
                caused_by: engine.state.next_event,
                captured: vec![],
            });
        }
    }
    let origin = meta(&engine, PlayerId(1), 1);
    let mutations =
        super::super::triggers::enqueue_triggers(&engine.state, observed).expect("queue");
    let outcome = engine.commit(origin, RulesSource::Rule(RuleTag(603)), mutations);
    committed(&outcome);
    engine.idempotency.insert(
        (origin.actor, origin.command_id),
        crate::StoredOutcome {
            meta: origin,
            command: MagicCommand::PassPriority,
            resumes: vec![],
            outcome,
        },
    );
    assert_eq!(
        engine
            .pending_trigger_order_decision()
            .expect("active order")
            .player,
        PlayerId(1)
    );
    let first = order(&mut engine, true);
    assert_eq!(
        engine
            .pending_trigger_order_decision()
            .expect("nonactive order")
            .player,
        PlayerId(2)
    );
    assert_eq!(engine.stack_objects().len(), 2);
    assert!(engine.priority_holder().is_none());
    assert!(engine.submit_tracked(first.0, first.1.clone()).replayed);
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore between controllers");
    let second = order(&mut engine, true);
    committed(&restored.submit(second.0, second.1.clone()));
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    assert_eq!(engine.stack_objects().len(), 4);
    let controllers = engine
        .stack_objects()
        .iter()
        .map(
            |id| match &engine.state.objects().get(*id).expect("stack").role {
                ObjectRole::StackAbility(value) => value.controller,
                _ => panic!("trigger"),
            },
        )
        .collect::<Vec<_>>();
    assert_eq!(
        controllers,
        [PlayerId(1), PlayerId(1), PlayerId(2), PlayerId(2)]
    );
    for (meta, answer) in [first, second] {
        let before = restored.state.clone();
        assert!(restored.submit_tracked(meta, answer.clone()).replayed);
        assert_eq!(restored.state, before);
        let impostor = MagicCommandMeta {
            actor: ActorId(999),
            ..meta
        };
        assert!(!restored.submit_tracked(impostor, answer).replayed);
        assert_eq!(restored.state, before);
    }
}

#[test]
fn ordered_targeted_triggers_place_one_at_a_time_and_skip_missing_completions() {
    const OUBLIETTE: &str = "c753e9e3-9374-4e3c-8622-94576a8c1da3";
    let source = include_str!("../../../../fixtures/cards/sets/ARN/candidates.jsonl")
        .lines()
        .find(|line| line.contains(OUBLIETTE))
        .expect("pinned source");
    for with_target in [false, true] {
        let mut engine = engine(&format!("{CARDS}\n{source}"));
        let mut command = 1;
        let target = with_target.then(|| cast(&mut engine, &mut command, PlayerId(1)));
        let ability = engine
            .pack
            .default_face(engine.pack.id_for_oracle(OUBLIETTE).expect("card"))
            .expect("face")
            .abilities
            .iter()
            .filter_map(|id| engine.pack.catalog().ability(*id))
            .find(|ability| ability.trigger.is_some())
            .expect("targeted trigger")
            .clone();
        let source = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, AURA);
        // Queue observations directly: this test owns placement, not ETB detection.
        let observed = vec![
            super::super::triggers::ObservedTrigger {
                address: engine.state.active_flow_address(),
                ability,
                source: ObjectReference::Live(source),
                controller: PlayerId(1),
                caused_by: engine.state.next_event,
                captured: vec![],
            };
            2
        ];
        // The other player's command owns these placement decisions.
        let origin = meta(&engine, PlayerId(2), command);
        let mutations = super::super::triggers::enqueue_triggers(&engine.state, observed)
            .expect("observations");
        let outcome = engine.commit(origin, RulesSource::Rule(RuleTag(603)), mutations);
        committed(&outcome);
        engine.idempotency.insert(
            (origin.actor, origin.command_id),
            crate::StoredOutcome {
                meta: origin,
                command: MagicCommand::PassPriority,
                resumes: vec![],
                outcome,
            },
        );
        engine.set_work_budget(1).unwrap();
        order(&mut engine, false);
        let Some(target) = target else {
            assert!(engine.stack_objects().is_empty());
            assert!(engine.active_flow().pending_triggers.is_empty());
            assert!(engine.pending_target_decision().is_none());
            assert_eq!(engine.priority_holder(), Some(PlayerId(1)));
            continue;
        };
        for placed in 1..=2 {
            assert_eq!(engine.stack_objects().len(), placed);
            assert_eq!(engine.active_flow().pending_triggers.len(), 2 - placed);
            assert!(engine.priority_holder().is_none());
            let pending = engine.pending_target_decision().expect("one target cursor");
            let answer = pending
                .choose_single(Target::Object(target))
                .expect("eligible creature");
            let mut restored = MagicEngine::from_serialization_record(
                engine.pack.clone(),
                engine.serialization_record(),
            )
            .expect("restore between placements");
            let meta = answer_meta(&engine, PlayerId(1));
            assert_ne!(meta.actor, origin.actor);
            committed(&engine.submit(meta, answer.clone()));
            committed(&restored.submit(meta, answer.clone()));
            assert_eq!(
                engine.serialization_record(),
                restored.serialization_record()
            );
            assert!(restored.submit_tracked(meta, answer).replayed);
        }
        assert!(engine.pending_target_decision().is_none());
        assert_eq!(engine.priority_holder(), Some(PlayerId(1)));
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("placement replay"),
            engine.state
        );
    }
}

#[test]
fn bounded_trigger_order_commands_execute_every_real_upkeep_order() {
    let mut prepared = engine(CARDS);
    let mut command = 1;
    cast(&mut prepared, &mut command, PlayerId(1));
    reach_order(&mut prepared, &mut command);
    let before = prepared.serialization_record();
    let pending = prepared.pending_trigger_order_decision().unwrap();
    let view = prepared.project(pending.authority);
    let orders = view.bounded_choice_commands(1024).unwrap();
    let native = pending.bounded_orders(1024).unwrap();
    assert!(orders.complete && native.complete);
    assert_eq!(orders.choices.len(), 2);
    assert_eq!(view.bounded_choice_commands(0).unwrap().choices.len(), 0);
    assert!(!view.bounded_choice_commands(0).unwrap().complete);
    for (order, ids) in orders.choices.iter().zip(native.choices) {
        assert_eq!(Some(order.clone()), pending.choose(ids.clone()));
        let mut child = prepared.clone();
        let meta = answer_meta(&child, pending.player);
        committed(&child.submit(meta, order.clone()));
        let actual = child
            .objects_in(child.location(ZoneKind::Stack, None))
            .iter()
            .map(|id| match &child.state.objects().get(*id).unwrap().role {
                ObjectRole::StackAbility(ability) => match ability.kind {
                    crate::state::StackAbilityKind::Triggered { trigger } => trigger,
                    _ => panic!("trigger kind"),
                },
                _ => panic!("stack role"),
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, ids);
        assert!(child.pending_trigger_order_decision().is_none());
    }
    let mut unauthorized = view.clone();
    unauthorized.viewer = PlayerId(2);
    assert_eq!(
        unauthorized.bounded_choice_commands(1),
        Err(crate::DecisionEnumerationError::InvalidRequest)
    );
    assert!(
        prepared
            .project(PlayerId(2))
            .bounded_choice_commands(1)
            .is_err()
    );
    assert_eq!(prepared.serialization_record(), before);
}

pub(in crate::game) fn prepared_for_semantic(next_trigger: u64) -> MagicEngine {
    let mut prepared = engine(CARDS);
    prepared.state.next_trigger = crate::state::TriggerId(next_trigger);
    prepared.initial_state = crate::game::share_state(prepared.state.clone());
    let mut command = 1;
    cast(&mut prepared, &mut command, PlayerId(1));
    reach_order(&mut prepared, &mut command);
    prepared
}

pub(in crate::game) fn prepared_for_recipient_root(next_trigger: u64) -> MagicEngine {
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{AURA_SOURCE}")).expect("trigger pack");
    let card = pack.id_for_oracle(TETRAVUS).expect("source");
    let mut cards = vec![crate::PuzzleCard {
        definition: card,
        owner: PlayerId(1),
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }];
    cards.push(crate::PuzzleCard {
        definition: card,
        owner: PlayerId(2),
        zone: ZoneKind::Hand,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    });
    for owner in [PlayerId(1), PlayerId(2)] {
        cards.extend((0..8).map(|_| crate::PuzzleCard {
            definition: card,
            owner,
            zone: ZoneKind::Library,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }));
    }
    let mut prepared = MagicEngine::new_puzzle(
        MatchId(*b"trigger-root----"),
        [95; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    prepared.state.next_trigger = crate::state::TriggerId(next_trigger);
    prepared.initial_state = crate::game::share_state(prepared.state.clone());
    let mut command = 1;
    reach_order(&mut prepared, &mut command);
    prepared
}

#[path = "trigger_boundary_tests.rs"]
mod boundary_tests;
