#[path = "final_lane_opaque_payment_tests.rs"]
mod opaque_payment;

use super::*;
use crate::game::test_support::recipient_audit_truth;
use crate::state::{CastMethod, ManaExpiry, ManaKind, ManaUnit};
use vizier_core::EventSeq;

const RAGING_RIVER: &str = "a2310312-6e1e-4e34-a351-9aef499a810f";
const CAMOUFLAGE: &str = "9cf44db4-627a-4197-9588-6da72e41f03d";
const WORD_OF_COMMAND: &str = "e8ad3a77-b293-4d69-b080-27ca9f95d443";
const ILLUSIONARY_MASK: &str = "05ac866d-0405-4d25-986a-c10fcfc097e6";
const PHANTOM_MONSTER: &str = "bbd30183-524c-4b93-b953-90853ec3f39f";
const PHANTASMAL_FORCES: &str = "06a158c6-7e36-49f8-a8e0-a7b7df5fd7ed";
const TWIDDLE: &str = "773ad2ef-5acc-49ea-8d85-056330e87039";
const NATURAL_SELECTION: &str = "57f90b30-bcb0-447e-8788-5c5ded187207";
const TWO_HEADED_GIANT: &str = "38aa31bd-7145-43b9-9409-463d9ad6cd69";
const RANDOM_COST_HELM: &str = "00000000-0000-4000-8000-000000000901";
const RANDOM_COST_TARGET: &str = "00000000-0000-4000-8000-000000000902";
const RANDOM_COST_FILLER: &str = "00000000-0000-4000-8000-000000000903";
const RANDOM_COST_CARDS: &str = r#"{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Generic Coral Device","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{1}, Discard a card at random: Target creature gets +2/+2 until end of turn."}
{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Generic Coral Target","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Generic Coral Filler","layout":"normal","mana_cost":"{1}","type_line":"Creature","power":"1","toughness":"1"}"#;
const WORLD_CARDS: &str = r#"{"oracle_id":"00000000-0000-0000-0000-000000000904","name":"Generic World One","layout":"normal","mana_cost":"{1}","type_line":"World Enchantment","oracle_text":"All creatures have haste."}
{"oracle_id":"00000000-0000-0000-0000-000000000905","name":"Generic World Two","layout":"normal","mana_cost":"{1}","type_line":"World Enchantment","oracle_text":"All creatures have haste."}"#;
const WORLD_ONE: &str = "00000000-0000-0000-0000-000000000904";
const WORLD_TWO: &str = "00000000-0000-0000-0000-000000000905";

fn suspended_object(outcome: MagicOutcome) -> super::super::PendingObjectChoiceDecision {
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("object choice: {outcome:?}");
    };
    decision
}

fn pass_once(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId) -> MagicOutcome {
    driver.submit(
        engine,
        player,
        MagicCommand::PassPriority,
        "PassPriority".to_owned(),
    )
}

fn setup_objects(
    match_id: MatchId,
    first: &[&str],
    second: &[&str],
    first_battlefield: &[&str],
    second_battlefield: &[&str],
) -> (
    MagicEngine,
    crate::state::MagicState,
    Driver,
    Vec<ObjectId>,
    Vec<ObjectId>,
) {
    setup_objects_with_pack(
        match_id,
        supported_playtest_pack(),
        first,
        second,
        first_battlefield,
        second_battlefield,
    )
}

fn setup_objects_with_source(
    match_id: MatchId,
    source: &str,
    first: &[&str],
    second: &[&str],
    first_battlefield: &[&str],
    second_battlefield: &[&str],
) -> (
    MagicEngine,
    crate::state::MagicState,
    Driver,
    Vec<ObjectId>,
    Vec<ObjectId>,
) {
    let pack = CardPack::from_json_lines(source).expect("specialized fixture pack");
    setup_objects_with_pack(
        match_id,
        pack,
        first,
        second,
        first_battlefield,
        second_battlefield,
    )
}

