use super::*;
use crate::state::{
    CHOSEN_BASIC_LAND_TYPE_DESIGNATION, CHOSEN_COLOR_DESIGNATION, CHOSEN_PLAYER_DESIGNATION, Color,
    ModeId, TypedValue,
};
use crate::{InFlightStage, InFlightSubject};
use std::collections::BTreeSet;

const PRISM: &str = "00000000-0000-4000-8000-000000000963";
const COPY: &str = "80bc56a9-40e0-48da-ae86-190e39c8a4a3";
const VISE: &str = "de7839fb-7040-48ab-a6d4-d1952972943d";

fn engine(oracle_text: &str) -> MagicEngine {
    let source = serde_json::json!({
        "oracle_id": PRISM, "name": "Entry Prism", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Artifact", "oracle_text": oracle_text
    });
    let pack = CardPack::from_json_lines(&source.to_string()).expect("entry pack");
    let definition = pack.id_for_oracle(PRISM).expect("prism");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"entry-values----"),
        [96; 32],
        pack,
        [
            (PlayerId(1), vec![definition; 10]),
            (PlayerId(2), vec![definition; 10]),
        ],
        1,
    )
    .expect("engine")
}

fn suspend(engine: &mut MagicEngine, command: &mut u64, oracle: &str) -> MagicOutcome {
    let spell = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object: spell },
    );
    pass(engine, PlayerId(1), command);
    let outcome = engine.submit(
        meta(engine, PlayerId(2), *command),
        MagicCommand::PassPriority,
    );
    *command += 1;
    outcome
}

pub(super) fn answer(engine: &MagicEngine, color: u32) -> (MagicCommandMeta, MagicCommand) {
    let pending = engine.in_flight.as_ref().expect("entry pending");
    let command = match super::super::entry_values::current_kind(engine, pending)
        .expect("entry domain")
    {
        vizier_content_magic::EntryValueKind::Opponent
        | vizier_content_magic::EntryValueKind::Player
        | vizier_content_magic::EntryValueKind::ControllingOpponent
        | vizier_content_magic::EntryValueKind::LookedAtOpponent => MagicCommand::ChooseTargets {
            decision_id: pending.decision,
            decision_revision: pending.decision_revision,
            groups: vec![TargetSelection {
                group_id: 0,
                targets: vec![Target::Player(PlayerId(2))],
                divisions: Vec::new(),
            }],
        },
        vizier_content_magic::EntryValueKind::Color
        | vizier_content_magic::EntryValueKind::ColorExceptWhite
        | vizier_content_magic::EntryValueKind::ColorExceptBlue
        | vizier_content_magic::EntryValueKind::ColorExceptBlack
        | vizier_content_magic::EntryValueKind::ColorExceptRed
        | vizier_content_magic::EntryValueKind::ColorExceptGreen
        | vizier_content_magic::EntryValueKind::CreatureType
        | vizier_content_magic::EntryValueKind::CardType
        | vizier_content_magic::EntryValueKind::Listed(_)
        | vizier_content_magic::EntryValueKind::AnchorWords { .. }
        | vizier_content_magic::EntryValueKind::Parity => MagicCommand::ChooseModes {
            decision_id: pending.decision,
            decision_revision: pending.decision_revision,
            modes: vec![ModeId(color)],
        },
        vizier_content_magic::EntryValueKind::OtherCreature => {
            unreachable!("no test of this module chooses a creature")
        }
        // `color` is the index of the name in the card name registry.
        vizier_content_magic::EntryValueKind::CardName(_) => MagicCommand::ChooseValue {
            decision_id: pending.decision,
            decision_revision: pending.decision_revision,
            value: crate::state::DecisionValue::CardName(
                vizier_content_magic::CardNameId::from_index(color),
            ),
        },
        vizier_content_magic::EntryValueKind::BasicLandType => MagicCommand::ChooseBasicLandType {
            decision_id: pending.decision,
            decision_revision: pending.decision_revision,
            land_type: vizier_content_magic::BasicLandType::Swamp,
        },
    };
    (
        meta(engine, pending.decision_player, pending.meta.command_id.0),
        command,
    )
}

