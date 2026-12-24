use super::*;
use crate::state::ObjectReference;
use vizier_core::{ObjectId, PlayerId};

#[test]
fn unearth_empty_capture_requires_its_exact_linked_producer_and_exile_payload() {
    let pack = crate::CardPack::from_json_lines(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001280","name":"Unearth Witness","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Zombie","power":"2","toughness":"1","oracle_text":"Unearth {1}{B}"}"#,
    ).unwrap();
    let producer = pack
        .abilities(pack.id_for_name("Unearth Witness").unwrap())
        .into_iter()
        .find(|ability| ability.kind == vizier_content_magic::AbilityKind::Activated)
        .unwrap();
    let payload = pack
        .catalog()
        .linked_ability_pair(producer.id)
        .and_then(|id| pack.catalog().ability(id))
        .unwrap();
    assert!(valid(payload, pack.catalog(), &[]));
    assert!(!valid(
        payload,
        pack.catalog(),
        &[TypedValue::Player(PlayerId(1))]
    ));
    let mut unlinked = payload.clone();
    unlinked.link.as_mut().unwrap().group += 1;
    assert!(!valid(&unlinked, pack.catalog(), &[]));
    let mut wrong_step = payload.clone();
    wrong_step.trigger.as_mut().unwrap().step = Some(vizier_content_magic::TriggerStep::Upkeep);
    assert!(!valid(&wrong_step, pack.catalog(), &[]));
    for program in [
        producer.programs.resolution.unwrap(),
        payload.programs.resolution.unwrap(),
    ] {
        let mut changed = pack.catalog().clone();
        changed.programs[usize::try_from(program.index()).unwrap()]
            .operations
            .remove(1);
        assert!(
            !valid(payload, &changed, &[]),
            "missing producer or exile instruction"
        );
    }
}

#[path = "trigger_capture_schema_registered_tests.rs"]
mod native_registration;
#[path = "trigger_capture_schema_observer_tests.rs"]
mod observers;

