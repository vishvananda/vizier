//! Engine- and CardPack-backed state unit tests relocated from `vizier-magic-state`
//! so the state crate stays free of `MagicEngine` and `CardPack` dependencies.

use std::collections::BTreeSet;

use vizier_content_magic::{
    CardDefId, CardTypeChangeMode, CardTypeId, CharacteristicCount, PermanentType, ProgramId,
};
use vizier_core::{DeterministicRng, EventSeq, MatchId, ObjectId, PlayerId};
use vizier_rules::ProposalKind;

use crate::state::characteristics::{
    ApplicableEffectPart, CharacteristicEffectApplication, CharacteristicEffectOperation,
    CharacteristicError, CharacteristicRules, apply_captured_card_type_change,
    apply_card_type_change, apply_supertype_effect, assert_color_alternative_substitution,
    controller_hand_empty, controller_life_at_most, object_characteristic_count, order_effects,
};
use crate::state::{
    CardComponentState, CardLikeRepresentation, ComponentOrigin, ComponentOwner, ContinuousLayer,
    CopyState, DamageState, DiscardCause, Duration, EffectId, EffectKind, EffectKindId,
    EffectState, GameInt, MagicEventKind, MagicState, ManaExpiry, ManaKind, ManaRestrictionId,
    ManaUnit, ObjectReference, ObjectRole, PermanentState, PowerToughnessLayer, PrintedSourceCache,
    ProposalError, RegionScope, ReplacementClassId, ReplacementEffect, Representation, RuleTag,
    RulesSource, SeatId, StateContentError, Timestamp, TypedValue, UNTAP_STEP_RESTRICTION_CLASS,
    UNTAP_STEP_RESTRICTION_PREDICATE, ZoneKind, ZoneMoveReason, base_static_contribution_scopes,
    derive_copiable_values, ensure_event_proposal_resolved, ensure_event_proposal_resolved_checked,
    ensure_proposal_families_resolved, profile, untap_step_restricted, validate_pinned_content,
    zone_change_proposal_kinds,
};
use crate::{CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::{PuzzleCard, PuzzleSetup};

pub(super) fn source_controller_hand_size_counts_only_cards_in_that_player_hand() {
    let source = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f901",
        "name":"Generic Hand Size Source",
        "layout":"normal",
        "type_line":"Creature",
        "oracle_text":"",
        "power":"2",
        "toughness":"2"
    })
    .to_string();
    let filler = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f902",
        "name":"Generic Hand Size Filler",
        "layout":"normal",
        "type_line":"Basic Land — Forest",
        "oracle_text":""
    })
    .to_string();
    let pack = CardPack::from_json_lines(&format!("{source}\n{filler}")).unwrap();
    let source_definition = pack
        .id_for_oracle("00000000-0000-4000-8000-00000000f901")
        .unwrap();
    let filler_definition = pack
        .id_for_oracle("00000000-0000-4000-8000-00000000f902")
        .unwrap();
    let puzzle = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let engine = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [1; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                puzzle(source_definition, PlayerId(1), ZoneKind::Battlefield),
                puzzle(filler_definition, PlayerId(1), ZoneKind::Hand),
                puzzle(filler_definition, PlayerId(1), ZoneKind::Hand),
                puzzle(filler_definition, PlayerId(2), ZoneKind::Hand),
                puzzle(filler_definition, PlayerId(1), ZoneKind::Graveyard),
            ],
        },
    )
    .unwrap();
    let state = engine.state();
    let subject = state
        .objects()
        .iter()
        .find_map(|(id, object)| {
            (object
                .representation
                .card_like()
                .and_then(CardLikeRepresentation::card_definition)
                == Some(source_definition)
                && matches!(object.role, ObjectRole::Permanent(_)))
            .then_some(id)
        })
        .unwrap();

    let count = object_characteristic_count(
        state,
        engine.card_pack().catalog(),
        &CharacteristicRules::default(),
        subject,
        CharacteristicCount::SourceControllerHandSize,
    )
    .unwrap();

    assert_eq!(count.get(), 2);
}