fn restore(engine: &MagicEngine) -> MagicEngine {
    MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
        .expect("entry restore")
}

fn aura_engine() -> MagicEngine {
    let basics = CARDS
        .lines()
        .filter(|line| line.contains("\"type_line\":\"Basic Land"))
        .collect::<Vec<_>>()
        .join("\n");
    let source = format!(
        "{basics}\n{}",
        format_args!(
            r#"{{"oracle_id":"{PRISM}","name":"Entry Prism","layout":"normal","mana_cost":"{{0}}","type_line":"Enchantment — Aura","oracle_text":"Enchant land you control\nAs this Aura enters, choose a basic land type, a color, and an opponent.\nEnchanted land is the chosen type.","keywords":["Enchant"]}}"#
        )
    );
    let pack = CardPack::from_json_lines(&source).expect("entry Aura pack");
    let aura = pack.id_for_oracle(PRISM).expect("Aura");
    let land = pack.id_for_oracle(MOUNTAIN).expect("land");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"aura-entry-value"),
        [98; 32],
        pack,
        [
            (PlayerId(1), vec![aura, land]),
            (PlayerId(2), vec![land, land]),
        ],
        2,
    )
    .expect("Aura engine")
}

#[test]
fn aura_entry_consumes_all_domains_before_attaching_and_restores_each_choice() {
    use crate::state::{RelationEndpoint, RelationKind};

    let mut engine = aura_engine();
    let initial = engine.state.clone();
    let mut command = 1;
    play_land(&mut engine, PlayerId(1), &mut command, MOUNTAIN);
    let land = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    let aura = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, PRISM);
    cast_target(
        &mut engine,
        PlayerId(1),
        &mut command,
        aura,
        Target::Object(land),
    );
    pass(&mut engine, PlayerId(1), &mut command);
    let outcome = engine.submit(
        meta(&engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    );
    assert!(matches!(outcome, MagicOutcome::SuspendedBasicLandType(_)));
    let stack_aura = object_in(&engine, None, ZoneKind::Stack, PRISM);
    let before = engine.state.clone();
    for kind in [
        vizier_content_magic::EntryValueKind::BasicLandType,
        vizier_content_magic::EntryValueKind::Color,
        vizier_content_magic::EntryValueKind::Opponent,
    ] {
        let pending = engine.in_flight.as_ref().expect("entry choice");
        assert_eq!(
            super::super::entry_values::current_kind(&engine, pending),
            Some(kind)
        );
        assert_eq!(engine.state, before, "entry must remain atomic");
        assert!(!engine.state.relations().iter().any(|(_, relation)| {
            relation.kind == RelationKind::Attachment
                && relation.to == RelationEndpoint::Object(land)
        }));
        let mut restored = restore(&engine);
        restored.set_execution_mode(ExecutionMode::Production);
        let (meta, choice) = answer(&engine, 3);
        let outcome = engine.submit(meta, choice.clone());
        assert_eq!(restored.submit(meta, choice.clone()), outcome);
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        assert_eq!(engine.submit(meta, choice), outcome, "answer retry");
    }
    assert!(engine.in_flight.is_none());
    assert!(engine.state.objects().get(stack_aura).is_none());
    let aura = object_in(&engine, None, ZoneKind::Battlefield, PRISM);
    assert!(engine.state.relations().iter().any(|(_, relation)| {
        relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(aura)
            && relation.to == RelationEndpoint::Object(land)
    }));
    assert_eq!(
        engine
            .state
            .objects()
            .get(aura)
            .expect("Aura")
            .designations
            .len(),
        3
    );
    assert_eq!(
        super::super::basic_land_type_choice::current_designation(
            &engine,
            &ObjectReference::Live(aura),
        ),
        Some(i64::from(
            vizier_content_magic::BasicLandType::Swamp.runtime_bit()
        ))
    );
    let swamp = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for("Swamp")
        .expect("Swamp");
    assert_eq!(
        engine
            .current_characteristics(land)
            .expect("enchanted land")
            .type_line
            .subtypes,
        vec![swamp]
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("Aura replay"),
        engine.state
    );
    assert_eq!(restore(&engine).state, engine.state);
}