fn setup_objects_with_pack(
    match_id: MatchId,
    pack: CardPack,
    first: &[&str],
    second: &[&str],
    first_battlefield: &[&str],
    second_battlefield: &[&str],
) -> (
    MagicEngine,
    crate::state::MagicState,
    Driver,
    Vec<ObjectId>,
    Vec<ObjectId>,
) {
    let opening_hand = first.len().max(second.len());
    let mut first_deck = first.to_vec();
    let mut second_deck = second.to_vec();
    first_deck.resize(opening_hand, first[0]);
    second_deck.resize(opening_hand, second[0]);
    first_deck.splice(0..0, [BEARS; 3]);
    second_deck.splice(0..0, [BEARS; 3]);
    let mut engine =
        engine_with_cardpack_and_opening(match_id, pack, &first_deck, &second_deck, opening_hand);
    let game = engine.state.root_game;
    for player in engine
        .state
        .instances
        .get_mut(game)
        .expect("root game")
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let timestamp = engine.state.next_timestamp;
    let choose = |engine: &MagicEngine, player: PlayerId, names: &[&str]| {
        let mut available = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .to_vec();
        names
            .iter()
            .map(|oracle| {
                let definition = engine.pack.id_for_oracle(oracle).expect("definition");
                let index = available
                    .iter()
                    .position(|object| engine.card_definition(*object) == Some(definition))
                    .expect("fixture object");
                available.remove(index)
            })
            .collect::<Vec<_>>()
    };
    let first_objects = choose(&engine, PlayerId(1), first_battlefield);
    let second_objects = choose(&engine, PlayerId(2), second_battlefield);
    let requests = first_objects
        .iter()
        .copied()
        .map(|object| (PlayerId(1), object))
        .chain(
            second_objects
                .iter()
                .copied()
                .map(|object| (PlayerId(2), object)),
        )
        .map(|(player, object)| {
            ZoneChangeRequest::move_to(
                object,
                game,
                battlefield,
                RegionPlacement::Top,
                ObjectRole::Permanent(PermanentState {
                    base_controller: player,
                    controlled_since: timestamp,
                    tapped: false,
                    tap_state_epoch: timestamp,
                    phased_out: false,
                    damage: DamageState {
                        marked: CheckedI64::ZERO,
                        deathtouch_sources: Vec::new(),
                        last_marked_at: None,
                    },
                    battlefield_timestamp: timestamp,
                    last_declared_attacker_turn: None,
                }),
            )
        })
        .collect::<Vec<_>>();
    if !requests.is_empty() {
        let batch = propose_zone_changes(
            &engine.state,
            &ZoneChangeContext {
                catalog: engine.pack.catalog(),
                characteristic_rules: &engine.characteristic_rules,
            },
            &requests,
        )
        .expect("battlefield setup");
        let outcome = engine.commit(
            MagicCommandMeta {
                match_id,
                command_id: ClientCommandId(0),
                actor: ActorId(1),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: crate::CommandOrigin::System,
            },
            RulesSource::Rule(RuleTag(998)),
            vec![MagicEventKind::ZoneChanged(batch)],
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (
        engine.clone(),
        engine.state.clone(),
        Driver::new(),
        first_objects
            .into_iter()
            .map(|object| ObjectId::from_parts(object.slot, object.generation + 1))
            .collect(),
        second_objects
            .into_iter()
            .map(|object| ObjectId::from_parts(object.slot, object.generation + 1))
            .collect(),
    )
}

fn activate_random_discard_cost(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    helm: ObjectId,
    target: ObjectId,
) {
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: helm,
                ability_ordinal: 0,
            },
        },
        "ActivateRandomDiscardCost".to_owned(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("random-discard target choice: {outcome:?}");
    };
    driver.commit(
        engine,
        PlayerId(1),
        decision
            .choose_single(Target::Object(target))
            .expect("creature target"),
    );
}

#[test]
fn random_discard_cost_is_recorded_deterministically_and_survives_restore() {
    let (mut engine, initial, mut driver, battlefield, _) = setup_objects_with_pack(
        MatchId(*b"random-cost-test"),
        oracle_fixture_pack(RANDOM_COST_CARDS),
        &[
            RANDOM_COST_HELM,
            RANDOM_COST_TARGET,
            RANDOM_COST_FILLER,
            RANDOM_COST_FILLER,
        ],
        &[RANDOM_COST_FILLER],
        &[RANDOM_COST_HELM, RANDOM_COST_TARGET],
        &[],
    );
    let helm = battlefield[0];
    let target = battlefield[1];
    let mut repeated = engine.clone();
    let mut repeated_driver = Driver::new();

    activate_random_discard_cost(&mut engine, &mut driver, helm, target);
    activate_random_discard_cost(&mut repeated, &mut repeated_driver, helm, target);

    assert_eq!(engine.batches(), repeated.batches());
    let selection = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .find_map(|event| match &event.kind {
            MagicEventKind::RegionRandomSelection(selection) => Some((event, selection)),
            _ => None,
        })
        .expect("committed random selection");
    assert_eq!(selection.1.candidates.len(), 2);
    assert_eq!(selection.1.selected.len(), 1);
    assert_eq!(
        selection.0.visibility,
        crate::state::VisibilityScope::Private
    );
    assert!(engine.batches().iter().flat_map(|batch| &batch.events).any(
        |event| matches!(&event.kind, MagicEventKind::ZoneChanged(batch)
        if batch.transitions.iter().any(|transition|
            transition.reason == crate::state::ZoneMoveReason::Discard(
                crate::state::DiscardCause::Cost,
            )))
    ));

    let record = engine.serialization_record();
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), record).expect("checkpoint");
    assert_eq!(restored.state, engine.state);
    let mut restored_driver = Driver {
        next_command: driver.next_command,
        ..Driver::new()
    };
    driver.pass_window(&mut engine);
    restored_driver.pass_window(&mut restored);

    assert_eq!(restored.state, engine.state);
    assert_eq!(restored.batches(), engine.batches());
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("random-cost replay"),
        engine.state
    );
    tied_world_permanents_are_put_into_their_owners_graveyards();
}

