//! Linked source observations retain the ordinary native observer's inputs.
use super::*;

fn pack() -> crate::CardPack {
    let names = [
        "Mijae Djinn",
        "Ydwen Efreet",
        "Goblin Flotilla",
        "Krovikan Vampire",
        "Seraph",
        "Time Elemental",
    ];
    let fixture = include_str!("../../../../fixtures/cards/supported-playtest.jsonl");
    let cards = fixture
        .lines()
        .filter(|line| {
            names
                .iter()
                .any(|name| line.contains(&format!("\"name\":\"{name}\"")))
        })
        .collect::<Vec<_>>();
    assert_eq!(cards.len(), names.len());
    crate::CardPack::from_json_lines(&cards.join("\n")).expect("linked observer pack")
}

fn source<'a>(pack: &'a crate::CardPack, name: &str) -> &'a AbilityDefinition {
    pack.abilities(pack.id_for_name(name).unwrap())
        .into_iter()
        .find(|ability| {
            ability.kind == vizier_content_magic::AbilityKind::Triggered
                && ability
                    .link
                    .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        })
        .unwrap_or_else(|| panic!("linked observer source for {name}"))
}

#[test]
fn linked_observer_sources_keep_the_native_event_payload() {
    let pack = pack();
    let object = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(1, 1)));
    let player = TypedValue::Player(PlayerId(1));
    for name in [
        "Mijae Djinn",
        "Ydwen Efreet",
        "Goblin Flotilla",
        "Krovikan Vampire",
        "Seraph",
    ] {
        let ability = source(&pack, name);
        let values = match name {
            "Goblin Flotilla" => vec![player.clone()],
            "Seraph" => vec![object.clone()],
            _ => vec![],
        };
        assert!(printed_link_member(ability, pack.catalog()), "{name}");
        assert!(valid(ability, pack.catalog(), &values), "{name}");
        let mut extra = values.clone();
        extra.push(TypedValue::Integer(1.into()));
        assert!(!valid(ability, pack.catalog(), &extra), "{name}");
        assert!(!valid(
            ability,
            pack.catalog(),
            &[TypedValue::Integer(1.into())]
        ));
        if values.is_empty() {
            assert!(!valid(
                ability,
                pack.catalog(),
                std::slice::from_ref(&object)
            ));
            assert!(!valid(
                ability,
                pack.catalog(),
                std::slice::from_ref(&player)
            ));
        } else {
            assert!(!valid(ability, pack.catalog(), &[]));
            let wrong = if values[0] == player {
                &object
            } else {
                &player
            };
            assert!(!valid(ability, pack.catalog(), std::slice::from_ref(wrong)));
            assert!(!valid(
                ability,
                pack.catalog(),
                &[values[0].clone(), values[0].clone()]
            ));
        }
        if matches!(values.first(), Some(TypedValue::Object(_))) {
            assert!(valid(
                ability,
                pack.catalog(),
                &[TypedValue::Object(ObjectReference::LastKnown(
                    crate::state::LastKnownId::from_index(1)
                ))]
            ));
        }
    }
}

#[test]
fn linked_observers_require_their_own_pinned_pair() {
    let pack = pack();
    let ability = source(&pack, "Mijae Djinn");
    let foreign_owner = pack.abilities(pack.id_for_name("Time Elemental").unwrap())[0].owner;
    let mut malformed = ability.clone();
    malformed.owner = foreign_owner;
    assert!(!printed_link_member(&malformed, pack.catalog()));
    malformed = ability.clone();
    malformed.link.as_mut().unwrap().group += 1;
    assert!(!printed_link_member(&malformed, pack.catalog()));
    malformed = ability.clone();
    malformed.link.as_mut().unwrap().role = AbilityLinkRole::Pair;
    assert!(!printed_link_member(&malformed, pack.catalog()));
    malformed = ability.clone();
    malformed.programs.resolution = None;
    assert!(!printed_link_member(&malformed, pack.catalog()));
    let pair = pack.catalog().linked_ability_pair(ability.id).unwrap();
    let index = usize::try_from(pair.index()).unwrap();
    let mut unresolved = pack.catalog().clone();
    unresolved.abilities[index].programs.resolution = None;
    assert!(!printed_link_member(ability, &unresolved));
    let mut foreign = pack.catalog().clone();
    foreign.abilities[index].owner = foreign_owner;
    assert!(!printed_link_member(ability, &foreign));
    let mut wrong_group = pack.catalog().clone();
    wrong_group.abilities[index].link.as_mut().unwrap().group += 1;
    assert!(!printed_link_member(ability, &wrong_group));
}

fn delayed<'a>(pack: &'a crate::CardPack, name: &str) -> &'a AbilityDefinition {
    let owner = source(pack, name).owner;
    pack.catalog()
        .abilities
        .iter()
        .find(|ability| {
            ability.owner == owner
                && ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.subject == TriggerSubject::Source
                        && matches!(
                            trigger.event,
                            TriggerEventKind::BecomesBlocking | TriggerEventKind::ControllerChanged
                        )
                })
                && ability.link.is_some_and(|link| {
                    matches!(
                        link.role,
                        AbilityLinkRole::Pair | vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE
                    )
                })
        })
        .unwrap_or_else(|| panic!("delayed source observer for {name}"))
}