#[test]
fn entry_values_compose_ordered_domains_and_replay_after_every_choice() {
    crate::game::chosen_color_mana::tests::chosen_color_query_reads_only_this_incarnations_color_slot();
    super::super::entry_values::creature_type::tests::creature_choice_accepts_every_pinned_type_and_rejects_other_subtypes();
    for declaration in [
        "an opponent",
        "a color",
        "a basic land type",
        "a basic land type, a color, and an opponent",
        "a color, a basic land type, an opponent, and a basic land type",
        "a color and an opponent",
        "an opponent, a color, and an opponent",
    ] {
        let mut engine = engine(&format!("As this artifact enters, choose {declaration}."));
        let initial = engine.state.clone();
        let mut command = 1;
        suspend(&mut engine, &mut command, PRISM);
        let suspended_state = engine.state.clone();
        let mut decisions = BTreeSet::new();
        let mut colors = 0;
        let mut opponents = 0;
        let mut land_types = 0;
        while engine.in_flight.is_some() {
            assert!(decisions.insert(engine.in_flight.as_ref().expect("pending").decision));
            let is_color = engine.project(PlayerId(1)).mode.is_some();
            let is_land_type = engine.project(PlayerId(1)).basic_land_type.is_some();
            colors += usize::from(is_color);
            land_types += usize::from(is_land_type);
            opponents += usize::from(!is_color && !is_land_type);
            assert!(engine.project(PlayerId(2)).mode.is_none());
            assert!(engine.project(PlayerId(2)).decision.is_none());
            assert!(engine.project(PlayerId(2)).basic_land_type.is_none());
            let mut restored = restore(&engine);
            restored.set_execution_mode(ExecutionMode::Production);
            let (meta, command) = answer(&engine, 3);
            let expected = engine.submit(meta, command.clone());
            assert_eq!(restored.submit(meta, command.clone()), expected);
            assert_eq!(restored.state, engine.state);
            assert_eq!(
                restored.serialization_record().in_flight,
                engine.serialization_record().in_flight
            );
            let after = engine.serialization_record();
            assert_eq!(engine.submit(meta, command), expected, "answer retry");
            assert_eq!(engine.serialization_record(), after);
            if engine.in_flight.is_some() {
                assert_eq!(engine.state, suspended_state);
            }
        }
        let permanent = object_in(&engine, None, ZoneKind::Battlefield, PRISM);
        let designations = &engine
            .state
            .objects()
            .get(permanent)
            .expect("permanent")
            .designations;
        assert_eq!(designations.len(), colors + opponents + land_types);
        for (kind, count, value) in [
            (
                CHOSEN_BASIC_LAND_TYPE_DESIGNATION,
                land_types,
                TypedValue::BasicLandType(vizier_content_magic::BasicLandType::Swamp),
            ),
            (
                CHOSEN_COLOR_DESIGNATION,
                colors,
                TypedValue::Color(Color::Black),
            ),
            (
                CHOSEN_PLAYER_DESIGNATION,
                opponents,
                TypedValue::Player(PlayerId(2)),
            ),
        ] {
            let values = designations
                .iter()
                .filter(|designation| designation.kind == kind)
                .collect::<Vec<_>>();
            assert_eq!(values.len(), count);
            for (slot, designation) in values.into_iter().enumerate() {
                assert_eq!(designation.slot as usize, slot);
                assert_eq!(designation.value, value);
            }
        }
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
            engine.state
        );
        assert_eq!(restore(&engine).state, engine.state);
    }
}