fn tied_world_permanents_are_put_into_their_owners_graveyards() {
    assert_eq!(
        crate::game::world_rule::worlds_to_retire(&[("A's world", 3), ("B's world", 8)]),
        vec!["A's world"]
    );
    assert_eq!(
        crate::game::world_rule::worlds_to_retire(&[("older", 2), ("first", 8), ("second", 8)]),
        vec!["older", "first", "second"]
    );
    assert!(crate::game::world_rule::worlds_to_retire(&[("only", 1)]).is_empty());
    assert!(crate::game::world_rule::worlds_to_retire::<&str, u64>(&[]).is_empty());
    let (engine, _, _, _, _) = setup_objects_with_pack(
        MatchId(*b"world-sba-test01"),
        oracle_fixture_overlay(WORLD_CARDS),
        &[WORLD_ONE],
        &[WORLD_TWO],
        &[WORLD_ONE],
        &[WORLD_TWO],
    );
    for (world, owner) in [(WORLD_ONE, PlayerId(1)), (WORLD_TWO, PlayerId(2))] {
        let definition = engine.pack.id_for_oracle(world).expect("world definition");
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(owner)))
                .iter()
                .any(|object| engine.card_definition(*object) == Some(definition))
        );
    }
}

fn set_mask_mana(engine: &mut MagicEngine, mask: ObjectId) {
    let player = engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player");
    player.unlimited_mana = false;
    player.mana = vec![
        ManaUnit {
            kind: ManaKind::Blue,
            amount: 1_i64.into(),
            source: ObjectReference::Live(mask),
            produced_by: EventSeq(0),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        },
        ManaUnit {
            kind: ManaKind::Colorless,
            amount: 3_i64.into(),
            source: ObjectReference::Live(mask),
            produced_by: EventSeq(0),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        },
    ];
    engine.initial_state = crate::game::share_state(engine.state.clone());
}

#[test]
fn raging_river_piles_survive_restore_and_flying_ignores_labels() {
    let (mut engine, _, mut driver, first, second) = setup_objects(
        MatchId(*b"raging-river-001"),
        &[FOREST, BEARS, BEARS, RAGING_RIVER],
        &[FOREST, BEARS, PHANTOM_MONSTER],
        &[BEARS, BEARS, RAGING_RIVER],
        &[BEARS, PHANTOM_MONSTER],
    );
    let attackers = &first[..2];
    let ground = second[0];
    let flyer = second[1];
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.to_vec(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let mut decision = suspended_object(pass_once(&mut engine, &mut driver, PlayerId(2)));
    assert_eq!(
        (decision.player, decision.authority),
        (PlayerId(2), PlayerId(2))
    );
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        decision.choose(ground).expect("ground choice"),
        "RagingRiverGround".to_owned(),
    );
    decision = suspended_object(outcome);

    let record = engine.serialization_record();
    engine = MagicEngine::from_serialization_record(engine.pack.clone(), record)
        .expect("Raging River checkpoint restores");
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        decision.cancel(),
        "FinishDefenderPile".to_owned(),
    );
    decision = suspended_object(outcome);
    assert_eq!(decision.player, PlayerId(1));
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        decision.choose(attackers[0]).expect("attacker choice"),
        "RagingRiverAttacker".to_owned(),
    );
    decision = suspended_object(outcome);
    driver.commit(&mut engine, PlayerId(1), decision.cancel());

    assert!(engine.can_block_attacker(ground, attackers[0]));
    assert!(!engine.can_block_attacker(ground, attackers[1]));
    assert!(engine.can_block_attacker(flyer, attackers[0]));
    assert!(engine.can_block_attacker(flyer, attackers[1]));
}