pub(super) fn replacing_creature_type_keeps_supertypes_and_replaces_creature_subtypes() {
    super::characteristics::chosen_type_replacement_keeps_noncreature_subtypes_and_other_characteristics();
    let sources = [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000a21","name":"Generic Legendary Human","layout":"normal","type_line":"Legendary Creature — Human Warrior","power":"3","toughness":"4"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000a22","name":"Generic Frog","layout":"normal","type_line":"Creature — Frog","power":"1","toughness":"1"}"#,
    ];
    let pack = CardPack::from_json_lines(&sources.join("\n")).unwrap();
    let human = pack.id_for_name("Generic Legendary Human").unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([41; 16]),
        [42; 32],
        pack,
        [
            (PlayerId(1), vec![human, human]),
            (PlayerId(2), vec![human, human]),
        ],
        2,
    )
    .unwrap();
    let object = engine.state.objects().iter().next().unwrap().0;
    let catalog = engine.pack.catalog();
    let frog = catalog.registries.subtypes.id_for("Frog").unwrap();
    let mut current = engine.current_characteristics(object).unwrap();

    apply_card_type_change(
        catalog,
        &mut current,
        PermanentType::Creature.runtime_bit(),
        CardTypeChangeMode::Replace,
        Some(frog),
    )
    .unwrap();

    assert_eq!(current.type_line.card_types.len(), 1);
    assert_eq!(
        catalog
            .registries
            .card_types
            .get(current.type_line.card_types[0])
            .unwrap()
            .external_id,
        "Creature"
    );
    assert!(
        current.type_line.supertypes.iter().any(|id| catalog
            .registries
            .supertypes
            .get(*id)
            .unwrap()
            .external_id
            == "Legendary")
    );
    assert_eq!(current.type_line.subtypes, vec![frog]);
}

#[test]
fn subtype_only_amass_changes_accumulate_on_exact_incarnation() {
    source_controller_hand_size_counts_only_cards_in_that_player_hand();
    replacing_creature_type_keeps_supertypes_and_replaces_creature_subtypes();
    super::characteristics::basic_land_replacement_obeys_ability_layers();
    crate::state::characteristics::effect_card_types_selected_tests::replace_card_types_and_subtypes_preserves_supertypes();
    crate::state::characteristics::effect_card_types_selected_tests::retained_card_types_and_subtypes_are_added_once();
    let sources = [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000a11","name":"Generic Army","layout":"normal","type_line":"Creature — Army","power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000a12","name":"Generic Orc","layout":"normal","type_line":"Creature — Orc","power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000a13","name":"Generic Goblin","layout":"normal","type_line":"Creature — Goblin","power":"1","toughness":"1"}"#,
    ];
    let pack = CardPack::from_json_lines(&sources.join("\n")).unwrap();
    let army = pack.id_for_name("Generic Army").unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([31; 16]),
        [32; 32],
        pack,
        [
            (PlayerId(1), vec![army, army]),
            (PlayerId(2), vec![army, army]),
        ],
        2,
    )
    .unwrap();
    let objects = engine
        .state
        .objects()
        .iter()
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    let target = objects[0];
    let other = objects[1];
    let baseline = engine.current_characteristics(target).unwrap();
    let mut current = baseline.clone();
    let operation = CharacteristicEffectOperation::ChangeCapturedCardTypes {
        target_capture: 0,
        card_types_capture: 1,
        type_change_capture: 2,
        subtype_capture: 3,
    };
    let catalog = engine.pack.catalog();
    assert_color_alternative_substitution(catalog);
    for name in ["Orc", "Goblin", "Orc"] {
        let subtype = catalog.registries.subtypes.id_for(name).unwrap();
        let captures = vec![
            TypedValue::Object(ObjectReference::Live(target)),
            TypedValue::Integer(0_i64.into()),
            TypedValue::Integer(
                vizier_content_magic::CardTypeChangeMode::RetainExisting
                    .runtime_tag()
                    .into(),
            ),
            TypedValue::Integer(i64::from(subtype.index()).into()),
        ];
        apply_captured_card_type_change(catalog, &captures, target, &mut current, operation)
            .unwrap();
        assert!(current.type_line.subtypes.contains(&subtype));
        assert_eq!(current.type_line.card_types, baseline.type_line.card_types);
        let mut independent = baseline.clone();
        apply_captured_card_type_change(catalog, &captures, other, &mut independent, operation)
            .unwrap();
        assert_eq!(independent, baseline);
        let mut reentered = baseline.clone();
        let successor = ObjectId::from_parts(target.slot, target.generation + 1);
        apply_captured_card_type_change(catalog, &captures, successor, &mut reentered, operation)
            .unwrap();
        assert_eq!(reentered, baseline);
    }
    assert_eq!(current.type_line.subtypes.len(), 3);
}