#[test]
fn entry_values_reject_wrong_domain_stale_identity_and_invalid_prefix() {
    let mut engine = engine("As this artifact enters, choose a color, an opponent, and a color.");
    suspend(&mut engine, &mut 1, PRISM);
    let pending = engine.in_flight.as_ref().expect("pending").clone();
    let view = engine.project(PlayerId(1)).mode.expect("color choice");
    assert!(!view.cancelable);
    assert_eq!(view.prompt, "Choose a color");
    assert_eq!(
        view.labels.values().map(String::as_str).collect::<Vec<_>>(),
        ["White", "Blue", "Black", "Red", "Green"]
    );
    let (meta, valid) = answer(&engine, 1);
    for command in [
        MagicCommand::ChooseModes {
            decision_id: pending.decision,
            decision_revision: pending.decision_revision,
            modes: vec![ModeId(6)],
        },
        MagicCommand::ChooseModes {
            decision_id: pending.decision,
            decision_revision: pending.decision_revision,
            modes: vec![ModeId(1), ModeId(2)],
        },
        MagicCommand::DecisionCancellation {
            decision_id: pending.decision,
            decision_revision: pending.decision_revision,
        },
    ] {
        assert!(matches!(
            engine.submit(meta, command),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.in_flight.as_ref(), Some(&pending));
    }
    assert!(matches!(
        engine.submit(meta, valid),
        MagicOutcome::Suspended(_)
    ));
    for wrong in [
        None,
        Some(TypedValue::Player(PlayerId(2))),
        Some(TypedValue::Integer(vizier_core::CheckedI64::new(1))),
    ] {
        let mut record = engine.serialization_record();
        let cursor = record.in_flight.as_mut().expect("cursor");
        let InFlightStage::EntryValues(progress) = &mut cursor.stage else {
            panic!("entry stage");
        };
        progress.chosen[0] = wrong;
        cursor.refresh_hash();
        assert!(MagicEngine::from_serialization_record(engine.pack.clone(), record).is_err());
    }
    let (meta, _) = answer(&engine, 1);
    assert!(matches!(
        engine.submit(
            meta,
            MagicCommand::ChooseTargets {
                decision_id: pending.decision,
                decision_revision: pending.decision_revision,
                groups: vec![TargetSelection {
                    group_id: 0,
                    targets: vec![Target::Player(PlayerId(2))],
                    divisions: Vec::new()
                }],
            }
        ),
        MagicOutcome::Rejected(_)
    ));
    let mut record = engine.serialization_record();
    let cursor = record.in_flight.as_mut().expect("cursor");
    cursor.subject = InFlightSubject::ResolutionAbility(cursor.subject.object());
    cursor.refresh_hash();
    assert!(MagicEngine::from_serialization_record(engine.pack.clone(), record).is_err());
}

#[test]
fn entry_values_bound_sixteen_repeated_choices_with_distinct_identities() {
    let oracle_text = ["As this artifact enters, choose a color."; 16].join("\n");
    let mut engine = engine(&oracle_text);
    suspend(&mut engine, &mut 1, PRISM);
    let mut ids = BTreeSet::new();
    for index in 0..16 {
        assert!(ids.insert(engine.in_flight.as_ref().expect("pending").decision));
        let (meta, command) = answer(&engine, index % 5 + 1);
        let outcome = engine.submit(meta, command);
        if index == 15 {
            committed(&outcome);
        } else {
            assert!(matches!(outcome, MagicOutcome::SuspendedModes(_)));
        }
        engine = restore(&engine);
    }
    assert!(engine.in_flight.is_none());
}

#[test]
fn copy_artifact_runs_copied_entry_values_and_validates_prepared_snapshot() {
    let supported = include_str!("../../../../fixtures/cards/supported-playtest.jsonl");
    let source = supported
        .lines()
        .filter(|line| line.contains(COPY) || line.contains(VISE))
        .collect::<Vec<_>>()
        .join("\n");
    let pack = CardPack::from_json_lines(&source).expect("copy and vise pack");
    let copy = pack.id_for_oracle(COPY).expect("copy");
    let vise = pack.id_for_oracle(VISE).expect("vise");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"copy-entry-value"),
        [97; 32],
        pack,
        [
            (PlayerId(1), vec![copy, vise]),
            (PlayerId(2), vec![copy, vise]),
        ],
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
    let initial = engine.state.clone();
    let mut command = 1;
    assert!(matches!(
        suspend(&mut engine, &mut command, VISE),
        MagicOutcome::Suspended(_)
    ));
    let (meta, choice) = answer(&engine, 1);
    committed(&engine.submit(meta, choice));
    let vise = object_in(&engine, None, ZoneKind::Battlefield, VISE);
    let MagicOutcome::SuspendedObjectChoice(copy_choice) = suspend(&mut engine, &mut command, COPY)
    else {
        panic!("copy choice");
    };
    let copy_meta = super::meta(&engine, PlayerId(1), command - 1);
    let outcome = engine.submit(copy_meta, copy_choice.choose(vise).expect("copy vise"));
    assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
    engine = restore(&engine);
    let mut record = engine.serialization_record();
    let cursor = record.in_flight.as_mut().expect("pending entry");
    let InFlightStage::EntryValues(progress) = &mut cursor.stage else {
        panic!("entry stage");
    };
    progress
        .copy
        .as_mut()
        .expect("prepared copy")
        .copiable
        .colors = vizier_content_magic::ColorSet::from_bits(1).expect("white");
    cursor.refresh_hash();
    assert!(MagicEngine::from_serialization_record(engine.pack.clone(), record).is_err());
    let (meta, choice) = answer(&engine, 1);
    committed(&engine.submit(meta, choice));
    let copy = object_in(&engine, None, ZoneKind::Battlefield, COPY);
    assert_eq!(
        super::super::entry_values::chosen_player(&engine.state, copy),
        Some(PlayerId(2))
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("copy replay"),
        engine.state
    );
}

