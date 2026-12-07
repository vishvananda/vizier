use super::mana::{ManaSpendKind, ManaSpendPermissions, UnlimitedMana, spend_mana};
use crate::state::{
    ManaExpiry, ManaKind, ManaRequirement, ManaRestrictionId, ManaUnit, ObjectReference,
};
use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
use vizier_core::{EventSeq, ObjectId};

pub(crate) fn equipment_mana_permits_only_equipment_spells_or_equip_abilities() {
    let source = ObjectId::from_parts(1, 1);
    let artifact = vizier_content_magic::CardTypeId::from_index(1);
    let definition = Restriction::CastEquipmentOrActivateEquip;
    let restriction = ManaRestrictionId::from_definition(definition).unwrap();
    assert_eq!(restriction.definition(), Some(definition));
    assert_eq!(restriction.card_type(), None);
    assert_eq!(ManaRestrictionId(0xc000_0005).definition(), None);
    let activation_only = vizier_content_magic::ManaSpendRestrictionDefinition::ActivateAbility;
    assert_eq!(
        ManaRestrictionId::from_definition(activation_only)
            .unwrap()
            .definition(),
        Some(activation_only)
    );
    let mut unit = ManaUnit {
        kind: ManaKind::Red,
        snow: false,
        amount: 1.into(),
        source: ObjectReference::Live(source),
        produced_by: EventSeq(1),
        restrictions: vec![restriction],
        riders: vec![],
        cast_only: None,
        expires: ManaExpiry::Step,
    };
    for (kind, allowed) in [
        (
            ManaSpendKind::EquipmentSpellWithObject(vec![artifact], source),
            true,
        ),
        (ManaSpendKind::EquipAbility(vec![artifact]), true),
        (ManaSpendKind::ActivatedAbility(vec![artifact]), false),
        (
            ManaSpendKind::SpellWithObject(vec![artifact], source),
            false,
        ),
        (ManaSpendKind::Spell(vec![artifact]), false),
        (ManaSpendKind::CumulativeUpkeep, false),
        (ManaSpendKind::Other, false),
    ] {
        assert_eq!(
            spend_mana(
                std::slice::from_ref(&unit),
                &[ManaRequirement::Generic(1.into())],
                &kind,
                &ManaSpendPermissions::default(),
                UnlimitedMana::default()
            )
            .is_some(),
            allowed,
            "{kind:?}"
        );
    }
    // Multiple restrictions still intersect: equipment permission cannot bypass cast-only.
    unit.restrictions.push(
        ManaRestrictionId::from_definition(Restriction::CastSpellWithCardType(artifact)).unwrap(),
    );
    for (kind, allowed) in [
        (
            ManaSpendKind::EquipmentSpellWithObject(vec![artifact], source),
            true,
        ),
        (ManaSpendKind::EquipAbility(vec![artifact]), false),
    ] {
        assert_eq!(
            spend_mana(
                std::slice::from_ref(&unit),
                &[ManaRequirement::Generic(1.into())],
                &kind,
                &ManaSpendPermissions::default(),
                UnlimitedMana::default()
            )
            .is_some(),
            allowed
        );
    }
}

#[test]
fn partial_equipment_mana_keeps_restrictions_after_source_departure() {
    partial_restricted_mana_after_departure(Restriction::CastEquipmentOrActivateEquip);
}

#[test]
fn partial_nongeneric_mana_keeps_restrictions_after_source_departure() {
    partial_restricted_mana_after_departure(Restriction::NotForGenericCosts);
}

#[test]
fn partial_cast_only_mana_keeps_restrictions_after_source_departure() {
    partial_restricted_mana_after_departure(Restriction::CastAnySpell);
}

#[test]
fn partial_activation_only_mana_keeps_restrictions_after_source_departure() {
    partial_restricted_mana_after_departure(Restriction::ActivateAbility);
}