#[test]
fn switch_application_work_is_linear_and_matches_parity_reference() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000ca75","name":"Scale Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":""}"#;
    let pack = CardPack::from_json_lines(source).unwrap();
    let card = pack.id_for_name("Scale Witness").unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([118; 16]),
        [118; 32],
        pack,
        [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
        1,
    )
    .unwrap();
    let object = engine.state.objects().iter().next().unwrap().0;
    let baseline = engine.current_characteristics(object).unwrap();
    let captured = [TypedValue::Object(ObjectReference::Live(object))];
    let operation = EffectKindId(101);
    let mut rules = CharacteristicRules::default();
    rules
        .register_effect_operation(
            operation,
            CharacteristicEffectOperation::SwitchPowerToughness { target_capture: 0 },
        )
        .unwrap();
    let application = CharacteristicEffectApplication {
        state: &engine.state,
        catalog: engine.pack.catalog(),
        rules: &rules,
        object,
    };
    for size in [50_usize, 200, 800] {
        let parts = (0..size)
            .map(|index| ApplicableEffectPart {
                operation,
                captures: &captured,
                layer: ContinuousLayer::PowerToughness(PowerToughnessLayer::Switch),
                timestamp: Timestamp(u64::try_from(index).unwrap()),
                effect: EffectId::from_parts(u32::try_from(index).unwrap(), 1),
                part: 0,
                depends_on: &[],
                reads: &[],
                writes: &[],
            })
            .collect::<Vec<_>>();
        let mut current = baseline.clone();
        profile::begin_transition_counts();
        application.apply(&parts, &mut current, None).unwrap();
        let counts = profile::finish_transition_counts();
        assert_eq!(counts.characteristic_effect_applications, size);
        let expected = if size % 2 == 0 {
            (baseline.power, baseline.toughness)
        } else {
            (baseline.toughness, baseline.power)
        };
        assert_eq!((current.power, current.toughness), expected);
        let mut reference = baseline.clone();
        application
            .apply(&order_effects(parts), &mut reference, None)
            .unwrap();
        assert_eq!(current, reference);
    }
}