#[test]
fn camouflage_records_random_assignment_and_replays_it() {
    let (mut engine, initial, mut driver, first, second) = setup_objects(
        MatchId(*b"camouflage-test1"),
        &[FOREST, BEARS, BEARS, CAMOUFLAGE],
        &[FOREST, TWO_HEADED_GIANT],
        &[BEARS, BEARS],
        &[TWO_HEADED_GIANT],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: first.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    let camouflage = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, CAMOUFLAGE);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: camouflage },
    );
    driver.pass_window(&mut engine);
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let mut decision = suspended_object(pass_once(&mut engine, &mut driver, PlayerId(2)));
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        decision.choose(second[0]).expect("first pile"),
        "CamouflageFirst".to_owned(),
    );
    decision = suspended_object(outcome);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        decision.cancel(),
        "CamouflageNextPile".to_owned(),
    );
    decision = suspended_object(outcome);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        decision.choose(second[0]).expect("second pile"),
        "CamouflageSecond".to_owned(),
    );
    decision = suspended_object(outcome);
    driver.commit(&mut engine, PlayerId(2), decision.cancel());

    let combat = engine.active_flow().combat.as_ref().expect("combat");
    assert_eq!(combat.stage, CombatStage::BlockersDeclared);
    assert_eq!(combat.blockers.len(), 1);
    assert_eq!(combat.blockers[0].attackers.len(), 2);
    assert!(engine.batches().iter().any(|batch| {
        batch
            .events
            .iter()
            .any(|event| matches!(event.kind, MagicEventKind::RegionRandomSelection(_)))
    }));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("Camouflage replay"),
        engine.state
    );
}

#[path = "final_lane_controlled_tests.rs"]
mod controlled;

#[test]
fn illusionary_mask_optional_choice_can_be_declined() {
    cipher::assert_encoding();
    let (mut engine, _, mut driver, first, _) = setup_objects(
        MatchId(*b"illusion-cancel1"),
        &[PHANTOM_MONSTER, ILLUSIONARY_MASK],
        &[BEARS],
        &[ILLUSIONARY_MASK],
        &[],
    );
    let mask = first[0];
    let phantom = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, PHANTOM_MONSTER);
    set_mask_mana(&mut engine, mask);
    let initial = engine.state.clone();

    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: mask,
                ability_ordinal: 0,
            },
        },
        "ActivateMaskForDecline".to_owned(),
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
    driver.commit(&mut engine, PlayerId(1), decision.cancel());

    assert_eq!(
        object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, PHANTOM_MONSTER),
        phantom
    );
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine
            .player(PlayerId(1))
            .expect("player")
            .turn_usage
            .spells_cast,
        0_i64.into()
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("Mask decline replay"),
        engine.state
    );
}

fn resolve_masked_phantom(
    match_id: MatchId,
) -> (MagicEngine, crate::state::MagicState, Driver, ObjectId) {
    resolve_masked_card(match_id, PHANTOM_MONSTER)
}

fn resolve_masked_card(
    match_id: MatchId,
    card: &str,
) -> (MagicEngine, crate::state::MagicState, Driver, ObjectId) {
    resolve_masked_card_with_opponent(match_id, card, &[BEARS])
}

fn resolve_masked_card_with_opponent(
    match_id: MatchId,
    card: &str,
    opponent: &[&str],
) -> (MagicEngine, crate::state::MagicState, Driver, ObjectId) {
    let (mut engine, initial, mut driver, mask, phantom) =
        cast_masked_card_with_opponent(match_id, card, opponent);
    let record = engine.serialization_record();
    engine = MagicEngine::from_serialization_record(engine.pack.clone(), record)
        .expect("face-down spell restores");
    assert_eq!(
        engine.project(PlayerId(1)).stack[0].definition,
        engine.pack.id_for_oracle(card)
    );
    assert_eq!(engine.project(PlayerId(2)).stack[0].definition, None);
    let remove_mask = ZoneChangeRequest::move_to(
        mask,
        engine.state.root_game,
        engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &[remove_mask],
    )
    .expect("remove Mask before creature resolves");
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(999),
            actor: ActorId(999),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(999)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.pass_window(&mut engine);
    let permanent = ObjectId::from_parts(phantom.slot, phantom.generation + 2);
    let record = engine.serialization_record();
    engine = MagicEngine::from_serialization_record(engine.pack.clone(), record)
        .expect("face-down permanent restores without Mask");

    (engine, initial, driver, permanent)
}

fn cast_masked_card_to_stack(
    match_id: MatchId,
    card: &str,
) -> (
    MagicEngine,
    crate::state::MagicState,
    Driver,
    ObjectId,
    ObjectId,
) {
    cast_masked_card_with_opponent(match_id, card, &[BEARS])
}