#[test]
fn catalog_event_payloads_require_their_actual_public_registration() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let objects = vec![
        TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(1, 1))),
        TypedValue::Object(ObjectReference::LastKnown(
            crate::state::LastKnownId::from_index(1),
        )),
    ];
    for name in [
        "Runesword",
        "War Barge",
        "Whippoorwill",
        "Phantasmal Mount",
        "Merieke Ri Berit",
        "Magus of the Unseen",
        "Ray of Command",
    ] {
        let owner = pack.abilities(pack.id_for_name(name).unwrap())[0].owner;
        let ability = pack
            .catalog()
            .abilities
            .iter()
            .find(|ability| {
                ability.owner == owner
                    && ability
                        .link
                        .is_some_and(|link| link.role == AbilityLinkRole::Pair)
                    && ability.trigger.as_ref().is_some_and(|trigger| {
                        matches!(
                            trigger.event,
                            TriggerEventKind::ZoneChange | TriggerEventKind::ControllerChanged
                        )
                    })
            })
            .unwrap_or_else(|| panic!("catalog-event followup for {name}"));
        let values = match name {
            // Captures are keyed by tag. A later write to the same
            // tag replaces the subject used by the continuous effect.
            "War Barge" | "Runesword" => {
                vec![objects[0].clone()]
            }
            "Merieke Ri Berit" | "Magus of the Unseen" | "Ray of Command" => {
                vec![objects[0].clone(), TypedValue::Player(PlayerId(1))]
            }
            _ => objects.clone(),
        };
        assert!(
            catalog_event::valid(ability, pack.catalog(), &values),
            "{name}"
        );
        assert!(valid(ability, pack.catalog(), &values), "{name}");
        for denied in [
            vec![],
            values[..values.len() - 1].to_vec(),
            {
                let mut extra = values.clone();
                extra.push(objects[0].clone());
                extra
            },
            {
                let mut scalar = values.clone();
                scalar[0] = TypedValue::Integer(1.into());
                scalar
            },
        ] {
            assert!(
                !catalog_event::valid(ability, pack.catalog(), &denied),
                "{name}"
            );
        }
        let mut foreign = ability.clone();
        foreign.link.as_mut().unwrap().group += 1;
        assert!(!catalog_event::valid(&foreign, pack.catalog(), &values));
        let mut wrong_owner = ability.clone();
        wrong_owner.owner = pack.abilities(pack.id_for_name("Time Elemental").unwrap())[0].owner;
        assert!(!catalog_event::valid(&wrong_owner, pack.catalog(), &values));
        let source = pack
            .catalog()
            .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
            .and_then(|id| pack.catalog().ability(id))
            .unwrap();
        let index = usize::try_from(source.programs.resolution.unwrap().index()).unwrap();
        if name == "Runesword" {
            let program = &pack.catalog().programs[index];
            let writes = program
                .operations
                .iter()
                .filter_map(|op| {
                    if let vizier_rules::Operation::Capture { capture_tag, value } = op {
                        Some((*capture_tag, *value))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(writes.len(), 2);
            assert_eq!(writes[0].0, writes[1].0);
            assert_ne!(writes[0].1, writes[1].1);
            assert!(!catalog_event::valid(ability, pack.catalog(), &objects));
        }
        let mut unscheduled = pack.catalog().clone();
        unscheduled.programs[index].operations.retain(|operation| {
            !matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                    ..
                }
            )
        });
        assert!(!catalog_event::valid(ability, &unscheduled, &values));
        let mut unwritten = pack.catalog().clone();
        unwritten.programs[index]
            .operations
            .retain(|operation| !matches!(operation, vizier_rules::Operation::Capture { .. }));
        assert!(!catalog_event::valid(ability, &unwritten, &values));
        let mut unused_declaration = pack.catalog().clone();
        unused_declaration.programs[index]
            .captures
            .push(vizier_rules::CaptureSpec {
                tag: 999,
                kind: vizier_rules::CaptureKind::ChosenValue,
                value_type: vizier_rules::ValueType::Int,
            });
        assert!(catalog_event::valid(ability, &unused_declaration, &values));
        let mut unknown_query = pack.catalog().clone();
        let query_input = unknown_query.programs[index].parameters[0];
        unknown_query.programs[index].operations.insert(
            0,
            vizier_rules::Operation::Query {
                out: vizier_rules::Register::new(999, vizier_rules::ValueType::Int),
                kind: vizier_rules::QueryKind::TargetPower,
                inputs: vec![query_input],
            },
        );
        assert!(!catalog_event::valid(ability, &unknown_query, &values));
        if matches!(values.last(), Some(TypedValue::Player(_))) {
            let mut wrong_player = values.clone();
            *wrong_player.last_mut().unwrap() = objects[0].clone();
            assert!(!catalog_event::valid(
                ability,
                pack.catalog(),
                &wrong_player
            ));
        }
    }
}

#[test]
fn a_created_watch_takes_its_captures_from_its_own_event() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let creature = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(1, 1)));
    for name in [
        "Sandals of Abdallah",
        "Kjeldoran Elite Guard",
        "Kjeldoran Guard",
    ] {
        let owner = pack.abilities(pack.id_for_name(name).unwrap())[0].owner;
        let watch = pack
            .catalog()
            .abilities
            .iter()
            .find(|ability| {
                ability.owner == owner
                    && ability.link.is_some_and(|link| {
                        link.role == vizier_content_magic::CREATED_WATCH_LINK_ROLE
                    })
            })
            .unwrap_or_else(|| panic!("created watch of {name}"));
        assert!(
            valid(watch, pack.catalog(), std::slice::from_ref(&creature)),
            "{name}"
        );
        for denied in [
            vec![],
            vec![TypedValue::Integer(1.into())],
            vec![creature.clone(), creature.clone()],
        ] {
            assert!(!valid(watch, pack.catalog(), &denied), "{name}: {denied:?}");
        }
    }
}