pub(super) fn hand_condition_tracks_control_and_current_zone_only() {
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004101","name":"Generic Empty Hand Creature","layout":"normal","type_line":"Creature","power":"2","toughness":"3","oracle_text":"Hellbent — This creature gets +3/+2 as long as you have no cards in hand.","keywords":["Hellbent"]});
    let prop = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004102","name":"Generic Hand Artifact","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}."});
    let pack = CardPack::from_json_lines(&format!("{source}\n{prop}")).unwrap();
    let source_def = pack
        .id_for_oracle("00000000-0000-4000-8000-000000004101")
        .unwrap();
    let prop_def = pack
        .id_for_oracle("00000000-0000-4000-8000-000000004102")
        .unwrap();
    let puzzle = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let engine = MagicEngine::new_puzzle(
        MatchId([85; 16]),
        [1; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                puzzle(source_def, PlayerId(1), ZoneKind::Battlefield),
                puzzle(prop_def, PlayerId(2), ZoneKind::Hand),
                puzzle(prop_def, PlayerId(1), ZoneKind::Graveyard),
            ],
        },
    )
    .unwrap();
    let mut state = engine.state().clone();
    let source = state
        .objects()
        .iter()
        .find_map(|(id, object)| matches!(object.role, ObjectRole::Permanent(_)).then_some(id))
        .unwrap();
    let catalog = engine.card_pack().catalog();
    let rules = CharacteristicRules::default();
    assert!(controller_hand_empty(&state, catalog, &rules, source).unwrap());
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(source).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.base_controller = PlayerId(2);
    assert!(
        !controller_hand_empty(&state, catalog, &rules, source).unwrap(),
        "control changes the observed hand without changing ownership"
    );
    let game = state.instances.get(state.root_game).unwrap();
    let hand = game
        .regions
        .iter()
        .find_map(|(id, region)| {
            (region.kind == ZoneKind::Hand && region.scope == RegionScope::Player(PlayerId(2)))
                .then_some(id)
        })
        .unwrap();
    let graveyard = game
        .regions
        .iter()
        .find_map(|(id, region)| {
            (region.kind == ZoneKind::Graveyard && region.scope == RegionScope::Player(PlayerId(2)))
                .then_some(id)
        })
        .unwrap();
    let card = state
        .objects()
        .iter()
        .find_map(|(id, object)| (object.location.region == hand).then_some(id))
        .unwrap();
    state.objects_mut().get_mut(card).unwrap().location.region = graveyard;
    assert!(
        controller_hand_empty(&state, catalog, &rules, source).unwrap(),
        "departing hand disables the near miss"
    );
}

pub(super) fn life_guard_tracks_current_controller_and_inclusive_threshold() {
    let card = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009802", "name":"Generic Life Guard", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"3", "oracle_text":"Fateful hour — As long as you have 5 or less life, other creatures you control get +1/+4.", "keywords":["Fateful hour"]});
    let pack = CardPack::from_json_lines(&card.to_string()).unwrap();
    let definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009802")
        .unwrap();
    let engine = MagicEngine::new_puzzle(
        MatchId([86; 16]),
        [1; 32],
        pack,
        &PuzzleSetup {
            life: [5, 6],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let mut state = engine.state().clone();
    let source = state
        .objects()
        .iter()
        .find_map(|(id, obj)| matches!(obj.role, ObjectRole::Permanent(_)).then_some(id))
        .unwrap();
    let catalog = engine.card_pack().catalog();
    let rules = CharacteristicRules::default();
    assert!(controller_life_at_most(&state, catalog, &rules, source, 5).unwrap());
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(source).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.base_controller = PlayerId(2);
    assert!(!controller_life_at_most(&state, catalog, &rules, source, 5).unwrap());
    for life in [4, 5, 6] {
        state
            .instances
            .get_mut(state.root_game)
            .unwrap()
            .players
            .get_mut(&PlayerId(2))
            .unwrap()
            .life = life.into();
        assert_eq!(
            controller_life_at_most(&state, catalog, &rules, source, 5).unwrap(),
            life <= 5
        );
    }
}

#[test]
fn absent_valid_supertype_removal_is_noop_but_invalid_tags_and_grants_fail() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb56","name":"Ordinary Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}"#;
    let pack = CardPack::from_json_lines(source).unwrap();
    assert!(
        pack.catalog()
            .registries
            .supertypes
            .id_for("Snow")
            .is_none()
    );
    let card = pack.id_for_name("Ordinary Forest").unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([125; 16]),
        [125; 32],
        pack,
        [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
        1,
    )
    .unwrap();
    let object = engine.state.objects().iter().next().unwrap().0;
    let before = engine.current_characteristics(object).unwrap();
    let capture = |tag: i64| {
        vec![
            TypedValue::Object(ObjectReference::Live(object)),
            TypedValue::Integer(tag.into()),
        ]
    };
    let remove = CharacteristicEffectOperation::RemoveSupertype {
        target_capture: 0,
        supertype_capture: 1,
    };
    let grant = CharacteristicEffectOperation::GrantSupertype {
        target_capture: 0,
        supertype_capture: 1,
    };
    let valid = capture(vizier_content_magic::Supertype::Snow.runtime_tag());
    let invalid = capture(i64::MAX);
    let mut current = before.clone();
    apply_supertype_effect(engine.pack.catalog(), remove, &valid, object, &mut current).unwrap();
    assert_eq!(current, before);
    assert!(matches!(
        apply_supertype_effect(
            engine.pack.catalog(),
            remove,
            &invalid,
            object,
            &mut current
        ),
        Err(CharacteristicError::InvalidEffectCapture)
    ));
    assert!(matches!(
        apply_supertype_effect(engine.pack.catalog(), grant, &valid, object, &mut current),
        Err(CharacteristicError::UnknownEffectSelector)
    ));
    assert!(matches!(
        apply_supertype_effect(
            engine.pack.catalog(),
            remove,
            &valid[..1],
            object,
            &mut current
        ),
        Err(CharacteristicError::MissingEffectCapture)
    ));
}