fn cast_masked_card_with_opponent(
    match_id: MatchId,
    card: &str,
    opponent: &[&str],
) -> (
    MagicEngine,
    crate::state::MagicState,
    Driver,
    ObjectId,
    ObjectId,
) {
    let (mut engine, _, mut driver, first, _) = setup_objects(
        match_id,
        &[card, TWIDDLE, ILLUSIONARY_MASK],
        opponent,
        &[ILLUSIONARY_MASK],
        &[],
    );
    let mask = first[0];
    let phantom = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, card);
    set_mask_mana(&mut engine, mask);
    let initial = engine.state.clone();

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
    assert_eq!(decision.candidates, vec![phantom]);
    assert!(engine.project(PlayerId(1)).object_choice.is_some());
    assert!(engine.project(PlayerId(2)).object_choice.is_none());

    let record = engine.serialization_record();
    engine = MagicEngine::from_serialization_record(engine.pack.clone(), record)
        .expect("Mask private choice restores");
    driver.commit(
        &mut engine,
        PlayerId(1),
        decision.choose(phantom).expect("eligible creature"),
    );
    let face_down_spell = ObjectId::from_parts(phantom.slot, phantom.generation + 1);
    let spell_state = engine
        .state
        .objects()
        .get(face_down_spell)
        .expect("masked spell");
    let ObjectRole::Spell(spell) = &spell_state.role else {
        panic!("masked object is a spell");
    };
    assert_eq!(
        spell.cast_via,
        CastMethod::Alternative(
            super::super::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS
        )
    );
    assert_eq!(
        spell_state
            .representation
            .card_like()
            .expect("card-like spell")
            .face
            .face_down,
        Some(super::super::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS)
    );
    assert_eq!(
        engine.project(PlayerId(1)).stack[0].definition,
        engine.pack.id_for_oracle(card)
    );
    assert_eq!(engine.project(PlayerId(2)).stack[0].definition, None);
    let owner_graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("caster-visible masked spell");
    assert_eq!(
        owner_graph.stack[0]
            .spell
            .as_ref()
            .expect("spell row")
            .representation
            .known()
            .expect("known masked spell")
            .face
            .face_down,
        Some(super::super::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS)
    );
    let opponent_graph = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opaque masked spell");
    assert!(matches!(
        &opponent_graph.stack[0]
            .spell
            .as_ref()
            .expect("spell row")
            .representation,
        crate::SemanticRowRepresentation::OpaqueFaceDown(_)
    ));
    (engine, initial, driver, mask, phantom)
}

#[test]
fn illusionary_mask_cast_is_private_and_persistent_without_mask() {
    let (engine, initial, _, permanent) = resolve_masked_phantom(MatchId(*b"mask-persist-001"));
    let face = &engine
        .state
        .objects()
        .get(permanent)
        .expect("masked permanent")
        .representation
        .card_like()
        .expect("card-like permanent")
        .face;
    assert_eq!(
        face.face_down,
        Some(super::super::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS)
    );
    assert!(
        engine.active_game().knowledge.viewers[&PlayerId(1)]
            .object_grants
            .iter()
            .any(|grant| grant.object == permanent)
    );
    assert!(!engine.object_has_keyword(permanent, "Flying"));
    assert_eq!(
        engine
            .project(PlayerId(2))
            .battlefield
            .iter()
            .find(|permanent| permanent.power == Some(2))
            .expect("opaque 2/2")
            .definition,
        crate::VisiblePermanentDefinition::FaceDown
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("Mask replay"),
        engine.state
    );
}