#[test]
fn catalog_event_tap_proposal_requires_a_public_target_and_boolean_state() {
    use vizier_rules::{Operation, ProposalKind, Register, ValueType};
    let pack = crate::CardPack::from_json_lines(
        r#"{"oracle_id":"adf41d29-403d-4936-9689-3148d103e700","name":"Ray of Command","layout":"normal","mana_cost":"{3}{U}","type_line":"Instant","oracle_text":"Untap target creature an opponent controls and gain control of it until end of turn. That creature gains haste until end of turn. When you lose control of the creature, tap it."}"#,
    ).unwrap();
    let source = pack
        .abilities(pack.id_for_name("Ray of Command").unwrap())
        .into_iter()
        .find(|ability| ability.kind == vizier_content_magic::AbilityKind::Spell)
        .unwrap();
    let linked = pack
        .catalog()
        .linked_ability_pair(source.id)
        .and_then(|id| pack.catalog().ability(id))
        .unwrap();
    let values = [
        TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(1, 1))),
        TypedValue::Player(PlayerId(1)),
    ];
    assert!(catalog_event::valid(linked, pack.catalog(), &values));
    let index = usize::try_from(source.programs.resolution.unwrap().index()).unwrap();
    for edit in 0..3 {
        let mut changed = pack.catalog().clone();
        let Operation::ProposeEvent { kind, inputs } = changed.programs[index]
            .operations
            .iter_mut()
            .find(|op| {
                matches!(
                    op,
                    Operation::ProposeEvent {
                        kind: ProposalKind::TapState,
                        ..
                    }
                )
            })
            .unwrap()
        else {
            unreachable!()
        };
        match edit {
            0 => inputs[0] = Register::new(999, ValueType::Target),
            1 => inputs[1] = inputs[0],
            _ => *kind = ProposalKind::CounterChange,
        }
        assert!(!catalog_event::valid(linked, &changed, &values));
    }
}

#[test]
fn attached_unblocked_triggers_keep_their_public_defender_and_attacker_captures() {
    super::attached_damage_tests::attached_damage_capture_accepts_a_subject_object_and_amount();
    let pack = crate::game::test_support::supported_playtest_pack();
    let player = TypedValue::Player(PlayerId(2));
    let attacker = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(1, 1)));
    let captures = [player.clone(), attacker.clone()];
    for name in ["Farrel's Mantle", "Cloak of Confusion"] {
        let ability = pack
            .attacker_unblocked_trigger_definitions(pack.id_for_name(name).unwrap())
            .next()
            .unwrap();
        assert!(valid(ability, pack.catalog(), &captures), "{name}");
        for denied in [
            vec![],
            vec![player.clone()],
            vec![TypedValue::Integer(2.into())],
            vec![attacker.clone()],
            vec![attacker.clone(), player.clone()],
            vec![player.clone(), player.clone()],
        ] {
            assert!(!valid(ability, pack.catalog(), &denied));
        }
        let mut unrelated = ability.clone();
        unrelated.trigger.as_mut().unwrap().subject = TriggerSubject::Source;
        assert!(!valid(&unrelated, pack.catalog(), &captures));
        let mut no_attachment = ability.clone();
        no_attachment
            .traits
            .remove(&vizier_content_magic::AbilityTrait::UsesAttachedObject);
        assert!(!valid(&no_attachment, pack.catalog(), &captures));
        let mut unresolved = ability.clone();
        unresolved.programs.resolution = None;
        assert!(!valid(&unresolved, pack.catalog(), &captures));
    }
}

#[test]
fn tapped_subject_capture_follows_the_pinned_object_parameter() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let ability = pack
        .permanent_tapped_trigger_definitions(pack.id_for_name("Freyalise's Winds").unwrap())
        .next()
        .unwrap();
    let values = vec![
        TypedValue::Player(PlayerId(1)),
        TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(1, 1))),
    ];
    assert!(valid(ability, pack.catalog(), &values));
    for denied in [
        vec![],
        values[..1].to_vec(),
        values[1..].to_vec(),
        vec![values[0].clone(), TypedValue::Integer(1.into())],
        vec![values[0].clone(), values[1].clone(), values[1].clone()],
    ] {
        assert!(!valid(ability, pack.catalog(), &denied));
    }
    let mut source_only = ability.clone();
    source_only.trigger.as_mut().unwrap().subject = TriggerSubject::Source;
    assert!(valid(&source_only, pack.catalog(), &values[..1]));
    assert!(!valid(&source_only, pack.catalog(), &values));
    let mut no_object = pack.catalog().clone();
    no_object.programs[usize::try_from(ability.programs.resolution.unwrap().index()).unwrap()]
        .parameters
        .retain(|parameter| parameter.value_type != vizier_rules::ValueType::Object);
    assert!(valid(ability, &no_object, &values[..1]));
    assert!(!valid(ability, &no_object, &values));
}

