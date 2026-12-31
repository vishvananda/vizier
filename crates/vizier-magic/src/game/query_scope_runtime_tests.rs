use super::*;
use crate::game::evaluator::{EvaluationError, ProgramEffect, RuntimeValue, evaluate};
use crate::state::{
    AttackOrigin, AttackerAssignment, BlockStatus, CombatId, CombatStage, CombatState, DamageEvent,
    DamageRecipient, DamageSourceAssignment, DefenderRef, ObjectRole, RegionPlacement,
    ZoneChangeRequest,
};
use vizier_content_magic::PermanentType;
use vizier_core::EventSeq;
use vizier_rules::{Capability, Operation, Program, ProgramKind, QueryKind, Register, ValueType};

pub(super) fn assert_foreign_reference(query: RulesQuery<'_>, foreign: &ObjectReference) {
    let query: &dyn RuntimeQueries = &query;
    assert_eq!(
        query.current_object(foreign),
        crate::game::evaluator::RuntimeLookup::Absent
    );
    assert_eq!(query.object_owner(foreign), None);
    assert_eq!(query.object_controller(foreign), None);
    assert_eq!(query.object_mana_value(foreign), None);
    assert_eq!(query.object_toughness(foreign), None);
    assert_eq!(query.object_is_token(foreign), None);
    assert_eq!(
        query.object_has_permanent_type(foreign, PermanentType::Creature),
        None
    );
    assert_eq!(
        query.object_has_basic_land_type(foreign, vizier_content_magic::BasicLandType::Forest),
        None
    );
    assert_eq!(query.object_has_subtype(foreign, "Soldier"), None);
    assert_eq!(
        query.object_has_keyword(foreign, vizier_content_magic::GrantedKeyword::Flying),
        None
    );
    assert_eq!(query.object_is_attacking(foreign), None);
    assert_eq!(query.object_is_blocking(foreign), None);
    assert_eq!(query.object_attacked_this_turn(foreign), None);
    assert_eq!(
        query.object_continuously_controlled_by_since_turn_start(foreign, PlayerId(1)),
        None
    );
    assert_eq!(
        query.object_was_blocked_only_by_this_combat(foreign, foreign),
        None
    );
    assert_eq!(query.object_was_created_by(foreign, foreign), None);
    assert_eq!(
        query.related_objects(foreign, vizier_rules::ObjectRelationKind::CombatOpponent),
        None
    );
    assert_eq!(query.object_stored_integer(foreign, 0, 7), None);
    assert_eq!(query.object_chosen_basic_land_type(foreign), None);
    assert_eq!(
        query.ability_activations_this_turn(
            foreign,
            vizier_content_magic::AbilityDefId::from_index(0)
        ),
        None
    );
    let battlefield = query
        .region(vizier_rules::RegionKind::Battlefield, None)
        .unwrap();
    assert_eq!(query.object_in_region(foreign, battlefield), None);
    if let ObjectReference::Live(object) = foreign {
        let target = TargetRef::Object(*object);
        assert!(!query.target_is_legal(0, &target));
        assert_eq!(query.target_owner(&target), None);
        assert_eq!(query.target_controller(&target), None);
        assert_eq!(query.target_power(&target), None);
        assert_eq!(query.object_counter_count(&target, 1), None);
        assert_eq!(
            query.objects_above_source_by_card_type_count(
                &target,
                &[PermanentType::Creature],
                false
            ),
            None
        );
    }
}

fn evaluate_number(
    query: RulesQuery<'_>,
    kind: QueryKind,
    inputs: Vec<(ValueType, RuntimeValue)>,
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    let player = Register::new(0, ValueType::Player);
    let arguments = inputs
        .iter()
        .enumerate()
        .map(|(index, (kind, _))| Register::new(u16::try_from(index + 1).unwrap(), *kind))
        .collect::<Vec<_>>();
    let amount = Register::new(u16::try_from(arguments.len() + 1).unwrap(), ValueType::Int);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: std::iter::once(player)
            .chain(arguments.iter().copied())
            .collect(),
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery, Capability::LifeChangeProposal].into(),
        operations: vec![
            Operation::Query {
                out: amount,
                kind,
                inputs: arguments,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    };
    evaluate(
        &query,
        query.pack.ruleset(),
        &program,
        std::iter::once(RuntimeValue::Player(PlayerId(1)))
            .chain(inputs.into_iter().map(|(_, value)| value))
            .collect(),
    )
}