const VALIDATION_CARD: &str = r#"{"id":"00000000-0000-0000-0000-000000000001","oracle_id":"00000000-0000-0000-0000-000000000002","name":"Audit Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","colors":["G"],"color_identity":["G"]}"#;

#[test]
fn pinned_content_rejects_unknown_definitions() {
    let pack = CardPack::from_json_lines(VALIDATION_CARD).expect("cardpack");
    let match_id = MatchId([7; 16]);
    let rng = DeterministicRng::new(match_id, [8; 32], 1).snapshot();
    let mut state =
        MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("state");
    state.header.cardpack_hash = pack.canonical_hash();
    state.header.ruleset_hash = pack.ruleset().hash();
    std::sync::Arc::make_mut(&mut state.components)
        .insert_with(|id| CardComponentState {
            id,
            owner: ComponentOwner::Player(PlayerId(1)),
            definition: CardDefId::from_index(99),
            origin: ComponentOrigin::Deck {
                seat: SeatId(0),
                slot: 0,
            },
            current_object: None,
            designations: Vec::new(),
        })
        .expect("component");

    assert_eq!(
        validate_pinned_content(&state, &pack),
        Err(StateContentError::UnknownCardDefinition)
    );
}

#[test]
fn pinned_content_rejects_unknown_mana_restriction_card_types() {
    let pack = CardPack::from_json_lines(VALIDATION_CARD).expect("cardpack");
    let match_id = MatchId([9; 16]);
    let rng = DeterministicRng::new(match_id, [10; 32], 1).snapshot();
    let mut state =
        MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("state");
    state.header.cardpack_hash = pack.canonical_hash();
    state.header.ruleset_hash = pack.ruleset().hash();
    let restriction = ManaRestrictionId::cast_spell_with_card_type(CardTypeId::from_index(99))
        .expect("encodable card type");
    state
        .instances
        .get_mut(state.root_game)
        .expect("root game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .mana
        .push(ManaUnit {
            kind: ManaKind::Colorless,
            amount: GameInt::new(1),
            source: ObjectReference::Live(ObjectId::from_parts(0, 1)),
            produced_by: EventSeq(0),
            restrictions: vec![restriction],
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Never,
        });

    assert_eq!(
        validate_pinned_content(&state, &pack),
        Err(StateContentError::UnknownSemantic)
    );
}

fn state_with_permanent() -> (MagicState, ObjectId) {
    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)"}"#,
    )
    .expect("land definition");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([45; 16]),
        [46; 32],
        pack,
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
        1,
    )
    .expect("engine");
    let card = engine
        .state()
        .objects()
        .iter()
        .find_map(|(id, _)| (engine.object_owner(id) == Some(PlayerId(1))).then_some(id))
        .expect("land in hand");
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: vizier_core::ClientCommandId(1),
            actor: vizier_core::ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        },
        MagicCommand::PlayLand { object: card },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let state = engine.serialization_record().state;
    let target = state
        .objects()
        .iter()
        .find_map(|(id, object)| matches!(object.role, ObjectRole::Permanent(_)).then_some(id))
        .expect("played land");
    (state, target)
}

