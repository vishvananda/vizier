use super::*;
use crate::TIDE_COUNTER;

const SEA_CREATURE: &str = "00000000-0000-4000-8000-000000000041";
const ISLAND_CREATURE: &str = "00000000-0000-4000-8000-000000000042";
const HOMARID: &str = "5d02b0d9-cc53-4967-84bb-8b7f5c489b5c";

fn island_dependency_cards() -> String {
    format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000041","name":"Rules Sea Creature","layout":"normal","mana_cost":"{5}{U}","type_line":"Creature — Serpent","oracle_text":"This creature can't attack unless defending player controls an Island.\nWhen you control no Islands, sacrifice this creature.","power":"5","toughness":"5","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000042","name":"Living Island","layout":"normal","mana_cost":"{1}{U}","type_line":"Land Creature — Island Elemental","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
    )
}

#[test]
fn attack_restriction_uses_the_chosen_defenders_current_land_subtypes() {
    let cards = island_dependency_cards();
    let (mut denied, _, mut driver, attackers, _) = setup_battlefield(
        MatchId(*b"island-deny-0001"),
        &cards,
        &[SEA_CREATURE, ISLAND_CREATURE],
        &[BEARS],
    );
    let attacker = attackers[0];
    driver.enter_attack_declaration(&mut denied);
    assert!(!denied.can_attack(attacker, PlayerId(1)));
    driver.rejected(
        &mut denied,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
        CommandRejection::IllegalAttacker,
    );

    let (mut allowed, _, mut driver, attackers, _) = setup_battlefield(
        MatchId(*b"island-allow-001"),
        &cards,
        &[SEA_CREATURE, ISLAND_CREATURE],
        &[ISLAND_CREATURE],
    );
    let attacker = attackers[0];
    driver.enter_attack_declaration(&mut allowed);
    assert!(allowed.can_attack(attacker, PlayerId(1)));
    driver.commit(
        &mut allowed,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
}

#[test]
fn state_trigger_waits_once_then_sacrifices_its_source() {
    let cards = island_dependency_cards();
    let (mut engine, _, mut driver, source, _) =
        setup_two_creatures(MatchId(*b"island-state-001"), &cards, SEA_CREATURE, BEARS);

    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    assert_eq!(engine.stack_objects().len(), 1);
    let mut duplicate = Vec::new();
    super::super::triggers::collect_state_triggers(
        engine.rules_query(),
        engine.state.next_event,
        &mut duplicate,
        true,
    )
    .expect("state trigger scan");
    assert!(duplicate.is_empty());
    driver.commit(&mut engine, PlayerId(2), MagicCommand::PassPriority);

    assert!(engine.state.objects().get(source).is_none());
    let graveyard = object_in(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        SEA_CREATURE,
    );
    assert_eq!(engine.owner(graveyard), Some(PlayerId(1)));
    assert!(engine.stack_objects().is_empty());
    assert_source_counter_conditions_update_characteristics_and_clear_at_threshold();
}

fn assert_source_counter_conditions_update_characteristics_and_clear_at_threshold() {
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"5d02b0d9-cc53-4967-84bb-8b7f5c489b5c","name":"Homarid","layout":"normal","mana_cost":"{2}{U}","type_line":"Creature — Homarid","oracle_text":"This creature enters with a tide counter on it.\nAt the beginning of your upkeep, put a tide counter on this creature.\nAs long as there is exactly one tide counter on this creature, it gets -1/-1.\nAs long as there are exactly three tide counters on this creature, it gets +1/+1.\nWhenever there are four or more tide counters on this creature, remove all tide counters from it.","power":"2","toughness":"2"}"#,
    );
    let (mut engine, _, mut driver, source, _) =
        setup_two_creatures(MatchId(*b"homarid-state-01"), &cards, HOMARID, BEARS);
    engine
        .state
        .objects_mut()
        .get_mut(source)
        .expect("Homarid")
        .counters
        .insert(TIDE_COUNTER, vizier_core::CheckedI64::new(1));
    let characteristics = engine
        .current_characteristics(source)
        .expect("one tide counter");
    assert_eq!(characteristics.power, Some(vizier_core::CheckedI64::new(1)));
    assert_eq!(
        characteristics.toughness,
        Some(vizier_core::CheckedI64::new(1))
    );

    engine
        .state
        .objects_mut()
        .get_mut(source)
        .expect("Homarid")
        .counters
        .insert(TIDE_COUNTER, vizier_core::CheckedI64::new(3));
    let characteristics = engine
        .current_characteristics(source)
        .expect("three tide counters");
    assert_eq!(characteristics.power, Some(vizier_core::CheckedI64::new(3)));
    assert_eq!(
        characteristics.toughness,
        Some(vizier_core::CheckedI64::new(3))
    );

    engine
        .state
        .objects_mut()
        .get_mut(source)
        .expect("Homarid")
        .counters
        .insert(TIDE_COUNTER, vizier_core::CheckedI64::new(4));
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "one threshold trigger is waiting"
    );
    driver.commit(&mut engine, PlayerId(2), MagicCommand::PassPriority);
    assert!(
        !engine
            .state
            .objects()
            .get(source)
            .expect("Homarid")
            .counters
            .contains_key(&TIDE_COUNTER),
        "the threshold trigger removes every tide counter"
    );
    let characteristics = engine
        .current_characteristics(source)
        .expect("cleared counters");
    assert_eq!(characteristics.power, Some(vizier_core::CheckedI64::new(2)));
    assert_eq!(
        characteristics.toughness,
        Some(vizier_core::CheckedI64::new(2))
    );
}