fn number(amount: i64) -> Vec<ProgramEffect> {
    vec![ProgramEffect::LifeChange {
        player: PlayerId(1),
        amount,
    }]
}

#[test]
fn evaluator_undefined_toughness_needs_a_live_or_retained_object() {
    let mut engine = engine();
    let land = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, FOREST);
    let land = move_card(&mut engine, land, ZoneKind::Battlefield);
    let live = ObjectReference::Live(land);
    assert_eq!(engine.rules_query().object_toughness(&live), Some(0));
    move_card(&mut engine, land, ZoneKind::Graveyard);
    let retained = ObjectReference::LastKnown(known_id(&engine, land));
    let query = engine.rules_query();
    assert_eq!(query.object_toughness(&live), None);
    assert_eq!(query.object_toughness(&retained), Some(0));
}

#[test]
fn evaluator_death_counts_require_a_known_selector_and_player() {
    use vizier_rules::CreatureDeathFilter;
    let engine = engine();
    let kind = QueryKind::FilteredCreatureDeathsThisTurn;
    let run = |tag, player| {
        evaluate_number(
            engine.rules_query(),
            kind,
            vec![
                (ValueType::Player, RuntimeValue::Player(PlayerId(player))),
                (ValueType::Int, RuntimeValue::Int(tag)),
            ],
        )
    };
    for filter in CreatureDeathFilter::ALL {
        assert_eq!(run(i64::from(filter.tag()), 1), Ok(number(0)));
        assert_eq!(
            run(i64::from(filter.tag()), 99),
            Err(EvaluationError::MissingStateQuery(kind))
        );
    }
    for tag in [-1, 0, 6, 255, 256, 257] {
        assert_eq!(run(tag, 1), Err(EvaluationError::MissingStateQuery(kind)));
    }
}

#[test]
fn starting_life_uses_the_requested_players_setup_instead_of_current_life() {
    let mut engine = engine();
    let game = engine.state.active_game_id();
    let players = &mut engine.state.instances.get_mut(game).unwrap().players;
    for (player, starting) in [(PlayerId(1), 30), (PlayerId(2), 17)] {
        let row = players.get_mut(&player).unwrap();
        row.starting_life = starting.into();
        row.life = 4.into();
    }
    let kind = QueryKind::PlayerStartingLife;
    let read = |id| {
        evaluate_number(
            engine.rules_query(),
            kind,
            vec![(ValueType::Player, RuntimeValue::Player(PlayerId(id)))],
        )
    };
    assert_eq!(read(1), Ok(number(30)));
    assert_eq!(read(2), Ok(number(17)));
    assert_eq!(read(99), Err(EvaluationError::MissingStateQuery(kind)));
}

#[test]
fn evaluator_spell_counts_reject_unknown_and_out_of_range_selectors() {
    let engine = engine();
    let kind = QueryKind::PlayerSpellsCastThisTurn;
    let evaluate = |tag| {
        evaluate_number(
            engine.rules_query(),
            kind,
            vec![
                (ValueType::Player, RuntimeValue::Player(PlayerId(1))),
                (ValueType::Int, RuntimeValue::Int(tag)),
            ],
        )
    };
    assert_eq!(evaluate(0), Ok(number(0)));
    for qualifier in vizier_content_magic::SpellCastQualifier::ALL {
        assert_eq!(evaluate(i64::from(qualifier.tag())), Ok(number(0)));
    }
    for tag in [-1, 255, 256, 257] {
        assert_eq!(evaluate(tag), Err(EvaluationError::MissingStateQuery(kind)));
    }
}

fn counter_query(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    evaluate_number(
        query,
        QueryKind::ObjectCounterCount,
        vec![
            (
                ValueType::Target,
                RuntimeValue::Target(TargetRef::Object(object)),
            ),
            (ValueType::Int, RuntimeValue::Int(1)),
        ],
    )
}