#[test]
fn discard_and_tap_state_families_intercept_in_one_ordered_pipeline() {
    let (mut state, target) = state_with_permanent();
    let game = state.root_game;
    for (proposal, priority) in [
        (ProposalKind::ZoneMove, 3),
        (ProposalKind::Discard, 1),
        (ProposalKind::TapState, 2),
    ] {
        state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: RulesSource::Rule(RuleTag(2)),
                controller: None,
                created_at: Timestamp(1),
                duration: Duration::Permanent,
                program: ProgramId::from_index(1),
                kind: EffectKind::Replacement(ReplacementEffect {
                    proposal_kind: proposal,
                    predicate: None,
                    priority: ReplacementClassId(priority),
                    remaining: Some(GameInt::new(1)),
                }),
                captured: Vec::new(),
            })
            .expect("effect");
    }

    let event = MagicEventKind::LifeChanged {
        game,
        player: PlayerId(1),
        before: GameInt::new(20),
        after: GameInt::new(19),
    };
    let error = ensure_proposal_families_resolved(
        &state,
        &event,
        vec![ProposalKind::ZoneMove, ProposalKind::Discard],
        &BTreeSet::new(),
        false,
    )
    .expect_err("discard interception");
    let ProposalError::Unhandled { proposals, effects } = error else {
        panic!("expected unresolved interception");
    };
    assert_eq!(
        proposals,
        vec![ProposalKind::ZoneMove, ProposalKind::Discard]
    );
    assert_eq!(
        effects
            .iter()
            .map(|value| value.proposal)
            .collect::<Vec<_>>(),
        vec![ProposalKind::Discard, ProposalKind::ZoneMove]
    );

    let before = PermanentState {
        base_controller: PlayerId(1),
        controlled_since: Timestamp(1),
        tapped: false,
        tap_state_epoch: Timestamp(1),
        phased_out: false,
        damage: DamageState {
            marked: GameInt::ZERO,
            deathtouch_sources: Vec::new(),
            last_marked_at: None,
        },
        battlefield_timestamp: Timestamp(1),
        last_declared_attacker_turn: None,
    };
    let mut after = before.clone();
    after.set_tapped(true, Timestamp(2));
    let tap = MagicEventKind::PermanentChanged {
        object: target,
        before,
        after,
        tapped_by: None,
    };
    let error = ensure_event_proposal_resolved(&state, &tap, &BTreeSet::new())
        .expect_err("tap interception");
    let ProposalError::Unhandled { proposals, effects } = error else {
        panic!("expected unresolved interception");
    };
    assert_eq!(proposals, vec![ProposalKind::TapState]);
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0].proposal, ProposalKind::TapState);

    assert_eq!(
        zone_change_proposal_kinds(&[ZoneMoveReason::Discard(DiscardCause::Effect)]),
        vec![ProposalKind::ZoneMove, ProposalKind::Discard]
    );
}