const STATE_TOKEN_MAKER: &str = "00000000-0000-4000-8000-000000000043";
const STATE_ARTIFACT: &str = "00000000-0000-4000-8000-000000000044";
const ABILITY_REMOVER: &str = "00000000-0000-4000-8000-000000000045";

fn current_state_trigger_cards() -> String {
    format!(
        "{}\n{}\n{}\n{}",
        island_dependency_cards(),
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000043","name":"Dependent Token Maker","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Create a 1/1 colorless Insect artifact creature token with flying named Wasp."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000044","name":"Dependent Artifact","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"When you control no Islands, sacrifice this artifact."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000045","name":"Generic Artifact Animation","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"Each noncreature artifact loses all abilities and becomes an artifact creature with power and toughness each equal to its mana value. If this enchantment leaves the battlefield, this effect continues until end of turn."}"#,
    )
}

#[test]
fn current_owned_state_triggers_survive_copy_loss_and_replay() {
    let cards = current_state_trigger_cards();
    for mode in [
        crate::ExecutionMode::Production,
        crate::ExecutionMode::Checked,
    ] {
        copied_state_trigger(&cards, mode, false);
        copied_state_trigger(&cards, mode, true);
        removed_state_trigger(&cards, mode);
        token_state_trigger(&cards, mode);
    }
}

fn commit_state_trigger_fixture(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    event: MagicEventKind,
) {
    let outcome = engine.commit(
        driver.meta(engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(998)),
        vec![event],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
}

fn copied_state_trigger(cards: &str, mode: crate::ExecutionMode, depart: bool) {
    let (mut engine, _, mut driver, copies, originals) = setup_battlefield(
        MatchId(*b"state-copy-00001"),
        cards,
        &[BEARS],
        &[SEA_CREATURE, ISLAND_CREATURE],
    );
    engine.set_execution_mode(mode);
    let (copy, original) = (copies[0], originals[0]);
    let copiable = crate::state::derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        original,
    )
    .expect("copy values");
    let event = MagicEventKind::CopyStateChanged {
        object: copy,
        before: None,
        after: Some(Box::new(crate::state::CopyState {
            copiable,
            copied_from: ObjectReference::Live(original),
            creator: None,
            established_at: engine.state.next_timestamp,
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        })),
    };
    engine = state_trigger_checkpoint(&engine);
    commit_state_trigger_fixture(&mut engine, &mut driver, event);
    assert_eq!(
        engine.card_definition(copy),
        engine.pack.id_for_oracle(BEARS)
    );
    assert_state_trigger_on_stack(&engine, copy, false);
    if depart {
        return_state_trigger_source(&mut engine, &mut driver, copy);
        let trigger = engine.stack_objects()[0];
        let ObjectRole::StackAbility(ability) = &engine
            .state
            .objects()
            .get(trigger)
            .expect("waiting trigger")
            .role
        else {
            panic!("stack ability survives departure");
        };
        let ObjectReference::LastKnown(known) = ability.source else {
            panic!("departed source retains last-known information");
        };
        assert_eq!(
            engine
                .state
                .last_known
                .get(known)
                .expect("source LKI")
                .object
                .id,
            copy
        );
        let successor = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BEARS);
        assert_ne!(copy, successor, "departure creates a new incarnation");
        assert!(
            engine
                .current_characteristics(successor)
                .expect("successor")
                .abilities
                .is_empty()
        );
    }
    resolve_state_trigger_from_checkpoint(&mut engine, &mut driver);
    assert!(engine.state.objects().get(copy).is_none());
    let zone = if depart {
        ZoneKind::Hand
    } else {
        ZoneKind::Graveyard
    };
    let successor = object_in(&engine, Some(PlayerId(1)), zone, BEARS);
    assert_eq!(engine.owner(successor), Some(PlayerId(1)));
    assert!(engine.state.objects().get(original).is_some());
    assert!(engine.stack_objects().is_empty());
}