fn assert_departed_banded_attacker_still_selects_its_surviving_bandmate() {
    let mut engine = engine();
    let source = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOLDIER);
    let source = move_card(&mut engine, source, ZoneKind::Battlefield);
    let bandmate = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOLDIER);
    let bandmate = move_card(&mut engine, bandmate, ZoneKind::Battlefield);
    let address = engine.state.active_flow_address();
    engine
        .state
        .instances
        .get_mut(address.game)
        .expect("active game")
        .flows
        .get_mut(address.flow)
        .expect("active flow")
        .combat = Some(vizier_core::Shared::new(CombatState {
        id: CombatId(1),
        phase_owner: PlayerId(1),
        attacking_players: vec![PlayerId(1)],
        defending_players: vec![PlayerId(2)],
        declared_defenders: std::collections::BTreeSet::new(),
        player_attacks: std::collections::BTreeSet::new(),
        had_attackers: true,
        stage: CombatStage::AttackersDeclared,
        attackers: vec![
            AttackerAssignment {
                attacker: source,
                controller: PlayerId(1),
                origin: AttackOrigin::Declared,
                declared_defender: DefenderRef::Player(PlayerId(2)),
                current_defender: Some(DefenderRef::Player(PlayerId(2))),
                defending_player: PlayerId(2),
                declared_at: EventSeq(0),
                block_status: BlockStatus::Unblocked,
                band: Some(crate::state::BandId(1)),
                blockers_seen: std::collections::BTreeSet::default(),
            },
            AttackerAssignment {
                attacker: bandmate,
                controller: PlayerId(1),
                origin: AttackOrigin::Declared,
                declared_defender: DefenderRef::Player(PlayerId(2)),
                current_defender: Some(DefenderRef::Player(PlayerId(2))),
                defending_player: PlayerId(2),
                declared_at: EventSeq(0),
                block_status: BlockStatus::Unblocked,
                band: Some(crate::state::BandId(1)),
                blockers_seen: std::collections::BTreeSet::default(),
            },
        ],
        blockers: Vec::new(),
        damage_step: None,
    }));
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            source,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("source departure");
    let source_last_known = std::sync::Arc::make_mut(&mut engine.state.last_known)
        .insert(batch.transitions[0].last_known.clone())
        .expect("last-known snapshot");
    let query = engine.rules_query();
    assert_eq!(
        RuntimeQueries::related_objects(
            &query,
            &ObjectReference::LastKnown(source_last_known),
            vizier_rules::ObjectRelationKind::CombatBandmate,
        ),
        Some(vec![ObjectReference::Live(bandmate)]),
    );
}

#[test]
fn evaluator_counters_are_scoped_and_keep_phasing_semantics() {
    crate::game::draw_life_count::tests::devotion_counts_each_colored_symbol_once();
    crate::game::draw_life_count::tests::copied_mana_cost_is_bound_before_the_source_changes();
    crate::game::source_counter_condition::tests::source_counter_condition_preserves_departure_counters_in_lki();
    crate::game::countered_creatures::tests::count_uses_current_control_type_counter_kind_and_phasing();
    let mut engine = engine();
    let player = PlayerId(1);
    let parent = engine.state.active_flow_address();
    let card = object_in(&engine, Some(player), ZoneKind::Hand, SOLDIER);
    let child_card = object_in(&engine, Some(player), ZoneKind::Hand, APE);
    let card = move_card(&mut engine, card, ZoneKind::Battlefield);
    select_child(&mut engine);
    let child_card = move_card(&mut engine, child_card, ZoneKind::Battlefield);
    for (object, count) in [(card, 3), (child_card, 7)] {
        committed(&engine.commit(
            meta(&engine, player, 0),
            RulesSource::Rule(RuleTag(998)),
            vec![MagicEventKind::ObjectCounterChanged {
                object,
                kind: crate::game::PLUS_ONE_PLUS_ONE_COUNTER,
                before: GameInt::ZERO,
                after: GameInt::new(count),
                by: None,
            }],
        ));
    }
    let parent_query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
    let counter = vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag();
    assert_eq!(
        parent_query.controlled_creatures_with_counter_count(player, counter),
        Some(1)
    );
    assert_eq!(
        engine
            .rules_query()
            .controlled_creatures_with_counter_count(player, counter),
        Some(1)
    );
    assert_eq!(counter_query(parent_query, card), Ok(number(3)));
    assert_eq!(
        counter_query(engine.rules_query(), child_card),
        Ok(number(7))
    );
    assert_eq!(
        counter_query(parent_query, child_card),
        Err(EvaluationError::MissingStateQuery(
            QueryKind::ObjectCounterCount
        ))
    );
    assert_eq!(
        counter_query(engine.rules_query(), card),
        Err(EvaluationError::MissingStateQuery(
            QueryKind::ObjectCounterCount
        ))
    );
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(child_card).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.phased_out = true;
    assert_eq!(
        engine
            .rules_query()
            .controlled_creatures_with_counter_count(player, counter),
        Some(0)
    );
    let parent_query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
    assert_eq!(
        parent_query.controlled_creatures_with_counter_count(player, counter),
        Some(1)
    );
    assert_eq!(
        counter_query(engine.rules_query(), child_card),
        Ok(number(0))
    );
    assert_eq!(
        counter_query(
            engine.rules_query(),
            ObjectId::from_parts(child_card.slot, child_card.generation + 1)
        ),
        Err(EvaluationError::MissingStateQuery(
            QueryKind::ObjectCounterCount
        ))
    );
    assert_departed_banded_attacker_still_selects_its_surviving_bandmate();
}