#[test]
fn untap_step_restriction_uses_index_but_does_not_intercept_explicit_untap() {
    let (mut state, target) = state_with_permanent();
    let game = state.root_game;
    state
        .effects_mut()
        .insert_with(|id| EffectState {
            id,
            game,
            flow: None,
            source: RulesSource::Rule(RuleTag(45)),
            controller: Some(PlayerId(1)),
            created_at: Timestamp(1),
            duration: Duration::Permanent,
            program: ProgramId::from_index(1),
            kind: EffectKind::Replacement(ReplacementEffect {
                proposal_kind: ProposalKind::TapState,
                predicate: Some(UNTAP_STEP_RESTRICTION_PREDICATE),
                priority: UNTAP_STEP_RESTRICTION_CLASS,
                remaining: None,
            }),
            captured: vec![TypedValue::Object(ObjectReference::Live(target))],
        })
        .expect("effect");

    assert!(untap_step_restricted(&state, target, PlayerId(1), true).expect("checked index"));
    assert!(
        !untap_step_restricted(&state, ObjectId::from_parts(5, 1), PlayerId(1), true)
            .expect("different target")
    );

    let before = PermanentState {
        base_controller: PlayerId(1),
        controlled_since: Timestamp(1),
        tapped: true,
        tap_state_epoch: Timestamp(1),
        phased_out: false,
        damage: DamageState {
            marked: GameInt::ZERO,
            deathtouch_sources: Vec::new(),
            last_marked_at: None,
        },
        battlefield_timestamp: Timestamp(1),
        last_declared_attacker_turn: None,
    };
    let mut after = before.clone();
    after.set_tapped(false, Timestamp(2));
    let explicit_untap = MagicEventKind::PermanentChanged {
        object: target,
        before,
        after,
        tapped_by: None,
    };
    ensure_event_proposal_resolved_checked(&state, &explicit_untap, &BTreeSet::new())
        .expect("explicit untap is not intercepted");
}

#[test]
fn shared_printed_inputs_keep_zone_and_copy_semantics() {
    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000991","name":"Cache Blessing","layout":"normal","mana_cost":"{W}{W}","type_line":"Enchantment","oracle_text":"White creatures get +1/+1."}"#,
    )
    .unwrap();
    let definition = pack.id_for_name("Cache Blessing").unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([73; 16]),
        [74; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: [ZoneKind::Battlefield, ZoneKind::Battlefield, ZoneKind::Hand]
                .into_iter()
                .map(|zone| PuzzleCard {
                    definition,
                    owner: PlayerId(1),
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let mut cache = PrintedSourceCache::default();
    let ids = engine
        .state
        .active_objects()
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    for id in &ids {
        let object = engine.state.objects().get(*id).unwrap();
        let expected = base_static_contribution_scopes(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            *id,
        )
        .unwrap();
        assert_eq!(
            cache
                .scopes(
                    &engine.state,
                    engine.pack.catalog(),
                    &engine.characteristic_rules,
                    *id,
                    object
                )
                .unwrap(),
            expected
        );
    }
    assert_eq!(
        cache.entry_count(),
        2,
        "battlefield and hand have different static scopes"
    );
    let id = *ids
        .iter()
        .find(|id| {
            matches!(
                engine.state.objects().get(**id).unwrap().role,
                ObjectRole::Permanent(_)
            )
        })
        .unwrap();
    let mut copiable = derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        id,
    )
    .unwrap();
    copiable.abilities.clear();
    let timestamp = engine.state.next_timestamp;
    let Representation::CardLike(card) = &mut engine
        .state
        .objects_mut()
        .get_mut(id)
        .unwrap()
        .representation
    else {
        panic!("card");
    };
    card.copy = Some(Box::new(CopyState {
        copiable,
        copied_from: ObjectReference::Live(id),
        creator: None,
        established_at: timestamp,
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    }));
    let object = engine.state.objects().get(id).unwrap();
    let copied = cache
        .scopes(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            id,
            object,
        )
        .unwrap();
    assert!(
        !copied.0,
        "copy values cannot inherit the printed source's abilities"
    );
}