fn removed_state_trigger(cards: &str, mode: crate::ExecutionMode) {
    let (mut engine, _, mut driver, sources, _) = setup_battlefield(
        MatchId(*b"state-loss-00001"),
        cards,
        &[STATE_ARTIFACT, ABILITY_REMOVER],
        &[BEARS],
    );
    engine.set_execution_mode(mode);
    let source = sources[0];
    assert!(
        engine
            .current_characteristics(source)
            .expect("animated artifact")
            .abilities
            .is_empty()
    );
    assert_eq!(
        engine
            .current_characteristics(source)
            .expect("animated artifact")
            .toughness,
        Some(CheckedI64::new(3))
    );
    engine = state_trigger_checkpoint(&engine);
    driver.pass_window(&mut engine);
    assert!(
        engine.stack_objects().is_empty(),
        "removed printed ability cannot trigger"
    );
    assert!(engine.state.objects().get(source).is_some());
    state_trigger_checkpoint(&engine);
}

fn token_state_trigger(cards: &str, mode: crate::ExecutionMode) {
    let pack = state_trigger_token_pack(cards);
    let maker = pack.id_for_oracle(STATE_TOKEN_MAKER).expect("maker");
    let bear = pack.id_for_oracle(BEARS).expect("bear");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"state-token-0001"),
        [1; 32],
        pack,
        [
            (PlayerId(1), vec![maker, bear]),
            (PlayerId(2), vec![bear, bear]),
        ],
        2,
    )
    .expect("token engine");
    engine.set_execution_mode(mode);
    let mut driver = Driver::new();
    let maker = object_in(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Hand,
        STATE_TOKEN_MAKER,
    );
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: maker },
    );
    driver.pass_window(&mut engine);
    let maker = object_in(&engine, None, ZoneKind::Battlefield, STATE_TOKEN_MAKER);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: maker,
                ability_ordinal: 0,
            },
        },
    );
    driver.pass_window(&mut engine);
    let token = engine
        .creatures()
        .into_iter()
        .find(|object| engine.card_definition(*object).is_none())
        .expect("token created by the production activation");
    assert_state_trigger_on_stack(&engine, token, true);
    return_state_trigger_source(&mut engine, &mut driver, maker);
    resolve_state_trigger_from_checkpoint(&mut engine, &mut driver);
    assert!(
        engine.state.objects().get(token).is_none(),
        "sacrificed token ceases to exist"
    );
    assert!(engine.stack_objects().is_empty());
    assert!(
        engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .any(|event| {
                matches!(&event.kind, MagicEventKind::ZoneChanged(batch)
            if batch.transitions.iter().any(|transition| transition.old_object == token))
            }),
        "token sacrifice commits a zone change before retirement"
    );
}