#[test]
fn known_masked_permanent_exports_its_face_without_disclosing_it() {
    let (engine, _, _, _) = resolve_masked_phantom(MatchId(*b"mask-graph-00001"));
    let owner = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("owner-visible masked card");
    let masked = owner
        .battlefield
        .iter()
        .find(|row| row.representation.is_face_down())
        .expect("masked permanent");
    assert_eq!(
        masked.representation.card_definition(),
        engine.pack.id_for_oracle(PHANTOM_MONSTER)
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opaque masked permanent");
    let masked = opponent
        .battlefield
        .iter()
        .find(|row| row.representation.is_face_down())
        .expect("masked opponent permanent");
    assert!(matches!(
        &masked.representation,
        crate::SemanticRowRepresentation::OpaqueFaceDown(_)
    ));
}

#[test]
fn opaque_masked_graph_does_not_depend_on_the_hidden_card() {
    let (phantom, _, _, _) = resolve_masked_card(MatchId(*b"mask-private-001"), PHANTOM_MONSTER);
    let (forces, _, _, _) = resolve_masked_card(MatchId(*b"mask-private-002"), PHANTASMAL_FORCES);
    assert_eq!(
        phantom
            .semantic_reference_graph(PlayerId(2))
            .expect("opaque Phantom"),
        forces
            .semantic_reference_graph(PlayerId(2))
            .expect("opaque Forces")
    );
}

#[test]
fn opponent_player_view_binds_the_opaque_masked_permanent() {
    let (engine, _, _, _) = resolve_masked_phantom(MatchId(*b"mask-view-000001"));
    let view = opponent_masked_player_view(&engine);
    let visible = view
        .view()
        .battlefield
        .iter()
        .find(|card| card.face_down)
        .expect("face-down permanent");
    let graph = view
        .recipient()
        .graph()
        .battlefield
        .iter()
        .find(|row| row.handle.0 == visible.handle)
        .expect("same graph identity");
    assert!(matches!(
        &graph.representation,
        crate::SemanticRowRepresentation::OpaqueFaceDown(_)
    ));
    assert!(!view.text_recipes().contains_key(&visible.handle));
}

fn opponent_masked_player_view(engine: &MagicEngine) -> crate::PlayerView {
    opponent_masked_view_and_projection(engine).0
}

fn opponent_masked_view_and_projection(
    engine: &MagicEngine,
) -> (crate::PlayerView, ViewerProjection) {
    let cursor = crate::recipient::ObservationCursor::new(
        crate::recipient::StreamScope {
            session: engine.match_id().0,
            recipient: PlayerId(2),
            rules: engine.pack.ruleset().hash(),
            content: engine.pack.canonical_hash(),
            schema: crate::recipient::CURSOR_SCHEMA,
        },
        crate::recipient::Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .expect("cursor");
    let mut projection = ViewerProjection::for_player_view(PlayerId(2), 42);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("opaque player view");
    (view, projection)
}

#[test]
fn opaque_masked_player_view_does_not_depend_on_the_hidden_card() {
    let match_id = MatchId(*b"mask-view-priv01");
    let (phantom, _, _, _) = resolve_masked_card(match_id, PHANTOM_MONSTER);
    let (forces, _, _, _) = resolve_masked_card(match_id, PHANTASMAL_FORCES);
    assert_eq!(
        opponent_masked_player_view(&phantom),
        opponent_masked_player_view(&forces)
    );
}

#[test]
fn opaque_masked_spell_rebuilds_from_a_hidden_card_hypothesis() {
    let (mut engine, _, _, _, card) =
        cast_masked_card_to_stack(MatchId(*b"mask-stack-00001"), PHANTOM_MONSTER);
    let spell = ObjectId::from_parts(card.slot, card.generation + 1);
    let game = engine.state.root_game;
    for player in engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = false;
    }
    let graph = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opaque stack graph");
    let handle = graph.stack[0].spell.as_ref().expect("spell row").handle;
    let mut hypothesis = crate::SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(PlayerId(2)).expect("rights"),
        ..Default::default()
    };
    hypothesis
        .opaque_cards
        .insert(handle, engine.card_definition(spell).expect("card"));
    for player in [PlayerId(1), PlayerId(2)] {
        let cards = |kind| {
            engine
                .objects_in(engine.location(kind, Some(player)))
                .iter()
                .map(|object| engine.card_definition(*object).expect("card"))
                .collect::<Vec<_>>()
        };
        let mut library = cards(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, cards(ZoneKind::Hand));
    }
    let root = MagicEngine::from_semantic_graph(
        MatchId(*b"mask-stack-00002"),
        [93; 32],
        engine.pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("opaque stack root");
    assert_eq!(
        root.semantic_reference_graph(PlayerId(2))
            .expect("root graph"),
        graph
    );
}

#[test]
fn departed_masked_spell_rebuilds_without_revealing_its_retained_face() {
    let (mut engine, _, _, mask, _) =
        cast_masked_card_to_stack(MatchId(*b"mask-snapshot-01"), PHANTOM_MONSTER);
    let game = engine.state.root_game;
    for player in engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = false;
    }
    let spell = engine.stack_objects()[0];
    let card = engine.card_definition(spell).expect("masked card");
    let flow = engine.active_flow_id();
    let commit = |engine: &mut MagicEngine, id, events| {
        let outcome = engine.commit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(101),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: crate::CommandOrigin::System,
            },
            RulesSource::Rule(RuleTag(998)),
            events,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    };
    commit(
        &mut engine,
        1001,
        vec![MagicEventKind::StackResolvingChanged {
            game,
            flow,
            before: None,
            after: Some(spell),
            observed_start: None,
            observed_draw_floor: None,
            illegal_slots: Vec::new(),
        }],
    );
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            spell,
            game,
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("depart masked spell");
    commit(&mut engine, 1002, vec![MagicEventKind::ZoneChanged(batch)]);
    let viewer = PlayerId(2);
    let graph = engine
        .semantic_reference_graph(viewer)
        .expect("opponent graph");
    let player_view = opponent_masked_player_view(&engine);
    let presented = player_view.recipient().graph();
    assert!(matches!(
        presented.resolving,
        Some(crate::SemanticResolvingReference::Object(
            crate::SemanticObjectReference::Snapshot(_)
        ))
    ));
    assert!(matches!(
        presented.snapshots[0].representation,
        crate::SemanticRowRepresentation::OpaqueFaceDown(_)
    ));
    assert_eq!(
        presented.snapshots[0].representation.card_definition(),
        None
    );
    let snapshot = graph.snapshots.first().expect("retained masked spell");
    assert!(matches!(
        snapshot.representation,
        crate::SemanticRowRepresentation::OpaqueFaceDown(_)
    ));
    assert_eq!(snapshot.representation.card_definition(), None);
    let successor = graph
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .find(|row| row.representation.card_definition() == Some(card))
        .expect("public graveyard successor");
    let mut hypothesis = crate::SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(viewer).expect("rights"),
        ..Default::default()
    };
    hypothesis
        .successors
        .insert(snapshot.handle, successor.handle);
    for player in [PlayerId(1), PlayerId(2)] {
        let cards = |kind| {
            engine
                .objects_in(engine.location(kind, Some(player)))
                .iter()
                .map(|object| engine.card_definition(*object).expect("card"))
                .collect::<Vec<_>>()
        };
        let mut library = cards(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, cards(ZoneKind::Hand));
    }
    let root = MagicEngine::from_semantic_graph(
        MatchId(*b"mask-snapshot-02"),
        [98; 32],
        engine.pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("opaque snapshot root");
    assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    let definitions = |oracles: &[&str]| {
        oracles
            .iter()
            .map(|oracle| engine.pack.id_for_oracle(oracle).expect("definition"))
            .collect::<Vec<_>>()
    };
    let decklists = std::collections::BTreeMap::from([
        (
            PlayerId(1),
            definitions(&[
                BEARS,
                BEARS,
                BEARS,
                PHANTOM_MONSTER,
                TWIDDLE,
                ILLUSIONARY_MASK,
            ]),
        ),
        (PlayerId(2), definitions(&[BEARS; 6])),
    ]);
    let sampled = crate::sample_root_hypothesis(
        &engine.pack,
        &graph,
        player_view.recipient().knowledge(),
        &hypothesis.rights,
        &decklists,
        [97; 32],
    )
    .expect("sample opaque snapshot successor");
    assert_eq!(sampled.successors[&snapshot.handle], successor.handle);
    let sampled_root = MagicEngine::from_semantic_graph(
        MatchId(*b"mask-snapshot-04"),
        [96; 32],
        engine.pack.clone(),
        &graph,
        &sampled,
    )
    .expect("sampled opaque snapshot root");
    assert_eq!(
        sampled_root.semantic_reference_graph(viewer).unwrap(),
        graph
    );
    let mask_definition = engine.card_definition(mask).expect("Mask");
    let mask_handle = graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == Some(mask_definition))
        .expect("public Mask")
        .handle;
    let mut invalid = hypothesis;
    invalid.successors.insert(snapshot.handle, mask_handle);
    assert_eq!(
        MagicEngine::from_semantic_graph(
            MatchId(*b"mask-snapshot-03"),
            [99; 32],
            engine.pack.clone(),
            &graph,
            &invalid,
        )
        .err(),
        Some(crate::SimulationError::InvalidObservation)
    );
}

