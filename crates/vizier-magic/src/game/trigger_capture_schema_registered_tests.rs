use super::*;

fn fixture() -> crate::CardPack {
    crate::game::test_support::supported_playtest_pack()
}

fn followup<'a>(
    pack: &'a crate::CardPack,
    name: &str,
    event: TriggerEventKind,
) -> &'a AbilityDefinition {
    let owner = pack.abilities(pack.id_for_name(name).unwrap())[0].owner;
    pack.catalog()
        .abilities
        .iter()
        .find(|ability| {
            ability.owner == owner
                && ability.kind == vizier_content_magic::AbilityKind::Triggered
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.event == event)
        })
        .unwrap_or_else(|| panic!("{name} followup"))
}

fn object(index: u32) -> TypedValue {
    TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(index, 1)))
}

#[test]
fn observation_and_destruction_require_two_distinct_combatants() {
    let pack = fixture();
    let catalog = pack.catalog();
    let observer = followup(&pack, "Infinite Authority", TriggerEventKind::CombatBlock);
    let payload = catalog
        .ability(catalog.linked_ability_pair(observer.id).unwrap())
        .unwrap();
    assert!(valid(observer, catalog, &[object(1), object(2)]));
    assert!(valid(payload, catalog, &[object(1), object(2)]));
    for invalid in [
        vec![object(1)],
        vec![object(1), object(1)],
        vec![object(1), TypedValue::Player(PlayerId(1))],
    ] {
        assert!(!valid(observer, catalog, &invalid));
        assert!(!valid(payload, catalog, &invalid));
    }
}

#[test]
fn registered_payloads_preserve_native_slots_and_reject_foreign_producers() {
    let pack = fixture();
    let rows = [
        (
            "Cyclopean Tomb",
            TriggerEventKind::ZoneChange,
            vec![TypedValue::Integer(35.into()), object(1)],
        ),
        (
            "Delif's Cone",
            TriggerEventKind::AttackerUnblocked,
            vec![object(1), object(1)],
        ),
        (
            "Delif's Cube",
            TriggerEventKind::AttackerUnblocked,
            vec![object(1), object(1)],
        ),
        (
            "Gaze of Pain",
            TriggerEventKind::AttackerUnblocked,
            vec![object(1)],
        ),
        ("Battle Cry", TriggerEventKind::BecomesBlocking, vec![]),
        ("Rainbow Vale", TriggerEventKind::StepOrPhase, vec![]),
        ("Gravebind", TriggerEventKind::StepOrPhase, vec![]),
        (
            "Sacred Boon",
            TriggerEventKind::StepOrPhase,
            vec![object(1), TypedValue::Integer(3.into())],
        ),
        (
            "Winter's Chill",
            TriggerEventKind::StepOrPhase,
            vec![object(1)],
        ),
        (
            "Infinite Authority",
            TriggerEventKind::StepOrPhase,
            vec![object(1)],
        ),
    ];
    for (name, event, values) in rows {
        let ability = followup(&pack, name, event);
        assert!(
            registered::valid(ability, pack.catalog(), &values),
            "{name}"
        );
        assert!(valid(ability, pack.catalog(), &values), "{name}");
        let mut extra = values.clone();
        extra.push(TypedValue::Integer(1.into()));
        assert!(
            !registered::valid(ability, pack.catalog(), &extra),
            "{name} extra"
        );
        if !values.is_empty() {
            assert!(
                !registered::valid(ability, pack.catalog(), &values[..values.len() - 1]),
                "{name} missing"
            );
            let mut wrong_type = values.clone();
            wrong_type[0] = TypedValue::Bool(true);
            assert!(
                !registered::valid(ability, pack.catalog(), &wrong_type),
                "{name} type"
            );
        }
        let source = if ability.link.is_some() {
            pack.catalog()
                .linked_ability_with_role(
                    ability.id,
                    if name == "Infinite Authority" {
                        AbilityLinkRole::Pair
                    } else {
                        AbilityLinkRole::LinkedReference
                    },
                )
                .and_then(|id| pack.catalog().ability(id))
                .unwrap()
        } else {
            ability
        };
        let index = usize::try_from(source.programs.resolution.unwrap().index()).unwrap();
        let mut unknown = pack.catalog().clone();
        unknown.programs[index].operations.insert(
            0,
            vizier_rules::Operation::Query {
                out: vizier_rules::Register::new(999, vizier_rules::ValueType::Int),
                kind: vizier_rules::QueryKind::ObjectPower,
                inputs: vec![vizier_rules::Register::new(
                    998,
                    vizier_rules::ValueType::Object,
                )],
            },
        );
        // A schedule that keeps nothing discloses nothing, so the other
        // instructions of its producer need no proof.
        let keeps_nothing = matches!(name, "Rainbow Vale" | "Gravebind");
        assert_eq!(
            registered::valid(ability, &unknown, &values),
            keeps_nothing,
            "{name} query"
        );
        if keeps_nothing {
            let operations = &mut unknown.programs[index].operations;
            let query = operations.remove(0);
            operations.insert(operations.len() - 1, query);
            // The draw of Gravebind binds only its player, so its producer
            // is not read. An instruction after the schedule of Rainbow Vale
            // makes it one that this admission does not know.
            assert_eq!(
                registered::valid(ability, &unknown, &values),
                name == "Gravebind",
                "{name} query after the schedule"
            );
        }
        if ability.link.is_some() {
            let mut foreign = ability.clone();
            foreign.link.as_mut().unwrap().group += 1;
            assert!(
                !registered::valid(&foreign, pack.catalog(), &values),
                "{name} group"
            );
            let mut catalog = pack.catalog().clone();
            catalog.abilities[usize::try_from(source.id.index()).unwrap()].owner =
                pack.abilities(pack.id_for_name("Time Elemental").unwrap())[0].owner;
            assert!(
                !registered::valid(ability, &catalog, &values),
                "{name} owner"
            );
        }
    }
}