fn partial_restricted_mana_after_departure(definition: Restriction) {
    use crate::game::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone};
    use crate::state::{MagicEventKind, ObjectRole, RulesSource, ZoneKind};
    use vizier_core::{MatchId, PlayerId};
    const SUBJECT: &str = "00000000-0000-4000-8000-00000000ee01";
    let card = serde_json::json!({
        "oracle_id": SUBJECT, "name": "Generic Mana Source", "layout": "normal",
        "type_line": "Creature", "power": "1", "toughness": "1", "oracle_text": "",
    })
    .to_string();
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"equip-mana-test1"),
        &card,
        &[SUBJECT; 12],
        &[SUBJECT; 12],
        2,
    );
    let a = PlayerId(1);
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)))[0];
    let role = crate::game::actions::permanent(a, engine.state.next_timestamp, false);
    move_to_zone(&mut engine, source, ZoneKind::Battlefield, None, role, 2);
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let restriction = ManaRestrictionId::from_definition(definition).unwrap();
    let unit = ManaUnit {
        kind: ManaKind::Red,
        snow: false,
        amount: 3.into(),
        source: ObjectReference::Live(source),
        produced_by: EventSeq(1),
        restrictions: vec![restriction],
        riders: vec![],
        cast_only: None,
        expires: ManaExpiry::Never,
    };
    let allowed_requirement = if definition == Restriction::NotForGenericCosts {
        ManaRequirement::Colored(crate::state::Color::Red, 1.into())
    } else {
        ManaRequirement::Generic(1.into())
    };
    let first = spend_mana(
        &[unit],
        std::slice::from_ref(&allowed_requirement),
        &if definition == Restriction::ActivateAbility {
            ManaSpendKind::ActivatedAbility(vec![])
        } else {
            ManaSpendKind::EquipmentSpellWithObject(vec![], source)
        },
        &ManaSpendPermissions::default(),
        UnlimitedMana::default(),
    )
    .unwrap();
    assert_eq!(first.remaining.len(), 1);
    assert_eq!(first.remaining[0].amount, 2.into());
    let mut driver = Driver {
        next_command: 10,
        restored: Vec::new(),
    };
    let before = engine.player(a).unwrap().mana.clone();
    let result = engine.commit(
        driver.meta(&engine, a),
        RulesSource::Rule(crate::state::RuleTag(106_006)),
        vec![MagicEventKind::ManaChanged {
            game: engine.state.root_game,
            player: a,
            before,
            after: first.remaining,
        }],
    );
    assert!(
        matches!(result, crate::MagicOutcome::Committed(_)),
        "{result:?}"
    );
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Hand,
        Some(a),
        ObjectRole::ZoneCard,
        20,
    );
    driver.checkpoint(&engine);
    let remaining = &engine.player(a).unwrap().mana;
    assert_eq!(remaining[0].restrictions, [restriction]);
    assert!(matches!(remaining[0].source, ObjectReference::LastKnown(_)));
    assert!(
        spend_mana(
            remaining,
            &[ManaRequirement::Generic(1.into())],
            &ManaSpendKind::Other,
            &ManaSpendPermissions::default(),
            UnlimitedMana::default()
        )
        .is_none()
    );
    let second = spend_mana(
        remaining,
        &[allowed_requirement],
        &if definition == Restriction::CastAnySpell {
            ManaSpendKind::Spell(vec![])
        } else {
            ManaSpendKind::EquipAbility(vec![])
        },
        &ManaSpendPermissions::default(),
        UnlimitedMana::default(),
    )
    .unwrap();
    assert_eq!(second.remaining[0].amount, 1.into());
    assert_eq!(second.remaining[0].restrictions, [restriction]);
    assert!(
        spend_mana(
            &second.remaining,
            &[ManaRequirement::Generic(1.into())],
            &if definition == Restriction::ActivateAbility {
                ManaSpendKind::Spell(vec![])
            } else {
                ManaSpendKind::ActivatedAbility(vec![])
            },
            &ManaSpendPermissions::default(),
            UnlimitedMana::default()
        )
        .is_none()
    );
}
