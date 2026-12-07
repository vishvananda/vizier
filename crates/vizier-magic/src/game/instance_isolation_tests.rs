use super::*;
use crate::game::evaluator::RuntimeQueries;
use crate::state::{
    ContinuationId, DamageState, EffectKind, EffectState, FlowAddress, FlowStatus, GameInstanceId,
    GameInstanceState, GameInt, PermanentState, RegionPlacement, ReplacementClassId,
    ReplacementEffect, SuspendedParent, ZoneChangeRequest,
};
use vizier_rules::ProposalKind;

#[path = "subgame_aftermath_tests.rs"]
mod aftermath;
#[path = "subgame_setup_tests.rs"]
mod setup;
#[path = "subgame_start_tests.rs"]
mod start;
#[path = "subgame_terminal_tests.rs"]
mod terminal;

#[path = "query_scope_tests.rs"]
mod query_scope;

const BLESSING: &str = "00000000-0000-4000-8000-000000000901";
const SOLDIER: &str = "00000000-0000-4000-8000-000000000902";
const APE: &str = "00000000-0000-4000-8000-000000000903";
const SCOPE_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Scope Blessing","layout":"normal","mana_cost":"{W}{W}","type_line":"Enchantment","oracle_text":"White creatures get +1/+1."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Scope Soldier","layout":"normal","mana_cost":"{W}","type_line":"Creature — Soldier","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Scope Ape","layout":"normal","mana_cost":"{R}","type_line":"Creature — Ape","oracle_text":"This creature gets +1/+2 as long as you control a Forest.","power":"1","toughness":"1"}"#,
);

pub(in crate::game) fn engine() -> MagicEngine {
    let pack = isolated_pack(&format!("{CARDS}\n{SCOPE_CARDS}"));
    let deck = [FOREST, FOREST, SOLDIER, SOLDIER, BLESSING, APE, BOLT]
        .map(|oracle| pack.id_for_oracle(oracle).expect("card"));
    MagicEngine::new_with_opening_hands(
        MatchId(*b"subgame-scope-01"),
        [31; 32],
        pack,
        [(PlayerId(1), deck.to_vec()), (PlayerId(2), deck.to_vec())],
        deck.len(),
    )
    .expect("engine")
}

fn isolated_pack(source: &str) -> CardPack {
    // These unit fixtures create a bare second instance without a suspended
    // spell. Inspect its terminal state without enabling the parent-return
    // capability. Real subgame lifecycle tests use ordinary admitted packs.
    let complete = vizier_content_magic_compiler::default_ruleset().unwrap();
    let mut builder = vizier_rules::RulesetBuilder::new(complete.version());
    for capability in complete.capabilities() {
        if *capability != vizier_rules::Capability::Subgames {
            builder.provide_capability(*capability);
        }
    }
    for descriptor in complete.semantics() {
        if !descriptor
            .required_capabilities
            .contains(&vizier_rules::Capability::Subgames)
        {
            builder.register_semantic(descriptor.clone()).unwrap();
        }
    }
    for (operation, signature) in complete.native_registry().iter() {
        builder
            .register_native(operation, signature.clone())
            .unwrap();
    }
    let ruleset = builder.freeze().unwrap();
    let grammar = vizier_content_magic_compiler::OracleGrammarCompiler::shared().unwrap();
    let cards = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| grammar.compile_json_line(line, &ruleset).unwrap())
        .collect();
    let compiled = vizier_content_magic_compiler::compile_catalog(
        &ruleset,
        cards,
        None,
        vizier_content_magic_compiler::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    CardPack::from_compiled_catalog(compiled.catalog, compiled.ruleset, compiled.canonical_hash)
        .unwrap()
}