#[test]
fn departed_masked_permanent_rebuilds_a_pending_spell_target() {
    let (mut engine, _, mut driver, permanent) =
        resolve_masked_phantom(MatchId(*b"mask-perm-past01"));
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("caster")
        .unlimited_mana = true;
    let twiddle = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, TWIDDLE);
    driver.cast_target(&mut engine, PlayerId(1), twiddle, Target::Object(permanent));
    let card = engine.card_definition(permanent).expect("masked card");
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            permanent,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("depart masked permanent");
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1003),
            actor: ActorId(101),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let game = engine.state.root_game;
    for player in engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = false;
    }
    let viewer = PlayerId(2);
    let (view, projection) = opponent_masked_view_and_projection(&engine);
    let graph = view.recipient().graph();
    let snapshot = graph
        .snapshots
        .iter()
        .find(|row| {
            matches!(
                row.representation,
                crate::SemanticRowRepresentation::OpaqueFaceDown(_)
            )
        })
        .expect("retained masked target");
    assert!(
        graph
            .stack
            .iter()
            .flat_map(|entry| entry.references.target_groups.iter().flatten())
            .any(|target| {
                *target
                    == crate::SemanticReferenceTarget::Object(
                        crate::SemanticObjectReference::Snapshot(snapshot.handle),
                    )
            })
    );
    let successor = graph
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .find(|row| row.representation.card_definition() == Some(card))
        .expect("public graveyard successor");
    let hypothesis = recipient_audit_truth(&engine, &projection, &view);
    assert_eq!(
        hypothesis.successors.get(&snapshot.handle),
        Some(&successor.handle)
    );
    let root = crate::HypotheticalPosition::from_recipient_graph(
        engine.pack.clone(),
        graph,
        &hypothesis,
        [100; 32],
    )
    .expect("opaque permanent snapshot root");
    assert_eq!(root.recipient_graph(viewer).unwrap(), *graph);
}