#[test]
fn linked_schedule_sources_require_their_pinned_public_pair() {
    let pack = crate::game::test_support::supported_playtest_pack();
    for name in ["Rukh Egg", "Carrier Pigeons"] {
        let definition = pack.id_for_name(name).unwrap();
        let source = pack
            .abilities(definition)
            .into_iter()
            .find(|ability| {
                ability
                    .link
                    .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
            })
            .unwrap();
        let followup = pack
            .catalog()
            .linked_ability_pair(source.id)
            .and_then(|id| pack.catalog().ability(id))
            .unwrap();
        assert!(
            linked_scheduled_followup(followup, pack.catalog()),
            "{name}"
        );
        assert!(valid(followup, pack.catalog(), &[]), "{name}");
        assert!(!valid(
            followup,
            pack.catalog(),
            &[TypedValue::Integer(1.into())]
        ));
        if !followup.token_definitions.is_empty() {
            let mut missing_token = followup.clone();
            missing_token.token_definitions.clear();
            assert!(!valid(&missing_token, pack.catalog(), &[]));
            let mut extra_token = followup.clone();
            extra_token
                .token_definitions
                .push(followup.token_definitions[0]);
            assert!(!valid(&extra_token, pack.catalog(), &[]));
            let mut unknown_token = followup.clone();
            unknown_token.token_definitions[0] =
                vizier_content_magic::TokenDefId::from_index(u32::MAX);
            assert!(!valid(&unknown_token, pack.catalog(), &[]));
        }
        let captures = [TypedValue::Object(ObjectReference::Live(
            ObjectId::from_parts(13, 1),
        ))];
        assert!(valid(source, pack.catalog(), &captures), "{name}");
        assert!(!valid(source, pack.catalog(), &[]));
        assert!(!valid(
            source,
            pack.catalog(),
            &[TypedValue::Integer(1.into())]
        ));
        assert!(!valid(
            source,
            pack.catalog(),
            &[captures[0].clone(), captures[0].clone()]
        ));
        let mut wrong_group = source.clone();
        wrong_group.link.as_mut().unwrap().group += 1;
        assert!(!valid(&wrong_group, pack.catalog(), &captures));
        let mut wrong_owner = source.clone();
        wrong_owner.owner = pack.abilities(pack.id_for_name("Time Elemental").unwrap())[0].owner;
        assert!(!valid(&wrong_owner, pack.catalog(), &captures));
        let mut wrong_role = source.clone();
        wrong_role.link.as_mut().unwrap().role = AbilityLinkRole::Pair;
        assert!(!valid(&wrong_role, pack.catalog(), &captures));
        let mut unscheduled = source.clone();
        unscheduled.programs.resolution = None;
        assert!(!valid(&unscheduled, pack.catalog(), &captures));
    }
}

#[test]
fn suspend_continuation_marker_requires_its_printed_public_producer() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007264","name":"Public Suspend Producer","layout":"normal","mana_cost":"{4}{G}","type_line":"Creature — Beast","oracle_text":"Suspend 1—{G}","power":"3","toughness":"3"}
{"oracle_id":"00000000-0000-4000-8000-000000007266","name":"Unrelated Public Upkeep","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, you may remove two vitality counters from this enchantment. If you do, you gain 3 life."}"#;
    let pack = crate::CardPack::from_json_lines(source).unwrap();
    let printed = pack.abilities(pack.id_for_name("Public Suspend Producer").unwrap())[0];
    let ordinary = pack.abilities(pack.id_for_name("Unrelated Public Upkeep").unwrap())[0];
    let marker = TypedValue::Rule(crate::game::suspend::LAST_REMOVED_RULE);
    assert!(valid(
        printed,
        pack.catalog(),
        std::slice::from_ref(&marker)
    ));
    assert!(!valid(
        ordinary,
        pack.catalog(),
        std::slice::from_ref(&marker)
    ));
    for captures in [
        vec![],
        vec![marker.clone(), marker.clone()],
        vec![TypedValue::Rule(crate::game::suspend::SUSPEND_RULE)],
        vec![TypedValue::Rule(crate::state::RuleTag(0))],
        vec![TypedValue::Rule(crate::state::RuleTag(999))],
    ] {
        assert!(!valid(printed, pack.catalog(), &captures));
    }
    for denied in [
        vizier_content_magic::AbilityDefinition {
            owner: ordinary.owner,
            ..printed.clone()
        },
        vizier_content_magic::AbilityDefinition {
            mechanic: ordinary.mechanic,
            ..printed.clone()
        },
        vizier_content_magic::AbilityDefinition {
            active_zones: ordinary.active_zones.clone(),
            ..printed.clone()
        },
    ] {
        assert!(!valid(
            &denied,
            pack.catalog(),
            std::slice::from_ref(&marker)
        ));
    }
}