#[test]
fn registered_cleanup_and_counter_riders_validate_their_typed_scalar_bounds() {
    let pack = fixture();
    let cleanup = followup(&pack, "Cyclopean Tomb", TriggerEventKind::ZoneChange);
    let tag = TypedValue::Integer(35.into());
    assert!(registered::valid(
        cleanup,
        pack.catalog(),
        &[tag.clone(), TypedValue::Integer(0.into())]
    ));
    assert!(!registered::valid(
        cleanup,
        pack.catalog(),
        &[tag.clone(), TypedValue::Integer(1.into())]
    ));
    for denied in [
        vec![TypedValue::Integer(31.into()), object(1)],
        vec![tag.clone()],
        vec![tag.clone(), object(1), object(1)],
        vec![tag, TypedValue::Player(PlayerId(1))],
    ] {
        assert!(!registered::valid(cleanup, pack.catalog(), &denied));
    }
    let boon = followup(&pack, "Sacred Boon", TriggerEventKind::StepOrPhase);
    for amount in [-1, 4, i64::MAX] {
        assert!(!registered::valid(
            boon,
            pack.catalog(),
            &[object(1), TypedValue::Integer(amount.into())]
        ));
    }
    for amount in [0, 1, 2, 3] {
        assert!(registered::valid(
            boon,
            pack.catalog(),
            &[object(1), TypedValue::Integer(amount.into())]
        ));
    }
    let cone = followup(&pack, "Delif's Cone", TriggerEventKind::AttackerUnblocked);
    assert!(!registered::valid(
        cone,
        pack.catalog(),
        &[object(1), object(2)]
    ));
    let departed = TypedValue::Object(ObjectReference::LastKnown(
        crate::state::LastKnownId::from_index(1),
    ));
    // The regeneration restriction has already used its target. The
    // upkeep draw has no object input, live or last known.
    let draw = followup(&pack, "Gravebind", TriggerEventKind::StepOrPhase);
    for unrelated in [object(1), departed.clone()] {
        assert!(!registered::valid(
            draw,
            pack.catalog(),
            std::slice::from_ref(&unrelated)
        ));
        assert!(!valid(draw, pack.catalog(), &[unrelated]));
    }
    for name in ["Winter's Chill", "Infinite Authority"] {
        let ability = followup(&pack, name, TriggerEventKind::StepOrPhase);
        assert!(
            registered::valid(ability, pack.catalog(), std::slice::from_ref(&departed)),
            "{name}"
        );
    }
}

#[test]
fn a_delayed_draw_does_not_retain_the_target_of_an_earlier_instruction() {
    let pack = crate::CardPack::from_json_lines(
        r#"{"oracle_id":"e98429a7-a83f-4b69-afad-9eb68b09e38e","name":"Panic","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Cast this spell only during combat before blockers are declared.\nTarget creature can't block this turn.\nDraw a card at the beginning of the next turn's upkeep."}"#
    ).unwrap();
    let draw = followup(&pack, "Panic", TriggerEventKind::StepOrPhase);
    let catalog = pack.catalog();
    assert!(registered::valid(draw, catalog, &[]));
    assert!(valid(draw, catalog, &[]));
    let departed = TypedValue::Object(ObjectReference::LastKnown(
        crate::state::LastKnownId::from_index(1),
    ));
    for extra in [object(1), departed, TypedValue::Integer(1.into())] {
        assert!(!registered::valid(draw, catalog, &[extra]));
    }
}
