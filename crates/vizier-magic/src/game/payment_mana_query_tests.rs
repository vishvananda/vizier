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
fn produced_color_uses_replaced_units_and_ignores_unrelated_mana() {
    use super::color::produced_color;
    use crate::state::ManaKind;
    let (engine, activation, other) = fixture("Query Forest");
    let source = ObjectReference::Live(activation.source);
    let mut own = engine.checked_mana_unit(activation).unwrap().unwrap();
    let mut bonus = own.clone();
    bonus.source = ObjectReference::Live(other);
    own.kind = ManaKind::Red;
    assert_eq!(
        produced_color(&[bonus.clone(), own.clone()], &source).unwrap(),
        Some(ManaKind::Red)
    );
    own.kind = ManaKind::Colorless;
    assert_eq!(produced_color(&[own, bonus], &source).unwrap(), None);
    assert_eq!(produced_color(&[], &source).unwrap(), None);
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

fn whole_tap_fixture(
    copies: usize,
    announced: bool,
) -> (MagicEngine, ManaAbilityActivation, ObjectId) {
    let extra = r#"{"oracle_id":"00000000-0000-4000-8000-000000000992","name":"Query Change","layout":"normal","mana_cost":"{B}","type_line":"Enchantment","oracle_text":"If a land is tapped for mana, it produces {B} instead of any other type and amount."}
{"oracle_id":"00000000-0000-4000-8000-000000000993","name":"Query Double","layout":"normal","mana_cost":"{G}","type_line":"Enchantment","oracle_text":"If you tap a permanent for mana, it produces twice as much of that mana instead."}
{"oracle_id":"00000000-0000-4000-8000-000000000994","name":"Query Discard","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}, Discard a card: Add {G}."}"#;
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{extra}")).unwrap();
    let player = PlayerId(1);
    let card = |name, zone| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner: player,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let land = if announced {
        "Query Discard"
    } else {
        "Query Forest"
    };
    let mut cards = vec![
        card(land, ZoneKind::Battlefield),
        card("Query Change", ZoneKind::Battlefield),
        card("Query Change", ZoneKind::Hand),
    ];
    cards.extend((0..copies).map(|_| card("Query Double", ZoneKind::Battlefield)));
    let engine = MagicEngine::new_puzzle(
        MatchId([194; 16]),
        [194; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)))[0];
    let tap = ManaAbilityActivation {
        source,
        ability_ordinal: 0,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    };
    (engine, tap, spell)
}

#[test]
fn whole_tap_overflow_cannot_be_offered_planned_or_announced() {
    use crate::game::test_support::Driver;
    use crate::game::{AbilityActivation, MagicCommand, MagicOutcome};
    use crate::state::{ManaKind, ManaRequirement};

    let player = PlayerId(1);
    for announced in [false, true] {
        let (engine, tap, spell) = whole_tap_fixture(63, announced);
        let before = engine.serialization_record();
        assert_eq!(
            engine.effective_mana_ability_kind_choices(tap.source, tap.ability_ordinal),
            Err(EngineFault::ManaAbilityEffect)
        );
        assert!(engine.available_priority_mana_abilities(player).is_empty());
        assert!(
            engine
                .potential_counted_mana_abilities(player, false)
                .is_empty()
        );
        let requirements = [ManaRequirement::Generic(1_i64.into())];
        assert_eq!(
            engine.auto_pay_plan_with_selected(player, spell, &requirements, &[]),
            None
        );
        if !announced {
            // A checked cost query still sees the error after the offer memo is warm.
            assert_eq!(
                engine.validate_recipient_payment_mana_queries(player),
                Err(SimulationError::RulesFault(EngineFault::ManaAbilityEffect))
            );
        }
        let mut commands = vec![MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: tap.source,
                ability_ordinal: 0,
            },
        }];
        for mana_kind in [
            None,
            Some(ManaKind::Green.into()),
            Some(ManaPick::Replacement {
                kind: ManaKind::Black,
                amount_index: 0,
            }),
        ] {
            commands.push(MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation { mana_kind, ..tap },
            });
        }
        for command in commands {
            let mut projection = crate::ViewerProjection::for_player_view(player, 7);
            assert!(
                engine
                    .player_view_action_for_command(&mut projection, player, &command)
                    .is_err()
            );
            let mut branch = engine.clone();
            let outcome = Driver::new().submit(&mut branch, player, command, String::new());
            assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
            assert_eq!(branch.state(), engine.state());
        }
        assert_eq!(engine.serialization_record(), before);
    }
}

#[test]
fn whole_tap_announcements_share_checked_amounts_and_reject_stale_indices() {
    use crate::game::MagicCommand;
    use crate::state::ManaKind;

    let player = PlayerId(1);
    let (engine, _, _) = whole_tap_fixture(2, true);
    let mut projection = crate::ViewerProjection::for_player_view(player, 7);
    let view = engine.project_with(&mut projection);
    let labels = view
        .actions
        .iter()
        .filter_map(|offer| {
            if let Some(ManaPick::Replacement {
                kind: ManaKind::Black,
                amount_index,
            }) = offer.mana_kind
            {
                Some((amount_index, offer.label.as_str()))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        [(0, "Add {B}"), (1, "Add {B}{B}"), (2, "Add {B}{B}{B}{B}")]
    );
    let (engine, tap, _) = whole_tap_fixture(0, false);
    let command = |mana_kind| MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation { mana_kind, ..tap },
    };
    let mut projection = crate::ViewerProjection::for_player_view(player, 7);
    assert!(
        engine
            .player_view_action_for_command(&mut projection, player, &command(None))
            .is_ok()
    );
    let stale = ManaPick::Replacement {
        kind: ManaKind::Black,
        amount_index: 0,
    };
    assert!(
        engine
            .player_view_action_for_command(&mut projection, player, &command(Some(stale)))
            .is_err()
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