// This fixture builds a second rules context, not Shahrazad's lifecycle. The
// tests below exercise ordinary commands and reducers after that boundary.
pub(in crate::game) fn select_child(engine: &mut MagicEngine) -> FlowAddress {
    let parent = engine.state.active_flow_address();
    let game = GameInstanceId::from_index(u32::try_from(engine.state.instances.len()).unwrap());
    let (mut child, flow) = GameInstanceState::new(
        game,
        &TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], GameInt::new(20)),
    )
    .expect("fresh child");
    child.parent = Some(SuspendedParent {
        game: parent.game,
        flow: parent.flow,
        continuation: ContinuationId(1),
    });
    let child_flow = child.flows.get_mut(flow).unwrap();
    child_flow.turn = engine.active_flow().turn.clone();
    child_flow.priority = engine.active_flow().priority.clone();
    child_flow.status = FlowStatus::Runnable { ticket: 2 };
    engine
        .state
        .instances
        .get_mut(parent.game)
        .unwrap()
        .flows
        .get_mut(parent.flow)
        .unwrap()
        .status = FlowStatus::SuspendedBySubgame { child: game };
    assert_eq!(engine.state.instances.insert(child).unwrap(), game);
    let address = FlowAddress { game, flow };
    engine.state.scheduler.active = address;
    engine.state.scheduler.runnable = [address].into();
    engine.state.scheduler.current = None;
    engine.state.scheduler.next_ticket = 3;
    engine.state.validate().expect("isolated instance graph");
    reset_history(engine);
    address
}

fn reset_history(engine: &mut MagicEngine) {
    engine.batches.clear();
    engine.had_committed_batch = false;
    engine.last_priority_grant_cause = PriorityGrantCause::TurnBoundary;
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
}

pub(in crate::game) fn move_card(
    engine: &mut MagicEngine,
    object: ObjectId,
    zone: ZoneKind,
) -> ObjectId {
    // Fixture transfer crosses games; ordinary queries cannot inspect the origin.
    let owner = crate::game::query::owner(&engine.state, object).unwrap();
    let role = if zone == ZoneKind::Battlefield {
        let timestamp = engine.state.next_timestamp;
        ObjectRole::Permanent(PermanentState {
            base_controller: owner,
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: GameInt::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        })
    } else {
        ObjectRole::ZoneCard
    };
    let player = (zone != ZoneKind::Battlefield).then_some(owner);
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(zone, player),
            RegionPlacement::Top,
            role,
        )])
        .expect("fixture zone change");
    let successor = batch.transitions[0].successors[0].object.id;
    committed(&engine.commit(
        meta(engine, owner, 0),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
    reset_history(engine);
    successor
}

#[test]
fn creation_queries_reject_parent_live_and_last_known_references() {
    let mut engine = engine();
    let parent_live = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOLDIER);
    let parent_card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, FOREST);
    select_child(&mut engine);
    let child_card = move_card(&mut engine, parent_card, ZoneKind::Hand);
    let parent_last_known = engine
        .state
        .last_known
        .iter()
        .find(|(_, record)| record.object.id == parent_card)
        .map(|(id, _)| id)
        .expect("parent incarnation");
    let child = ObjectReference::Live(child_card);
    for parent in [
        ObjectReference::Live(parent_live),
        ObjectReference::LastKnown(parent_last_known),
    ] {
        for (object, creator) in [(&parent, &parent), (&parent, &child), (&child, &parent)] {
            assert_eq!(
                super::super::object_provenance::created_by(&engine, object, creator),
                None,
                "parent references are outside the selected game's query domain",
            );
        }
    }
    assert_eq!(
        super::super::object_provenance::created_by(&engine, &child, &child),
        Some(false),
        "an in-game nontoken has no creator",
    );
}