#[test]
fn public_target_power_followup_keeps_only_its_proven_capture_layout() {
    let pack = crate::CardPack::from_artifact(include_bytes!(
        "../../../../fixtures/cardpacks/unlimited-playtest.vzc"
    ))
    .unwrap();
    let card = pack.id_for_name("Berserk").unwrap();
    let source = pack
        .abilities(card)
        .into_iter()
        .find(|ability| ability.kind == vizier_content_magic::AbilityKind::Spell)
        .unwrap();
    let followup = pack
        .catalog()
        .linked_ability_pair(source.id)
        .and_then(|id| pack.catalog().ability(id))
        .unwrap();
    let target = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(2, 1)));
    assert!(valid(
        followup,
        pack.catalog(),
        &[
            target.clone(),
            TypedValue::Integer(5.into()),
            TypedValue::Integer(0.into())
        ]
    ));
    for captures in [
        vec![target.clone(), TypedValue::Integer(5.into())],
        vec![target.clone(), target.clone(), target.clone()],
        vec![
            target.clone(),
            TypedValue::Integer((-1).into()),
            TypedValue::Integer(0.into()),
        ],
        vec![
            target.clone(),
            TypedValue::Integer(5.into()),
            TypedValue::Integer(1.into()),
        ],
    ] {
        assert!(!valid(followup, pack.catalog(), &captures));
    }
    let mut unrelated = followup.clone();
    unrelated.link.as_mut().unwrap().group += 1;
    assert!(!valid(
        &unrelated,
        pack.catalog(),
        &[
            target,
            TypedValue::Integer(5.into()),
            TypedValue::Integer(0.into())
        ]
    ));
}

#[test]
fn linked_damage_schedule_carries_only_its_damaged_player() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = pack.id_for_name("Nafs Asp").unwrap();
    let source = pack
        .abilities(card)
        .into_iter()
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        })
        .unwrap();
    assert!(valid(
        source,
        pack.catalog(),
        &[TypedValue::Player(PlayerId(2))]
    ));
    for captures in [
        vec![],
        vec![TypedValue::Integer(2.into())],
        vec![
            TypedValue::Player(PlayerId(2)),
            TypedValue::Player(PlayerId(1)),
        ],
    ] {
        assert!(!valid(source, pack.catalog(), &captures));
    }
    let mut unrelated = source.clone();
    unrelated.link.as_mut().unwrap().group += 1;
    assert!(!valid(
        &unrelated,
        pack.catalog(),
        &[TypedValue::Player(PlayerId(2))]
    ));
}

#[test]
fn time_elemental_combat_schedule_has_public_empty_capture() {
    let pack = crate::CardPack::from_json_lines(
        r#"{"oracle_id":"d89075a3-4413-4796-a055-eef51fddb7f3","name":"Time Elemental","layout":"normal","mana_cost":"{2}{U}","type_line":"Creature — Elemental","oracle_text":"When this creature attacks or blocks, at end of combat, sacrifice it and it deals 5 damage to you.\n{2}{U}{U}, {T}: Return target permanent that isn't enchanted to its owner's hand.","power":"0","toughness":"2"}"#,
    )
    .expect("pack");
    let definition = pack
        .id_for_oracle("d89075a3-4413-4796-a055-eef51fddb7f3")
        .expect("Time Elemental");
    let ability = pack
        .abilities(definition)
        .into_iter()
        .find(|ability| {
            ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == TriggerEventKind::AttackersDeclared)
        })
        .expect("combat trigger");
    assert!(valid(ability, pack.catalog(), &[]));
}

#[test]
fn time_elemental_end_of_combat_followup_uses_its_source_and_controller() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = pack.id_for_name("Time Elemental").expect("card");
    let source = pack
        .abilities(card)
        .into_iter()
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.event == TriggerEventKind::AttackersDeclared)
        })
        .expect("combat schedule");
    let delayed = pack
        .catalog()
        .linked_ability_pair(source.id)
        .and_then(|id| pack.catalog().ability(id))
        .expect("end-of-combat followup");
    assert!(valid(delayed, pack.catalog(), &[]));
    assert!(!valid(
        delayed,
        pack.catalog(),
        &[TypedValue::Player(PlayerId(1))]
    ));
    let mut unrelated = delayed.clone();
    unrelated.link.as_mut().expect("link").group += 1;
    assert!(!valid(&unrelated, pack.catalog(), &[]));
}