fn assert_state_trigger_on_stack(engine: &MagicEngine, source: ObjectId, token_owner: bool) {
    let stack = engine.stack_objects();
    assert_eq!(stack.len(), 1, "exactly one state trigger is waiting");
    let ObjectRole::StackAbility(ability) =
        &engine.state.objects().get(stack[0]).expect("trigger").role
    else {
        panic!("triggered stack ability");
    };
    assert_eq!(ability.source, ObjectReference::Live(source));
    assert_eq!(ability.controller, PlayerId(1));
    assert_eq!(
        matches!(
            engine
                .pack
                .catalog()
                .ability(ability.definition)
                .expect("definition")
                .owner,
            vizier_content_magic::AbilityOwner::Token(_)
        ),
        token_owner
    );
    let mut duplicates = Vec::new();
    super::super::triggers::collect_state_triggers(
        engine.rules_query(),
        engine.state.next_event,
        &mut duplicates,
        true,
    )
    .expect("waiting trigger scan");
    assert!(
        duplicates.is_empty(),
        "stack trigger suppresses repeated observation"
    );
}

fn return_state_trigger_source(engine: &mut MagicEngine, driver: &mut Driver, source: ObjectId) {
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            source,
            engine.state.root_game,
            engine.location(ZoneKind::Hand, engine.owner(source)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("departure proposal");
    commit_state_trigger_fixture(engine, driver, MagicEventKind::ZoneChanged(batch));
}

fn state_trigger_checkpoint(engine: &MagicEngine) -> MagicEngine {
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("state trigger checkpoint");
    restored.set_execution_mode(engine.execution_mode);
    assert_eq!(restored.state, engine.state);
    assert_eq!(restored.batches(), engine.batches());
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("state trigger replay"),
        engine.state
    );
    restored
}

fn resolve_state_trigger_from_checkpoint(engine: &mut MagicEngine, driver: &mut Driver) {
    let mut restored = state_trigger_checkpoint(engine);
    let mut restored_driver = Driver {
        next_command: driver.next_command,
        ..Driver::new()
    };
    resolve_waiting_state_trigger(engine, driver);
    resolve_waiting_state_trigger(&mut restored, &mut restored_driver);
    assert_eq!(restored.state, engine.state);
    assert_eq!(restored.batches(), engine.batches(), "resumed events agree");
    state_trigger_checkpoint(engine);
}

fn resolve_waiting_state_trigger(engine: &mut MagicEngine, driver: &mut Driver) {
    for _ in 0..3 {
        if engine.stack_objects().is_empty() {
            break;
        }
        let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
            panic!("trigger resolution priority");
        };
        driver.commit(engine, holder, MagicCommand::PassPriority);
    }
    assert!(
        engine.stack_objects().is_empty(),
        "bounded trigger resolution"
    );
}

fn state_trigger_token_pack(source: &str) -> CardPack {
    use vizier_content_magic_compiler::{encode_cardpack, load_cardpack};
    let bytes = crate::game::test_support::oracle_fixture_artifact(source);
    let mut pack = load_cardpack(&bytes).expect("source pack");
    // Assemble a token-owned instance of the same verified trigger, as in the
    // content ability-owner fixtures. This exercises runtime ownership without
    // depending on the Oracle parser's classification of quoted token bodies.
    let mut trigger = pack
        .catalog
        .abilities
        .iter()
        .find(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == vizier_content_magic::TriggerEventKind::StateTrigger
            })
        })
        .expect("state trigger template")
        .clone();
    trigger.id = vizier_core::DenseId::from_index(
        u32::try_from(pack.catalog.abilities.len()).expect("ability id"),
    );
    trigger.owner = vizier_content_magic::AbilityOwner::Token(pack.catalog.tokens[0].id);
    trigger.ordinal = 0;
    pack.catalog.tokens[0].abilities.push(trigger.id);
    pack.catalog.abilities.push(trigger);
    pack.catalog = vizier_content_magic_compiler::CatalogAssembler::from_catalog(pack.catalog)
        .finish()
        .expect("token ability owner indexes");
    pack.manifest.catalog_hash = pack.catalog.canonical_hash();
    let bytes = encode_cardpack(&pack).expect("token state trigger renders and encodes");
    CardPack::from_artifact(&bytes).expect("token state trigger verifies and decodes")
}
