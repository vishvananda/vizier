use super::*;
use crate::state::Representation;
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_content_magic::FaceDefId;
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_rules::LandManaScope;

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000991","name":"Query Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}"#;

fn fixture(name: &str) -> (MagicEngine, ManaAbilityActivation, ObjectId) {
    let pack = CardPack::from_json_lines(CARDS).expect("mana query pack");
    let engine = MagicEngine::new_puzzle(
        MatchId([193; 16]),
        [193; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: [(name, PlayerId(1)), ("Query Forest", PlayerId(2))]
                .map(|(name, owner)| PuzzleCard {
                    definition: pack.id_for_name(name).expect("definition"),
                    owner,
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .to_vec(),
        },
    )
    .expect("puzzle");
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let [source, opponent] = battlefield else {
        panic!("two public permanents");
    };
    let activation = ManaAbilityActivation {
        source: *source,
        ability_ordinal: 0,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    };
    let opponent = *opponent;
    (engine, activation, opponent)
}

fn invalidate_face(engine: &mut MagicEngine, object: ObjectId) {
    let Representation::CardLike(card) = &mut engine
        .state
        .objects_mut()
        .get_mut(object)
        .expect("object")
        .representation
    else {
        panic!("card");
    };
    card.face.face = FaceDefId::from_index(u32::MAX);
}

#[test]
fn checked_mana_keeps_complete_native_results_and_state_unchanged() {
    let (engine, activation, _) = fixture("Query Forest");
    let before = engine.serialization_record();
    let unit = engine
        .checked_mana_unit(activation)
        .expect("query")
        .expect("unit");
    assert_eq!(unit.kind, crate::state::ManaKind::Green);
    assert_eq!(
        engine.checked_mana_units(activation).expect("units"),
        vec![unit]
    );
    engine
        .validate_recipient_payment_mana_queries(PlayerId(1))
        .expect("cost domain");
    assert_eq!(engine.serialization_record(), before);
}

#[test]
fn several_production_effect_units_are_not_a_scalar_query_failure() {
    let (engine, activation, _) = fixture("Query Forest");
    let effects = [crate::state::ManaKind::Red, crate::state::ManaKind::Green].map(|kind| {
        ProgramEffect::CoreAction(CoreActionEffect::AddResource {
            player: PlayerId(1),
            kind,
            amount: 1,
            expires: crate::state::ManaExpiry::Step,
        })
    });
    let units = engine
        .mana_units_from_effects(activation, &effects)
        .expect("production query")
        .expect("resource prefix");
    assert_eq!(units.len(), 2);
    assert_eq!(units[0].kind, crate::state::ManaKind::Red);
    assert_eq!(units[1].kind, crate::state::ManaKind::Green);
    let empty = classify_mana_production(Vec::new());
    assert_eq!(empty, ManaProductionQuery::NoProduction);
    assert!(empty.units().is_empty());
    let multiple = classify_mana_production(units.clone());
    assert_eq!(multiple, ManaProductionQuery::Multiple(units.clone()));
    assert_eq!(multiple.units(), units);
    let life = || ProgramEffect::LifeChange {
        player: PlayerId(1),
        amount: 1,
    };
    let damage = |player| ProgramEffect::Damage {
        target: crate::state::TargetRef::Player(player),
        amount: 1,
    };
    let [red, green] = effects;
    let of = |effects: &[ProgramEffect]| engine.mana_units_from_effects(activation, effects);
    // A change of life may follow the mana and adds no unit. It stands alone
    // when the amount of mana is zero.
    assert_eq!(of(&[life()]), Ok(Some(Vec::new())));
    assert_eq!(of(&[red.clone(), green, life()]), Ok(Some(units)));
    // Mana does not follow another effect, and the ability damages nobody but
    // its controller.
    let refused = Err(EngineFault::ManaAbilityShape);
    assert_eq!(of(&[life(), red.clone()]), refused);
    assert_eq!(of(&[damage(PlayerId(2))]), refused);
    assert_eq!(of(&[red, damage(PlayerId(2))]), refused);
}

#[test]
fn verified_mana_failure_is_distinct_from_an_unavailable_query() {
    assert_eq!(
        classify_mana_evaluation(Ok(Vec::new())),
        Ok(Some(Vec::new()))
    );
    assert_eq!(
        classify_mana_evaluation(Err(EvaluationError::ExplicitFailure(7))),
        Ok(None)
    );
    assert_eq!(
        classify_mana_evaluation(Err(EvaluationError::UnavailableStateQuery(
            vizier_rules::QueryKind::CurrentObject,
        ))),
        Err(ManaProgramError::Evaluation(
            EvaluationError::UnavailableStateQuery(vizier_rules::QueryKind::CurrentObject),
        )),
    );
}

#[test]
fn failed_characteristics_do_not_keep_the_original_mana_kind() {
    let (mut engine, activation, _) = fixture("Query Forest");
    assert!(
        engine
            .checked_mana_unit(activation)
            .expect("initial query")
            .is_some()
    );
    invalidate_face(&mut engine, activation.source);
    assert_eq!(
        engine.land_tap_mana_replacements(activation.source),
        Err(EngineFault::Characteristics),
    );
    assert_eq!(
        engine.mana_effects(activation, None),
        Err(EngineFault::Characteristics)
    );
    for _ in 0..2 {
        // The memo preserves the error too; a cache hit cannot turn it into
        // a proven unavailable source or a valid empty production.
        assert_eq!(
            engine.checked_mana_unit(activation),
            Err(EngineFault::Characteristics)
        );
        assert_eq!(
            engine.checked_mana_units(activation),
            Err(EngineFault::Characteristics)
        );
    }
}

#[test]
fn opponent_land_query_distinguishes_false_from_failure() {
    let (mut engine, _, opponent) = fixture("Query Forest");
    let player = PlayerId(1);
    let scope = LandManaScope::Opponent;
    let kinds = engine
        .rules_query()
        .qualified_land_mana_kinds(player, scope)
        .expect("opposing land mana query");
    assert!(!kinds.contains(crate::state::ManaKind::Blue));
    assert!(kinds.contains(crate::state::ManaKind::Green));
    invalidate_face(&mut engine, opponent);
    assert_eq!(
        engine
            .rules_query()
            .qualified_land_mana_kinds(player, scope),
        Err(EngineFault::Characteristics)
    );
}

#[test]
fn cost_admission_cannot_hide_a_failed_source_in_an_infallible_projection() {
    let (mut engine, activation, _) = fixture("Query Forest");
    invalidate_face(&mut engine, activation.source);
    let before = engine.serialization_record();
    assert_eq!(
        engine.validate_recipient_payment_mana_queries(PlayerId(1)),
        Err(SimulationError::RulesFault(EngineFault::Characteristics)),
    );
    assert_eq!(engine.serialization_record(), before);
}

#[test]
fn payment_memos_keep_board_answers_but_expire_cursor_provenance() {
    use crate::game::payment_memo::{self as memo, Remembered};
    use crate::state::{
        CauseRef, CommittedEvent, EventProvenance, MagicEventKind, RuleTag, RulesSource,
        VisibilityScope, apply_committed_batch,
    };

    let (mut engine, activation, _) = fixture("Query Forest");
    let player = PlayerId(1);
    memo::remember_payable(&engine.state, player, 17, &[activation]);
    memo::remember_unit(
        &engine.state,
        activation,
        &Err(EngineFault::Characteristics),
    );
    memo::remember_pool(&engine.state, player, 17, None);
    let parent = engine.state.clone();
    let address = engine.state.active_flow_address();
    let priority = engine
        .state
        .active_flow_context()
        .unwrap()
        .flow()
        .priority
        .clone();
    let event = CommittedEvent {
        sequence: engine.state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(731)),
            cause: CauseRef::Rule(RuleTag(731)),
            parent: None,
            transaction: engine.state.next_transaction,
        },
        visibility: VisibilityScope::Private,
        kind: MagicEventKind::PriorityChanged {
            game: address.game,
            flow: address.flow,
            before: priority.clone(),
            after: priority,
        },
    };
    apply_committed_batch(&mut engine.state, &[event]).unwrap();
    assert_eq!(
        memo::payable(&engine.state, player, 17),
        Some(vec![activation])
    );
    assert!(matches!(
        memo::unit(&engine.state, activation),
        Remembered::Unknown
    ));
    assert!(matches!(
        memo::pool(&engine.state, player, 17),
        Remembered::Unknown
    ));
    assert!(matches!(
        memo::unit(&parent, activation),
        Remembered::Known(Err(_))
    ));
    assert!(matches!(
        memo::pool(&parent, player, 17),
        Remembered::Known(None)
    ));
    crate::state::forget_derived(&engine.state);
    assert_eq!(memo::payable(&engine.state, player, 17), None);
    assert_eq!(memo::payable(&parent, player, 17), Some(vec![activation]));
}