#[test]
fn wall_of_dust_schedules_the_captured_blocked_creature() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = pack.id_for_name("Wall of Dust").expect("card");
    let source = pack
        .combat_block_trigger_definitions(card)
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        })
        .expect("combat schedule");
    let blocked = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(2, 1)));
    assert!(valid(
        source,
        pack.catalog(),
        std::slice::from_ref(&blocked)
    ));
    assert!(!valid(source, pack.catalog(), &[]));
}

#[test]
fn cancellable_followup_retains_its_payer() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = pack.id_for_name("Nafs Asp").expect("source");
    let source = pack
        .abilities(card)
        .into_iter()
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        })
        .expect("scheduling ability");
    let delayed = pack
        .catalog()
        .linked_ability_pair(source.id)
        .and_then(|id| pack.catalog().ability(id))
        .expect("scheduled followup");
    let captures = [TypedValue::Player(PlayerId(2))];
    assert!(valid(delayed, pack.catalog(), &captures));
    assert!(!valid(delayed, pack.catalog(), &[]));
    assert!(!valid(
        delayed,
        pack.catalog(),
        &[TypedValue::Object(ObjectReference::Live(
            ObjectId::from_parts(3, 1)
        ))]
    ));
    let mut unrelated = delayed.clone();
    unrelated.link.as_mut().unwrap().group += 1;
    assert!(!valid(&unrelated, pack.catalog(), &captures));
}

#[test]
fn registered_turn_followup_keeps_its_locked_player_and_attackers() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = pack.id_for_name("Siren's Call").unwrap();
    let source = pack
        .abilities(card)
        .into_iter()
        .find(|ability| {
            ability.kind == vizier_content_magic::AbilityKind::Spell
                && ability
                    .link
                    .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        })
        .unwrap();
    let delayed = pack
        .catalog()
        .linked_ability_pair(source.id)
        .and_then(|id| pack.catalog().ability(id))
        .unwrap();
    let player = TypedValue::Player(PlayerId(1));
    let start = TypedValue::Integer(2.into());
    let attacker = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(3, 1)));
    let captures = [player.clone(), start.clone(), attacker.clone()];
    assert!(valid(delayed, pack.catalog(), &captures[..2]));
    assert!(valid(delayed, pack.catalog(), &captures));
    for denied in [
        vec![],
        vec![player.clone()],
        vec![player.clone(), TypedValue::Integer((-1).into())],
        vec![player.clone(), attacker.clone()],
        vec![player, start, attacker.clone(), attacker],
    ] {
        assert!(!valid(delayed, pack.catalog(), &denied));
    }
    let mut no_player_program = pack.catalog().clone();
    let program = delayed.programs.resolution.unwrap();
    no_player_program.programs[usize::try_from(program.index()).unwrap()]
        .parameters
        .clear();
    assert!(!valid(delayed, &no_player_program, &captures));
}

#[test]
fn ordinary_trigger_capture_contracts_require_their_declared_shapes() {
    let pack = crate::CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/vertical-slice.jsonl"
    ))
    .unwrap();
    let card = pack.id_for_name("Soul Warden").unwrap();
    let definition = pack.zone_change_trigger_definitions(card).next().unwrap();
    let object = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(1, 1)));
    let player = TypedValue::Player(PlayerId(1));
    for (event, values) in [
        (TriggerEventKind::ZoneChange, vec![object.clone()]),
        (TriggerEventKind::SpellCast, vec![object.clone()]),
        (TriggerEventKind::StateTrigger, vec![object.clone()]),
        (TriggerEventKind::CombatBlock, vec![object]),
        (TriggerEventKind::AbilityActivated, vec![player.clone()]),
        (TriggerEventKind::LandPlayed, vec![player.clone()]),
        (TriggerEventKind::PermanentTapped, vec![player.clone()]),
        (TriggerEventKind::StepOrPhase, vec![player.clone()]),
        (
            TriggerEventKind::Damage,
            vec![player, TypedValue::Integer(2.into())],
        ),
        (TriggerEventKind::AttackersDeclared, vec![]),
        (TriggerEventKind::AttackerUnblocked, vec![]),
        (TriggerEventKind::BecomesBlocking, vec![]),
    ] {
        let mut ability = definition.clone();
        let trigger = ability.trigger.as_mut().unwrap();
        trigger.event = event;
        trigger.additional_events.clear();
        trigger.captures.clear();
        trigger.subject = TriggerSubject::Source;
        trigger.object_filter = None;
        assert!(valid(&ability, pack.catalog(), &values), "{event:?}");
        let mut excessive = values.clone();
        excessive.push(TypedValue::Integer(7.into()));
        assert!(!valid(&ability, pack.catalog(), &excessive), "{event:?}");
        ability.link = Some(vizier_content_magic::AbilityLink {
            group: 0,
            role: vizier_content_magic::AbilityLinkRole::Pair,
        });
        assert!(!valid(&ability, pack.catalog(), &values));
    }
}

