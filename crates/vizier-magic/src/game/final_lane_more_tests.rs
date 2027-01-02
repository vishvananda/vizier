use super::*;

#[test]
fn illusionary_mask_reveals_for_combat_calculation_and_damage() {
    crate::game::transform::tests::assert_face_pair();
    let (engine, _, _, permanent) = resolve_masked_phantom(MatchId(*b"mask-damage-0001"));
    let before = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opaque opponent graph before reveal");
    assert!(before.battlefield.iter().any(|row| matches!(
        &row.representation,
        crate::SemanticRowRepresentation::OpaqueFaceDown(_)
    )));
    assert_eq!(
        crate::state::derive_characteristics(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            permanent,
        )
        .expect("face-down combat characteristics")
        .power,
        Some(2_i64.into())
    );
    let mut combat_calculation = std::borrow::Cow::Borrowed(&engine);
    let mut reveal_events = Vec::new();
    super::super::super::face_down_cast::apply_combat_reveals(
        &mut combat_calculation,
        [permanent],
        &mut reveal_events,
    )
    .expect("reveal calculation");
    assert_eq!(
        crate::state::derive_characteristics(
            &combat_calculation.state,
            combat_calculation.pack.catalog(),
            &combat_calculation.characteristic_rules,
            permanent,
        )
        .expect("face-up combat characteristics")
        .power,
        Some(3_i64.into())
    );
    // The card came from its player's hand, and the pack has a card that
    // reads the acts of a player. So the turn-up is also that player's act.
    assert!(matches!(
        reveal_events.as_slice(),
        [
            MagicEventKind::FaceStateChanged { object, .. },
            MagicEventKind::KeywordActionPerformed {
                player: PlayerId(1),
                action: crate::state::PerformedKeywordAction::TurnPermanentFaceUp,
                ..
            },
        ] if *object == permanent
    ));

    assert!(matches!(combat_calculation, std::borrow::Cow::Owned(_)));
    let mut already_revealed = std::borrow::Cow::Borrowed(&*combat_calculation);
    let mut repeat_events = Vec::new();
    super::super::super::face_down_cast::apply_combat_reveals(
        &mut already_revealed,
        [permanent],
        &mut repeat_events,
    )
    .expect("already revealed combat");
    assert!(matches!(already_revealed, std::borrow::Cow::Borrowed(_)));
    assert!(repeat_events.is_empty());

    let mut damage_engine = engine.clone();
    let damage = crate::state::DamageEvent {
        results: Vec::new(),
        assignments: vec![crate::state::DamageSourceAssignment {
            source: ObjectReference::Live(permanent),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![crate::state::DamageRecipient::Object {
                object: permanent,
                amount: 1_i64.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    let outcome = damage_engine.commit_with_state_based(
        MagicCommandMeta {
            match_id: damage_engine.match_id(),
            command_id: ClientCommandId(1000),
            actor: ActorId(1000),
            player: PlayerId(1),
            base_revision: damage_engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(1000)),
        vec![MagicEventKind::DamageDealt(damage)],
        damage_engine.active_player().expect("active player"),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let damage_state = damage_engine
        .state
        .objects()
        .get(permanent)
        .expect("revealed damage source and recipient");
    assert_eq!(
        damage_state
            .representation
            .card_like()
            .expect("card-like permanent")
            .face
            .face_down,
        None
    );
    assert!(
        matches!(&damage_state.role, ObjectRole::Permanent(value) if value.damage.marked == 1_i64.into())
    );
    let events = &damage_engine.batches().last().expect("damage batch").events;
    let reveal = events
        .iter()
        .position(|event| matches!(event.kind, MagicEventKind::FaceStateChanged { object, .. } if object == permanent))
        .expect("face-up event");
    let damage = events
        .iter()
        .position(|event| matches!(event.kind, MagicEventKind::DamageDealt(_)))
        .expect("damage event");
    assert!(reveal < damage);
    let after = damage_engine
        .semantic_reference_graph(PlayerId(2))
        .expect("revealed opponent graph");
    assert!(after.battlefield.iter().any(|row| {
        row.representation.card_definition() == damage_engine.pack.id_for_oracle(PHANTOM_MONSTER)
            && !row.representation.is_face_down()
    }));
}

#[test]
fn illusionary_mask_reveals_before_tapping() {
    let (mut engine, _, mut driver, permanent) =
        resolve_masked_phantom(MatchId(*b"mask-twiddle-001"));
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;
    let twiddle = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, TWIDDLE);
    driver.cast_target(&mut engine, PlayerId(1), twiddle, Target::Object(permanent));
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let outcome = pass_once(&mut engine, &mut driver, PlayerId(2));
    let MagicOutcome::SuspendedTapState(tap) = outcome else {
        panic!("Twiddle tap choice: {outcome:?}");
    };
    driver.commit(&mut engine, PlayerId(1), tap.choose(true));

    let state = engine
        .state
        .objects()
        .get(permanent)
        .expect("revealed permanent");
    assert_eq!(
        state
            .representation
            .card_like()
            .expect("card-like permanent")
            .face
            .face_down,
        None
    );
    assert!(matches!(&state.role, ObjectRole::Permanent(value) if value.tapped));
    assert!(engine.object_has_keyword(permanent, "Flying"));
    let opponent = engine.project(PlayerId(2));
    let revealed = opponent
        .battlefield
        .iter()
        .find(|permanent| permanent.power == Some(3))
        .expect("revealed Phantom Monster");
    assert_eq!(
        revealed.definition,
        crate::VisiblePermanentDefinition::Card(
            engine.pack.id_for_oracle(PHANTOM_MONSTER).expect("Phantom")
        )
    );
    assert_eq!((revealed.power, revealed.toughness), (Some(3), Some(3)));
    let events = &engine.batches().last().expect("Twiddle batch").events;
    let reveal = events
        .iter()
        .position(|event| matches!(event.kind, MagicEventKind::FaceStateChanged { object, .. } if object == permanent))
        .expect("face-up event");
    let tap = events
        .iter()
        .position(|event| matches!(event.kind, MagicEventKind::PermanentChanged { object, ref before, ref after, .. } if object == permanent && !before.tapped && after.tapped))
        .expect("tap event");
    assert!(reveal < tap);
}

#[test]
fn a_face_down_cast_discloses_its_card_only_to_its_caster() {
    use crate::recipient::knowledge::KnowledgeChange;
    use crate::recipient::knowledge_batch::KnowledgeRecord;
    let (mut engine, _, mut driver, first, _) = setup_objects(
        MatchId(*b"face-down-knows1"),
        &[PHANTOM_MONSTER, TWIDDLE, ILLUSIONARY_MASK],
        &[BEARS],
        &[ILLUSIONARY_MASK],
        &[],
    );
    let mask = first[0];
    let phantom = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, PHANTOM_MONSTER);
    set_mask_mana(&mut engine, mask);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: mask,
                ability_ordinal: 0,
            },
        },
        "ActivateMask".to_owned(),
    );
    let MagicOutcome::SuspendedVariables(variables) = outcome else {
        panic!("Mask X choice: {outcome:?}");
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        variables.choose_x(4_i64.into()).expect("X=4"),
    );
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let decision = suspended_object(pass_once(&mut engine, &mut driver, PlayerId(2)));
    let before = engine.batches().len();
    driver.commit(
        &mut engine,
        PlayerId(1),
        decision.choose(phantom).expect("eligible creature"),
    );
    let card = engine.pack.id_for_oracle(PHANTOM_MONSTER);
    let leaves = |viewer| {
        engine.batches()[before..]
            .iter()
            .flat_map(|batch| {
                engine
                    .recipient_knowledge_batch(viewer, batch)
                    .expect("records")
                    .0
            })
            .filter_map(|record| match record {
                KnowledgeRecord::Hand {
                    owner: PlayerId(1),
                    change: KnowledgeChange::Leave { disclosed },
                    ..
                } => Some(disclosed),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(leaves(PlayerId(1)), vec![card]);
    assert_eq!(leaves(PlayerId(2)), vec![None]);
}

#[test]
fn settled_keyword_removal_ignores_a_later_temporary_grant() {
    const GRAVITY: &str = "00000000-0000-0000-0000-000000000906";
    let cards = r#"{"oracle_id":"00000000-0000-0000-0000-000000000906","name":"Generic Gravity","layout":"normal","mana_cost":"{1}","type_line":"Enchantment","oracle_text":"All creatures lose flying."}"#;
    let (mut engine, _, mut driver, battlefield, _) = setup_objects_with_pack(
        MatchId(*b"settled-keyword1"),
        oracle_fixture_overlay(cards),
        &[PHANTOM_MONSTER, GRAVITY],
        &[BEARS],
        &[PHANTOM_MONSTER, GRAVITY],
        &[],
    );
    let target = battlefield[0];
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    assert!(
        !engine
            .current_characteristics(target)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    let id = engine.state.effects().next_ids(1).unwrap()[0];
    let grant = engine.rules_query().keyword_effect(
        id,
        &ObjectReference::Live(target),
        PlayerId(1),
        super::super::super::query::CORE_SPELL_PROGRAM,
        target,
        flying,
    );
    let outcome = engine.commit(
        driver.meta(&engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(998)),
        vec![grant],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    assert!(
        engine
            .current_characteristics(target)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    let mut characteristics = engine.characteristic_query();
    assert!(
        !characteristics
            .derive_settled_shared(target)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    assert!(
        characteristics
            .derive(target)
            .unwrap()
            .keywords
            .contains(&flying)
    );
}
