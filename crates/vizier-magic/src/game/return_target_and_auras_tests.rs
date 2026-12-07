use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};
use vizier_rules::{ActionKind, Capability, Operation, ProposalKind, Register, ValueType};

use crate::CardPack;
use crate::game::{
    MagicCommand, MagicEngine, MagicOutcome, Target,
    test_support::{self, Driver},
};
use crate::state::{
    Duration, MagicEventKind, ObjectReference, RegionPlacement, RelationEndpoint, RelationKind,
    RelationState, RuleTag, RulesSource, ZoneChangeRequest, ZoneKind,
};

fn pack(colors: &str, composed: bool) -> CardPack {
    let source = include_str!("../../../../fixtures/cards/sets/ICE/candidates.jsonl")
        .lines()
        .find(|line| line.contains("\"name\":\"Word of Undoing\""))
        .unwrap();
    let source = source
        .replace("white Auras", &format!("{colors} Auras"))
        .replace("Word of Undoing", "Generic Aura Return")
        .replace("\"mana_cost\":\"{U}\"", "\"mana_cost\":\"{0}\"");
    let mut rows = vec![test_support::CARDS.to_owned(), source];
    for (index, name, mana) in [(801, "White Aura", "{W}"), (802, "Blue Aura", "{U}")] {
        rows.push(format!(r#"{{"oracle_id":"00000000-0000-4000-8000-{index:012}","name":"{name}","layout":"normal","mana_cost":"{mana}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+1.","keywords":["Enchant"]}}"#));
    }
    rows.push(r#"{"oracle_id":"00000000-0000-4000-8000-000000000803","name":"Aura Return Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Return target creature to its owner's hand."}"#.to_owned());
    let original = CardPack::from_json_lines(&rows.join("\n")).unwrap();
    let mut catalog = original.catalog().clone();
    let program = catalog
        .programs
        .iter_mut()
        .find(|program| {
            program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::ReturnTargetAndOwnedAurasToOwnersHands,
                        ..
                    }
                )
            })
        })
        .unwrap();
    if composed {
        let player = program.parameters[1];
        let amount = Register::new(3, ValueType::Int);
        program.operations.splice(
            0..0,
            [
                Operation::ConstInt {
                    out: amount,
                    value: 2,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![player, amount],
                },
            ],
        );
        assert_eq!(program.operations.pop(), Some(Operation::Return));
        program.operations.extend([
            Operation::ConstInt {
                out: Register::new(4, ValueType::Int),
                value: 3,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, Register::new(4, ValueType::Int)],
            },
            Operation::Return,
        ]);
        program
            .required_capabilities
            .insert(Capability::LifeChangeProposal);
    }
    original.ruleset().verify(program).unwrap();
    let action_program = program.clone();
    // Keep the compiler-owned activation contract and replace only its typed
    // resolution. This fixture is not a publishable Oracle definition.
    let device = original.id_for_name("Aura Return Device").unwrap();
    let resolution = original
        .abilities(device)
        .into_iter()
        .find(|ability| ability.kind == vizier_content_magic::AbilityKind::Activated)
        .unwrap()
        .programs
        .resolution
        .unwrap();
    catalog.programs[usize::try_from(resolution.index()).unwrap()] = action_program;
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap()
}