fn deal_damage(engine: &mut MagicEngine, source: ObjectId, game: GameInstanceId, amount: i64) {
    committed(&engine.commit(
        meta(engine, PlayerId(1), 0),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::DamageDealt(DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Player {
                    game,
                    player: PlayerId(2),
                    amount: GameInt::new(amount),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: Vec::new(),
        })],
    ));
}

fn damage_query(query: RulesQuery<'_>) -> Result<Vec<ProgramEffect>, EvaluationError> {
    evaluate_number(
        query,
        QueryKind::PlayerDamageByPermanentTypeThisTurn,
        vec![
            (ValueType::Player, RuntimeValue::Player(PlayerId(2))),
            (
                ValueType::Int,
                RuntimeValue::Int(i64::from(PermanentType::Creature.runtime_bit())),
            ),
        ],
    )
}

#[test]
fn evaluator_history_filters_the_game_before_reading_damage_sources() {
    let mut engine = engine();
    let player = PlayerId(1);
    let parent = engine.state.active_flow_address();
    let parent_card = object_in(&engine, Some(player), ZoneKind::Hand, SOLDIER);
    let child_card = object_in(&engine, Some(player), ZoneKind::Hand, APE);
    let parent_card = move_card(&mut engine, parent_card, ZoneKind::Battlefield);
    let child = select_child(&mut engine);
    let child_card = move_card(&mut engine, child_card, ZoneKind::Battlefield);
    assert_eq!(
        engine.active_flow().turn.turn,
        engine.state.flow_context(parent).unwrap().flow().turn.turn
    );
    deal_damage(&mut engine, parent_card, parent.game, 3);
    assert_eq!(damage_query(engine.rules_query()), Ok(number(0)));
    deal_damage(&mut engine, child_card, child.game, 5);
    let parent_query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
    assert_eq!(damage_query(parent_query), Ok(number(3)));
    assert_eq!(damage_query(engine.rules_query()), Ok(number(5)));
    assert_eq!(
        RuntimeQueries::player_damage_this_turn(&parent_query, PlayerId(2)),
        Some(3)
    );
    assert_eq!(
        RuntimeQueries::player_damage_this_turn(&engine.rules_query(), PlayerId(2)),
        Some(5)
    );
    let state_only = RulesQuery::for_flow(
        &engine.state,
        child,
        &engine.pack,
        &engine.characteristic_rules,
    )
    .unwrap();
    // The state records the damage, so a query without the history reads it.
    assert_eq!(damage_query(state_only), Ok(number(5)));
    assert_eq!(
        RuntimeQueries::creatures_died_this_turn(&state_only),
        Some(0)
    );
    assert_eq!(engine.state.active_flow_address(), child);
}