/// The options of a restricted name choice are the names that the check of
/// one answer admits.
#[test]
fn restricted_name_options_equal_the_names_that_an_answer_check_admits() {
    use crate::game::entry_values::name_choice::{admits, names_within};
    use vizier_content_magic::{CardNameId, NameRestriction};

    let source = [
        (
            "00000000-0000-4000-8000-000000000971",
            "Test Bear",
            "Creature — Bear",
        ),
        (
            "00000000-0000-4000-8000-000000000972",
            "Test Ground",
            "Land",
        ),
        (
            "00000000-0000-4000-8000-000000000973",
            "Test Plain",
            "Basic Land — Plains",
        ),
        (
            "00000000-0000-4000-8000-000000000974",
            "Test Relic",
            "Artifact",
        ),
        (
            "00000000-0000-4000-8000-000000000975",
            "Test Walker",
            "Artifact Creature — Golem",
        ),
    ]
    .map(|(oracle_id, name, type_line)| {
        serde_json::json!({
            "oracle_id": oracle_id, "name": name, "layout": "normal",
            "type_line": type_line,
            "oracle_text": if matches!(type_line, "Land" | "Artifact") { "{T}: Add {C}." } else { "" },
            "power": "1", "toughness": "1"
        })
        .to_string()
    })
    .join("\n");
    let pack = CardPack::from_json_lines(&source).expect("name pack");
    let definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000971")
        .expect("bear");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"entry-values----"),
        [96; 32],
        pack,
        [
            (PlayerId(1), vec![definition; 10]),
            (PlayerId(2), vec![definition; 10]),
        ],
        1,
    )
    .expect("engine");
    let names = engine.pack.catalog().registries.card_names.entries().len();
    for restriction in NameRestriction::ALL {
        let expected = (0..u32::try_from(names).expect("name count"))
            .map(CardNameId::from_index)
            .filter(|name| admits(&engine, *name, restriction))
            .collect::<Vec<_>>();
        assert_eq!(
            names_within(&engine, restriction),
            expected,
            "{restriction:?}"
        );
    }
}