#[test]
fn child_commands_and_projection_cannot_use_parent_cards() {
    let mut engine = engine();
    let p1 = PlayerId(1);
    let forest = object_in(&engine, Some(p1), ZoneKind::Hand, FOREST);
    let parent_card = object_in(&engine, Some(p1), ZoneKind::Hand, SOLDIER);
    let mut viewer = ViewerProjection::new(p1, 1);
    let _ = engine.project_with(&mut viewer);
    let old_handle = viewer
        .issued_handle(parent_card)
        .expect("parent visible hand");
    let parent = engine.state.root_game;
    select_child(&mut engine);
    let forest = move_card(&mut engine, forest, ZoneKind::Hand);
    let initial = engine.state.clone();
    let frozen_parent = engine.state.instances.get(parent).unwrap().clone();
    let _ = engine.project_with(&mut viewer);
    assert_eq!(viewer.resolve(old_handle), None);
    assert!(viewer.issued_handle(forest).is_some());
    assert!(!engine.object_in_player_region(parent_card, ZoneKind::Hand, p1));
    assert!(!RuntimeQueries::target_is_legal(
        &engine.rules_query(),
        0,
        &TargetRef::Object(parent_card)
    ));
    assert!(matches!(
        engine.submit(
            meta(&engine, p1, 1),
            MagicCommand::CastSpell {
                object: parent_card,
            }
        ),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(engine.state, initial);
    committed(&engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::PlayLand { object: forest },
    ));
    let land = object_in(&engine, None, ZoneKind::Battlefield, FOREST);
    committed(&engine.submit(
        meta(&engine, p1, 3),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: land,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
    assert_eq!(engine.state.instances.get(parent), Some(&frozen_parent));
    assert_eq!(engine.state.root_game, parent);
    let replayed = MagicEngine::production_replay(initial, engine.batches()).expect("child replay");
    assert_eq!(replayed, engine.state);
    assert_eq!(replayed.canonical_hash(), engine.state.canonical_hash());
}

#[test]
fn characteristic_sources_and_basic_land_conditions_stay_in_their_game() {
    let mut engine = engine();
    let p1 = PlayerId(1);
    let blessing = object_in(&engine, Some(p1), ZoneKind::Hand, BLESSING);
    move_card(&mut engine, blessing, ZoneKind::Battlefield);
    let forest = object_in(&engine, Some(p1), ZoneKind::Hand, FOREST);
    move_card(&mut engine, forest, ZoneKind::Battlefield);
    let parent_soldier = object_in(&engine, Some(p1), ZoneKind::Hand, SOLDIER);
    let parent_soldier = move_card(&mut engine, parent_soldier, ZoneKind::Battlefield);
    let child_soldier = object_in(&engine, Some(p1), ZoneKind::Hand, SOLDIER);
    let ape = object_in(&engine, Some(p1), ZoneKind::Hand, APE);
    let child_forest = object_in(&engine, Some(p1), ZoneKind::Hand, FOREST);
    let parent = engine.state.active_flow_address();
    select_child(&mut engine);
    let child_soldier = move_card(&mut engine, child_soldier, ZoneKind::Battlefield);
    let ape = move_card(&mut engine, ape, ZoneKind::Battlefield);
    assert_eq!(
        crate::game::query::RulesQuery::for_flow(
            &engine.state,
            parent,
            &engine.pack,
            &engine.characteristic_rules,
        )
        .unwrap()
        .current_characteristics(parent_soldier)
        .unwrap()
        .power,
        Some(GameInt::new(3))
    );
    assert_eq!(
        engine.current_characteristics(child_soldier).unwrap().power,
        Some(GameInt::new(2))
    );
    assert_eq!(
        engine.current_characteristics(ape).unwrap().power,
        Some(GameInt::new(1))
    );
    assert_condition_query_isolation(&engine, parent_soldier, child_soldier, false);
    move_card(&mut engine, child_forest, ZoneKind::Battlefield);
    assert_eq!(
        engine.current_characteristics(ape).unwrap().power,
        Some(GameInt::new(2))
    );
    assert_condition_query_isolation(&engine, parent_soldier, child_soldier, true);
    assert!(!super::super::query::predicate_matches(
        &engine,
        &vizier_content_magic::TargetPredicate::Permanent,
        p1,
        None,
        &TargetRef::Object(parent_soldier),
    ));
}

fn assert_condition_query_isolation(
    engine: &MagicEngine,
    parent_source: vizier_core::ObjectId,
    child_source: vizier_core::ObjectId,
    child_has_forest: bool,
) {
    let catalog = engine.pack.catalog();
    let condition = vizier_content_magic::PermanentSetCondition {
        predicate: vizier_content_magic::PermanentSetPredicate {
            required_subtypes: vec![catalog.registries.subtypes.id_for("Forest").unwrap()],
            controller: Some(vizier_content_magic::PermanentSetController::SourceController),
            ..vizier_content_magic::PermanentSetPredicate::default()
        },
        quantifier: vizier_content_magic::PermanentSetQuantifier::AnyPermanent,
        negated: false,
    };
    for checked in [false, true] {
        let mut query = crate::state::CharacteristicQuery::cached(
            &engine.state,
            catalog,
            &engine.characteristic_rules,
            checked,
        );
        for _ in 0..2 {
            assert_eq!(query.condition_holds(parent_source, &condition), Ok(true));
            assert_eq!(
                query.condition_holds(child_source, &condition),
                Ok(child_has_forest),
            );
            for source in [parent_source, child_source] {
                assert_eq!(
                    query.derive(source),
                    crate::state::CharacteristicQuery::reference(
                        &engine.state,
                        catalog,
                        &engine.characteristic_rules,
                    )
                    .derive(source)
                );
            }
        }
    }
}

#[test]
fn parent_replacements_do_not_intercept_child_life_changes() {
    let mut engine = engine();
    let parent = engine.state.root_game;
    let child = select_child(&mut engine);
    let created_at = engine.state.next_timestamp;
    for game in [parent, child.game] {
        engine
            .state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: RulesSource::Rule(RuleTag(998)),
                controller: None,
                created_at,
                duration: Duration::Permanent,
                program: vizier_content_magic::ProgramId::from_index(0),
                kind: EffectKind::Replacement(ReplacementEffect {
                    proposal_kind: ProposalKind::LifeChange,
                    predicate: None,
                    priority: ReplacementClassId(1),
                    remaining: Some(GameInt::new(1)),
                }),
                captured: Vec::new(),
            })
            .unwrap();
    }
    engine.state.invalidate_proposal_effect_index();
    assert_eq!(engine.state.active_effects().count(), 1);
    for game in [parent, child.game] {
        let event = MagicEventKind::LifeChanged {
            game,
            player: PlayerId(1),
            before: GameInt::new(20),
            after: GameInt::new(10),
        };
        let intercepts = crate::state::proposal_interceptions(
            &engine.state,
            &event,
            ProposalKind::LifeChange,
            &std::collections::BTreeSet::new(),
        );
        assert_eq!(intercepts.len(), 1);
        assert_eq!(
            engine
                .state
                .effects()
                .get(intercepts[0].effect)
                .unwrap()
                .game,
            game
        );
    }
}

#[test]
fn pending_child_choice_restores_without_using_parent_execution() {
    let mut engine = engine();
    let p1 = PlayerId(1);
    let bolt = object_in(&engine, Some(p1), ZoneKind::Hand, BOLT);
    let child = select_child(&mut engine);
    let bolt = move_card(&mut engine, bolt, ZoneKind::Hand);
    engine
        .state
        .instances
        .get_mut(child.game)
        .unwrap()
        .players
        .get_mut(&p1)
        .unwrap()
        .unlimited_mana = true;
    reset_history(&mut engine);
    let parent = engine.state.root_instance().clone();
    let outcome = engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: bolt },
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target choice: {outcome:?}")
    };
    assert!(engine.in_flight.is_some());
    assert_eq!(engine.state.active_flow_address(), child);
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("checkpoint during child target choice");
    let command = decision
        .choose_single(Target::Player(PlayerId(2)))
        .expect("target");
    let original_outcome = engine.submit(meta(&engine, p1, 1), command.clone());
    let restored_outcome = restored.submit(meta(&restored, p1, 1), command);
    committed(&original_outcome);
    assert_eq!(original_outcome, restored_outcome);
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    let mut sequence = 2;
    pass(&mut restored, p1, &mut sequence);
    pass(&mut restored, PlayerId(2), &mut sequence);
    assert_eq!(restored.player(PlayerId(2)).unwrap().life, GameInt::new(17));
    assert_eq!(restored.state.root_instance(), &parent);
}