fn board(colors: &str, composed: bool, ability: bool) -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let pack = pack(colors, composed);
    let source_name = if ability {
        "Aura Return Device"
    } else {
        "Generic Aura Return"
    };
    let id = |name| pack.id_for_name(name).unwrap();
    let decks = [
        (
            PlayerId(1),
            vec![
                id("Forest"),
                id("Forest"),
                id(source_name),
                id("White Aura"),
                id("Blue Aura"),
                id("White Aura"),
            ],
        ),
        (
            PlayerId(2),
            vec![
                id("Forest"),
                id("Forest"),
                id("Grizzly Bears"),
                id("Grizzly Bears"),
                id("White Aura"),
                id("Blue Aura"),
            ],
        ),
    ];
    let mut engine =
        MagicEngine::new_with_opening_hands(MatchId([93; 16]), [94; 32], pack, decks, 5).unwrap();
    let hand = |engine: &MagicEngine, player| {
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .to_vec()
    };
    let spell = *hand(&engine, PlayerId(1))
        .iter()
        .find(|object| engine.card_definition(**object) == engine.pack.id_for_name(source_name))
        .unwrap();
    let objects = hand(&engine, PlayerId(1))
        .into_iter()
        .chain(hand(&engine, PlayerId(2)))
        .filter(|object| {
            *object != spell && engine.card_definition(*object) != engine.pack.id_for_name("Forest")
        })
        .collect::<Vec<_>>();
    let requests = objects
        .iter()
        .map(|object| {
            ZoneChangeRequest::move_to(
                *object,
                engine.state.root_game,
                engine.location(ZoneKind::Battlefield, None),
                RegionPlacement::Top,
                // Matching owned Auras are deliberately controlled by the opponent.
                super::super::actions::permanent(PlayerId(2), engine.state.next_timestamp, false),
            )
        })
        .collect::<Vec<_>>();
    let batch = engine.zone_batch(&requests).unwrap();
    let successors = batch
        .transitions
        .iter()
        .map(|t| t.successors[0].object.id)
        .collect::<Vec<_>>();
    let bears = successors
        .iter()
        .copied()
        .filter(|object| {
            let old = batch
                .transitions
                .iter()
                .find(|t| t.successors[0].object.id == *object)
                .unwrap()
                .old_object;
            engine.card_definition(old) == engine.pack.id_for_name("Grizzly Bears")
        })
        .collect::<Vec<_>>();
    let target = bears[0];
    let aura_objects = successors
        .iter()
        .copied()
        .filter(|object| !bears.contains(object))
        .collect::<Vec<_>>();
    let relations = engine
        .state
        .relations()
        .next_ids_with_limit(aura_objects.len(), super::super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .unwrap();
    let mut events = vec![MagicEventKind::ZoneChanged(batch)];
    for (index, (aura, id)) in aura_objects.into_iter().zip(relations).enumerate() {
        events.push(MagicEventKind::RelationCreated(RelationState {
            id,
            game: engine.state.root_game,
            kind: RelationKind::Attachment,
            from: RelationEndpoint::Object(aura),
            // The second owned white Aura is attached to a different creature.
            to: RelationEndpoint::Object(if index == 2 { bears[1] } else { target }),
            source: RulesSource::Object(ObjectReference::Live(aura)),
            created_at: engine.state.next_timestamp,
            duration: Duration::WhileSource(ObjectReference::Live(aura)),
        }));
    }
    let mut driver = Driver::new();
    let outcome = engine.commit(
        driver.meta(&engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(997)),
        events,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    driver.enter_main(&mut engine);
    let source = if ability {
        let role =
            super::super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
        test_support::move_to_zone(&mut engine, spell, ZoneKind::Battlefield, None, role, 970);
        *engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .find(|object| engine.card_definition(**object) == engine.pack.id_for_name(source_name))
            .unwrap()
    } else {
        spell
    };
    (engine, driver, source, target)
}

fn count(engine: &MagicEngine, player: PlayerId, zone: ZoneKind, name: &str) -> usize {
    let zone_player = (zone != ZoneKind::Battlefield).then_some(player);
    engine
        .objects_in(engine.location(zone, zone_player))
        .iter()
        .copied()
        .filter(|object| {
            engine.owner(*object) == Some(player)
                && engine.card_definition(*object) == engine.pack.id_for_name(name)
        })
        .count()
}

fn resolve(colors: &str, composed: bool, ability: bool) -> MagicEngine {
    let (mut engine, mut driver, source, target) = board(colors, composed, ability);
    if ability {
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
            "activate Aura return".to_owned(),
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("target choice: {outcome:?}");
        };
        driver.commit(
            &mut engine,
            PlayerId(1),
            decision.choose_single(Target::Object(target)).unwrap(),
        );
    } else {
        driver.cast_target(&mut engine, PlayerId(1), source, Target::Object(target));
    }
    driver.resolve(&mut engine);
    assert_eq!(
        count(&engine, PlayerId(2), ZoneKind::Hand, "Grizzly Bears"),
        1
    );
    assert_eq!(
        count(&engine, PlayerId(1), ZoneKind::Battlefield, "White Aura"),
        1
    );
    for (name, matches) in [
        ("White Aura", colors.contains("white")),
        ("Blue Aura", colors.contains("blue")),
    ] {
        assert_eq!(
            count(&engine, PlayerId(1), ZoneKind::Hand, name),
            usize::from(matches),
            "{colors}: {name}"
        );
        assert_eq!(
            count(&engine, PlayerId(1), ZoneKind::Graveyard, name),
            usize::from(!matches)
        );
        assert_eq!(count(&engine, PlayerId(2), ZoneKind::Hand, name), 0);
        assert_eq!(count(&engine, PlayerId(2), ZoneKind::Graveyard, name), 1);
    }
    assert_eq!(
        engine.player(PlayerId(1)).unwrap().life,
        CheckedI64::new(if composed { 25 } else { 20 })
    );
    engine
}

#[test]
fn aura_return_respects_color_ownership_and_attachment() {
    super::all_tests::return_includes_foreign_owned_and_colorless_attached_auras();
    crate::game::aura_return_attached::tests::delayed_aura_refuses_departed_host_and_new_host_incarnation();
    for colors in ["white", "blue", "white or blue"] {
        resolve(colors, false, false);
    }
}

#[test]
fn aura_return_composes_with_life_changes() {
    crate::game::aura_return_attached::tests::entry_counter_is_in_the_return_transition();
    crate::game::aura_return_attached::tests::entry_counter_adds_to_the_creatures_intrinsic_counters();
    for colors in ["white", "blue", "white or blue"] {
        for ability in [false, true] {
            resolve(colors, true, ability);
        }
    }
}

#[test]
fn aura_return_compatibility_replays_composed_consumers() {
    crate::game::aura_return_attached::tests::delayed_aura_reattaches_repeatedly_with_checkpoint_and_replay();
    crate::game::aura_return_attached::tests::delayed_aura_refuses_a_later_graveyard_incarnation();
    crate::game::aura_packet_view_tests::assert_contract();
    for colors in ["white", "blue", "white or blue"] {
        let engine = resolve(colors, true, false);
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap(),
            engine.state
        );
    }
}