#[test]
fn opaque_masked_permanent_rebuilds_from_a_hidden_card_hypothesis() {
    let (mut engine, _, _, permanent) = resolve_masked_phantom(MatchId(*b"mask-root-000001"));
    let game = engine.state.root_game;
    for player in engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = false;
    }
    let (view, projection) = opponent_masked_view_and_projection(&engine);
    let graph = view.recipient().graph();
    let masked = graph
        .battlefield
        .iter()
        .find(|row| row.representation.is_face_down())
        .expect("masked permanent");
    let hypothesis = recipient_audit_truth(&engine, &projection, &view);
    assert_eq!(
        hypothesis.opaque_cards.get(&masked.handle).copied(),
        engine.card_definition(permanent)
    );
    let root = crate::HypotheticalPosition::from_recipient_graph(
        engine.pack.clone(),
        graph,
        &hypothesis,
        [91; 32],
    )
    .expect("opaque root");
    assert_eq!(root.recipient_graph(PlayerId(2)).unwrap(), *graph);
    let mut unassigned = hypothesis.clone();
    unassigned.opaque_cards.clear();
    assert_eq!(
        MagicEngine::from_semantic_graph(
            MatchId(*b"mask-root-000003"),
            [92; 32],
            engine.pack.clone(),
            graph,
            &unassigned,
        )
        .err(),
        Some(crate::SimulationError::OpaqueCardIdentity)
    );
    let definitions = |oracles: &[&str]| {
        oracles
            .iter()
            .map(|oracle| engine.pack.id_for_oracle(oracle).expect("definition"))
            .collect::<Vec<_>>()
    };
    let decklists = std::collections::BTreeMap::from([
        (
            PlayerId(1),
            definitions(&[
                BEARS,
                BEARS,
                BEARS,
                PHANTOM_MONSTER,
                TWIDDLE,
                ILLUSIONARY_MASK,
            ]),
        ),
        (PlayerId(2), definitions(&[BEARS; 6])),
    ]);
    let sampled = crate::sample_root_hypothesis(
        &engine.pack,
        graph,
        view.recipient().knowledge(),
        &hypothesis.rights,
        &decklists,
        [91; 32],
    )
    .expect("public Mask payment constrains the opaque sample");
    assert_eq!(
        sampled.opaque_cards.get(&masked.handle),
        engine.pack.id_for_oracle(PHANTOM_MONSTER).as_ref()
    );
    let sampled_root = crate::HypotheticalPosition::from_recipient_graph(
        engine.pack.clone(),
        graph,
        &sampled,
        [93; 32],
    )
    .expect("sampled Mask root");
    assert_eq!(sampled_root.recipient_graph(PlayerId(2)).unwrap(), *graph);
    let mut impossible = hypothesis;
    impossible.opaque_cards.insert(
        masked.handle,
        engine.pack.id_for_oracle(BEARS).expect("Bear"),
    );
    assert_eq!(
        MagicEngine::from_semantic_graph(
            MatchId(*b"mask-root-000005"),
            [94; 32],
            engine.pack.clone(),
            graph,
            &impossible,
        )
        .err(),
        Some(crate::SimulationError::InvalidObservation)
    );
}

#[path = "cipher_tests.rs"]
mod cipher;
#[path = "final_lane_more_tests.rs"]
mod more;
#[path = "final_lane_payment_tests.rs"]
mod payment_projection;
#[path = "spell_contract_tests.rs"]
mod spell_contracts;