#[test]
fn cockatrice_linked_combat_trigger_exports_its_captured_creature() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = pack.id_for_name("Cockatrice").expect("Cockatrice");
    let ability = pack
        .combat_block_trigger_definitions(card)
        .next()
        .expect("combat trigger");
    assert_eq!(
        ability.link.as_ref().map(|link| link.role),
        Some(vizier_content_magic::AbilityLinkRole::LinkedReference)
    );
    let blocked = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(2, 1)));
    assert!(valid(
        ability,
        pack.catalog(),
        std::slice::from_ref(&blocked)
    ));
    assert!(!valid(ability, pack.catalog(), &[]));
    assert!(!valid(ability, pack.catalog(), &[blocked.clone(), blocked]));
    let delayed = pack
        .catalog()
        .linked_ability_pair(ability.id)
        .and_then(|id| pack.catalog().ability(id))
        .expect("end-of-combat linked trigger");
    let creature = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(3, 1)));
    assert!(valid(
        delayed,
        pack.catalog(),
        std::slice::from_ref(&creature)
    ));
    assert!(!valid(delayed, pack.catalog(), &[]));
    assert!(!valid(
        delayed,
        pack.catalog(),
        &[creature.clone(), creature.clone()]
    ));
    let mut unrelated = delayed.clone();
    unrelated.link.as_mut().expect("link").group += 1;
    assert!(!valid(&unrelated, pack.catalog(), &[creature]));
}

#[test]
fn linked_combat_blocker_pair_carries_exactly_one_opposing_creature() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = pack.id_for_name("Cockatrice").expect("Cockatrice");
    let source = pack
        .combat_block_trigger_definitions(card)
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        })
        .expect("scheduled combat source");
    let mut pair = pack
        .catalog()
        .linked_ability_pair(source.id)
        .and_then(|id| pack.catalog().ability(id))
        .expect("linked pair")
        .clone();
    let trigger = pair.trigger.as_mut().expect("trigger");
    trigger.event = TriggerEventKind::BecomesBlocking;
    trigger.additional_events.clear();
    trigger.subject = TriggerSubject::CombatBlocker;
    trigger.captures.clear();
    let blocked = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(3, 1)));
    assert!(valid(&pair, pack.catalog(), std::slice::from_ref(&blocked)));
    assert!(!valid(&pair, pack.catalog(), &[]));
    assert!(!valid(&pair, pack.catalog(), &[blocked.clone(), blocked]));
    pair.link.as_mut().expect("link").group += 1;
    assert!(!valid(
        &pair,
        pack.catalog(),
        &[TypedValue::Object(ObjectReference::Live(
            ObjectId::from_parts(3, 1)
        ))]
    ));
}

#[test]
fn dragon_whelp_scheduled_end_step_trigger_exports_its_source() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = pack.id_for_name("Dragon Whelp").expect("Dragon Whelp");
    let source_ability = pack
        .abilities(card)
        .into_iter()
        .find(|ability| {
            ability.kind == vizier_content_magic::AbilityKind::Activated
                && ability
                    .link
                    .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        })
        .expect("linked pump ability");
    let delayed = pack
        .catalog()
        .linked_ability_pair(source_ability.id)
        .and_then(|id| pack.catalog().ability(id))
        .expect("scheduled end-step trigger");
    let source = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(3, 1)));
    assert!(valid(
        delayed,
        pack.catalog(),
        std::slice::from_ref(&source)
    ));
    assert!(!valid(delayed, pack.catalog(), &[]));
    assert!(!valid(
        delayed,
        pack.catalog(),
        &[source.clone(), source.clone()]
    ));
    let mut unrelated = delayed.clone();
    unrelated.link.as_mut().expect("link").group += 1;
    assert!(!valid(&unrelated, pack.catalog(), &[source]));
}