#[test]
fn evaluator_death_history_rejects_same_region_in_a_different_game() {
    let mut engine = engine();
    let player = PlayerId(1);
    let parent = engine.state.active_flow_address();
    let dying = object_in(&engine, Some(player), ZoneKind::Hand, SOLDIER);
    let transferred = object_in(&engine, Some(player), ZoneKind::Hand, APE);
    let dying = move_card(&mut engine, dying, ZoneKind::Battlefield);
    let transferred = move_card(&mut engine, transferred, ZoneKind::Battlefield);
    let child = select_child(&mut engine);
    let parent_graveyard = RulesQuery::for_engine_flow(&engine, parent)
        .unwrap()
        .location(ZoneKind::Graveyard, Some(player));
    let child_graveyard = engine.location(ZoneKind::Graveyard, Some(player));
    assert_eq!(
        parent_graveyard, child_graveyard,
        "region IDs are game-local"
    );
    let batch = engine
        .zone_batch(&[
            ZoneChangeRequest::move_to(
                dying,
                parent.game,
                parent_graveyard,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            ),
            ZoneChangeRequest::move_to(
                transferred,
                child.game,
                child_graveyard,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            ),
        ])
        .unwrap();
    committed(&engine.commit(
        meta(&engine, player, 0),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
    for filter in vizier_rules::CreatureDeathFilter::ALL {
        let inputs = vec![
            (ValueType::Player, RuntimeValue::Player(player)),
            (ValueType::Int, RuntimeValue::Int(i64::from(filter.tag()))),
        ];
        let kind = QueryKind::FilteredCreatureDeathsThisTurn;
        assert_eq!(
            evaluate_number(
                RulesQuery::for_engine_flow(&engine, parent).unwrap(),
                kind,
                inputs.clone()
            ),
            Ok(number(1))
        );
        assert_eq!(
            evaluate_number(engine.rules_query(), kind, inputs),
            Ok(number(0))
        );
    }
    assert_eq!(
        evaluate_number(
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            QueryKind::CreaturesDiedThisTurn,
            vec![]
        ),
        Ok(number(1))
    );
    assert_eq!(
        evaluate_number(
            engine.rules_query(),
            QueryKind::CreaturesDiedThisTurn,
            vec![]
        ),
        Ok(number(0))
    );
}

#[test]
fn compiled_trigger_conditions_use_the_observed_game_not_the_selected_game() {
    crate::game::corrupted_tests::continuous_keyword_grant_tracks_counter_changes();
    crate::game::corrupted_tests::live_threshold_excludes_controller_teammates_and_departed_opponents();
    crate::game::raid_tests::raid_history_counts_declarations_after_the_attacker_leaves_and_expires_next_turn();
    crate::game::raid_tests::an_empty_attacker_declaration_does_not_satisfy_raid();
    crate::game::raid_tests::raid_entry_condition_is_checked_at_trigger_time_and_again_on_resolution();
    crate::game::raid_tests::raid_mixed_mana_trigger_keeps_every_color_in_one_committed_pool_change(
    );
    let shadow = "c358b9e2-524c-434b-b3fa-74d2aa6d1df7";
    let source = r#"{"oracle_id":"c358b9e2-524c-434b-b3fa-74d2aa6d1df7","name":"Nether Shadow","layout":"normal","mana_cost":"{B}{B}","type_line":"Creature — Spirit","oracle_text":"Haste\nAt the beginning of your upkeep, if this card is in your graveyard with three or more creature cards above it, you may put this card onto the battlefield.","power":"1","toughness":"1","keywords":["Haste"]}"#;
    let pack = CardPack::from_json_lines(&format!("{SCOPE_CARDS}\n{source}")).unwrap();
    let deck =
        [shadow, SOLDIER, SOLDIER, SOLDIER].map(|oracle| pack.id_for_oracle(oracle).unwrap());
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"scoped-trigger01"),
        [31; 32],
        pack,
        [(PlayerId(1), deck.to_vec()), (PlayerId(2), deck.to_vec())],
        deck.len(),
    )
    .unwrap();
    let player = PlayerId(1);
    let parent = engine.state.active_flow_address();
    let object = object_in(&engine, Some(player), ZoneKind::Hand, shadow);
    let object = move_card(&mut engine, object, ZoneKind::Graveyard);
    for _ in 0..3 {
        let creature = object_in(&engine, Some(player), ZoneKind::Hand, SOLDIER);
        move_card(&mut engine, creature, ZoneKind::Graveyard);
    }
    let definition = engine.pack.id_for_oracle(shadow).unwrap();
    let ability = (*engine
        .pack
        .abilities(definition)
        .iter()
        .find(|ability| ability.trigger.is_some())
        .unwrap())
    .clone();
    let holds = |engine: &MagicEngine| {
        crate::game::trigger_condition::boundary_holds(
            engine.rules_query(),
            &ObjectReference::Live(object),
            player,
            &ability,
        )
    };
    assert_eq!(holds(&engine), Ok(true));
    let child = select_child(&mut engine);
    assert_eq!(
        holds(&engine),
        Ok(false),
        "child cannot inspect a parent source"
    );
    let mut observed = vec![crate::game::triggers::ObservedTrigger {
        address: parent,
        ability,
        source: ObjectReference::Live(object),
        controller: player,
        caused_by: vizier_core::EventSeq(0),
        captured: Vec::new(),
    }];
    crate::game::trigger_condition::retain_intervening_triggers(
        &engine.state,
        engine.query_environment(),
        &mut observed,
    )
    .unwrap();
    assert_eq!(
        observed.len(),
        1,
        "deferred parent condition retains its own scope"
    );
    assert_eq!(engine.state.active_flow_address(), child);
}