#[test]
fn delayed_source_observers_keep_only_the_native_payload() {
    let pack = pack();
    for name in ["Goblin Flotilla", "Krovikan Vampire", "Seraph"] {
        let ability = delayed(&pack, name);
        let values = vec![TypedValue::Object(ObjectReference::LastKnown(
            crate::state::LastKnownId::from_index(1),
        ))];
        assert!(
            delayed_observer::valid(ability, pack.catalog(), &values),
            "{name}"
        );
        assert!(valid(ability, pack.catalog(), &values), "{name}");
        if !values.is_empty() {
            assert!(valid(
                ability,
                pack.catalog(),
                &[TypedValue::Object(ObjectReference::Live(
                    ObjectId::from_parts(1, 1)
                ))]
            ));
            assert!(!valid(ability, pack.catalog(), &[]));
        }
        let mut extra = values.clone();
        extra.push(TypedValue::Object(ObjectReference::Live(
            ObjectId::from_parts(1, 1),
        )));
        assert_eq!(
            valid(ability, pack.catalog(), &extra),
            name == "Krovikan Vampire",
            "{name}"
        );
        if let Some(first) = extra.first().cloned() {
            extra.push(first);
            assert!(!valid(ability, pack.catalog(), &extra), "{name}");
        }
        assert!(!valid(
            ability,
            pack.catalog(),
            &[TypedValue::Integer(1.into())]
        ));
        assert!(!valid(
            ability,
            pack.catalog(),
            &[TypedValue::Player(PlayerId(1))]
        ));
    }
}

#[test]
fn delayed_source_observers_require_a_capture_free_pinned_factory() {
    use vizier_rules::{Operation, Register, ValueType};
    let pack = pack();
    for name in ["Goblin Flotilla", "Krovikan Vampire", "Seraph"] {
        let ability = delayed(&pack, name);
        let values = vec![TypedValue::Object(ObjectReference::LastKnown(
            crate::state::LastKnownId::from_index(1),
        ))];
        let role = if ability.link.unwrap().role == AbilityLinkRole::Pair {
            AbilityLinkRole::LinkedReference
        } else {
            AbilityLinkRole::Pair
        };
        let caller = pack
            .catalog()
            .ability(
                pack.catalog()
                    .linked_ability_with_role(ability.id, role)
                    .unwrap(),
            )
            .unwrap();
        let index = usize::try_from(caller.programs.resolution.unwrap().index()).unwrap();
        let mut written = pack.catalog().clone();
        let object = written.programs[index].parameters[0];
        written.programs[index].operations.insert(
            0,
            Operation::Capture {
                capture_tag: 0,
                value: object,
            },
        );
        assert!(
            !delayed_observer::valid(ability, &written, &values),
            "{name}"
        );
        let mut unknown_query = pack.catalog().clone();
        unknown_query.programs[index].operations.insert(
            0,
            Operation::Query {
                out: Register::new(999, ValueType::Int),
                kind: vizier_rules::QueryKind::TargetPower,
                inputs: vec![object],
            },
        );
        assert!(!delayed_observer::valid(ability, &unknown_query, &values));
        let mut shadowed = pack.catalog().clone();
        if let Some(Operation::AsTarget { out, .. }) = shadowed.programs[index]
            .operations
            .iter_mut()
            .find(|op| matches!(op, Operation::AsTarget { .. }))
        {
            out.index = object.index;
        } else {
            shadowed.programs[index]
                .operations
                .insert(0, Operation::Return);
        }
        assert!(!delayed_observer::valid(ability, &shadowed, &values));
        let mut unbound = pack.catalog().clone();
        unbound.abilities[usize::try_from(caller.id.index()).unwrap()]
            .programs
            .resolution = None;
        assert!(!delayed_observer::valid(ability, &unbound, &values));
        let mut foreign = ability.clone();
        foreign.owner = pack.abilities(pack.id_for_name("Time Elemental").unwrap())[0].owner;
        assert!(!delayed_observer::valid(&foreign, pack.catalog(), &values));
        let mut wrong_group = ability.clone();
        wrong_group.link.as_mut().unwrap().group += 1;
        assert!(!delayed_observer::valid(
            &wrong_group,
            pack.catalog(),
            &values
        ));
        let mut wrong_role = ability.clone();
        wrong_role.link.as_mut().unwrap().role = AbilityLinkRole::Custom(999);
        assert!(!delayed_observer::valid(
            &wrong_role,
            pack.catalog(),
            &values
        ));
    }
}

#[test]
fn delayed_combat_pair_rejects_wrong_payload_and_subscription_duration() {
    use vizier_rules::{DurationKind, Operation};
    let pack = pack();
    let ability = delayed(&pack, "Goblin Flotilla");
    let values = [TypedValue::Object(ObjectReference::Live(
        ObjectId::from_parts(1, 1),
    ))];
    assert!(valid(ability, pack.catalog(), &values));
    assert!(!valid(ability, pack.catalog(), &[]));
    let mut wrong_payload = pack.catalog().clone();
    let index = usize::try_from(ability.programs.resolution.unwrap().index()).unwrap();
    if let Operation::ConstDuration { value, .. } = &mut wrong_payload.programs[index].operations[4]
    {
        *value = DurationKind::UntilEndOfCombat;
    } else {
        panic!("keyword duration");
    }
    assert!(!delayed_observer::valid(ability, &wrong_payload, &values));
    assert!(vizier_content_magic::catalog_ability_shapes(&wrong_payload).is_err());
    let caller = pack
        .catalog()
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .unwrap();
    let caller = pack.catalog().ability(caller).unwrap();
    let index = usize::try_from(caller.programs.resolution.unwrap().index()).unwrap();
    let mut wrong_lifetime = pack.catalog().clone();
    if let Operation::ConstDuration { value, .. } =
        &mut wrong_lifetime.programs[index].operations[0]
    {
        *value = DurationKind::UntilEndOfTurn;
    } else {
        panic!("subscription duration");
    }
    assert!(!delayed_observer::valid(ability, &wrong_lifetime, &values));
    assert!(vizier_content_magic::catalog_ability_shapes(&wrong_lifetime).is_err());
}