#[test]
fn turn_start_capture_contract_retains_nonnegative_historical_counts() {
    let pack = crate::CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/vertical-slice.jsonl"
    ))
    .unwrap();
    let card = pack.id_for_name("Soul Warden").unwrap();
    let mut ability = pack
        .zone_change_trigger_definitions(card)
        .next()
        .unwrap()
        .clone();
    let trigger = ability.trigger.as_mut().unwrap();
    trigger.event = TriggerEventKind::StepOrPhase;
    trigger.additional_events.clear();
    trigger.captures =
        vec![vizier_content_magic::TriggerCapture::ActivePlayerUntappedLandsAtTurnStart];
    for count in [0, 7, 40] {
        assert!(valid(
            &ability,
            pack.catalog(),
            &[
                TypedValue::Player(PlayerId(2)),
                TypedValue::Integer(count.into())
            ]
        ));
    }
    for values in [
        vec![],
        vec![TypedValue::Player(PlayerId(2))],
        vec![TypedValue::Integer(4.into())],
        vec![
            TypedValue::Player(PlayerId(2)),
            TypedValue::Integer((-1).into()),
        ],
    ] {
        assert!(!valid(&ability, pack.catalog(), &values));
    }
    assert_attached_step_trigger_capture_requires_the_attached_object();
}

fn assert_attached_step_trigger_capture_requires_the_attached_object() {
    let pack = crate::CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/sets/DRK-playtest.vzc"
    )))
    .unwrap();
    let card = pack.id_for_name("Erosion").unwrap();
    let ability = pack
        .abilities(card)
        .into_iter()
        .find(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == TriggerEventKind::StepOrPhase
                    && trigger.subject == TriggerSubject::AttachedObject
            })
        })
        .unwrap();
    let player = TypedValue::Player(PlayerId(2));
    let attached = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(3, 1)));
    assert!(valid(
        ability,
        pack.catalog(),
        &[player.clone(), attached.clone()]
    ));
    assert!(!valid(
        ability,
        pack.catalog(),
        std::slice::from_ref(&player)
    ));
    assert!(!valid(
        ability,
        pack.catalog(),
        &[player, attached, TypedValue::Integer(1.into())]
    ));
}

#[test]
fn next_spell_capture_requires_its_exact_linked_producer_and_payload() {
    let pack = crate::CardPack::from_json_lines(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001281","name":"Next Spell Witness","layout":"normal","mana_cost":"{3}{R}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant artifact or land\nEnchanted permanent has \"{T}: Target player adds two mana of any one color. The next spell they cast this turn has cascade.\""}"#,
    ).unwrap();
    let producer = pack
        .catalog()
        .abilities
        .iter()
        .find(|ability| ability.kind == vizier_content_magic::AbilityKind::Activated)
        .unwrap();
    let payload = pack
        .catalog()
        .linked_ability_with_role(producer.id, vizier_content_magic::GRANTED_SPELL_LINK_ROLE)
        .and_then(|id| pack.catalog().ability(id))
        .unwrap();
    // The spell that became cast is the only capture of its cascade.
    let spell = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(1, 1)));
    let captured = [spell];
    assert!(valid(payload, pack.catalog(), &captured));
    for values in [Vec::new(), vec![TypedValue::Player(PlayerId(1))]] {
        assert!(!valid(payload, pack.catalog(), &values));
    }
    let mut wrong_link = payload.clone();
    wrong_link.link.as_mut().unwrap().group += 1;
    assert!(!valid(&wrong_link, pack.catalog(), &captured));
    let mut changed = pack.catalog().clone();
    let program = producer.programs.resolution.unwrap();
    changed.programs[usize::try_from(program.index()).unwrap()]
        .operations
        .retain(|operation| !matches!(operation, vizier_rules::Operation::ChangeSpell { .. }));
    assert!(
        !valid(payload, &changed, &captured),
        "the producer no longer grants the trigger"
    );
}
