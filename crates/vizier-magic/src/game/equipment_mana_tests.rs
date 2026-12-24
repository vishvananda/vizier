use super::mana::{ManaSpendKind, ManaSpendPermissions, SpendTraits, UnlimitedMana, spend_mana};
use crate::state::{
    ManaExpiry, ManaKind, ManaRequirement, ManaRestrictionId, ManaUnit, ObjectReference,
};
use vizier_content_magic::{
    CardTypeId, ManaPayments, ManaSpendAtom, ManaSpendQuality,
    ManaSpendRestrictionDefinition as Restriction, ManaSpendSubjectFact, ManaSpendTerm, SubtypeId,
};
use vizier_core::{EventSeq, ObjectId};

/// "Cast an Equipment spell or activate an equip ability".
fn equipment_restriction(equipment: SubtypeId) -> [Restriction; 2] {
    let term = |group, payments, atom| {
        Restriction::Term(ManaSpendTerm {
            group,
            payments,
            negated: false,
            atom,
        })
    };
    [
        term(
            0,
            ManaPayments::CAST,
            ManaSpendAtom::Quality(ManaSpendQuality::Subtype(equipment)),
        ),
        term(
            1,
            ManaPayments::ACTIVATE,
            ManaSpendAtom::Subject(ManaSpendSubjectFact::Equip),
        ),
    ]
}

fn equipment_spell(equipment: SubtypeId) -> SpendTraits {
    let mut traits = SpendTraits::from(vec![CardTypeId::from_index(1)]);
    traits.subtypes = vec![equipment].into();
    traits
}

fn equip_ability(equip: bool) -> SpendTraits {
    let mut traits = SpendTraits::from(vec![CardTypeId::from_index(1)]);
    traits.subject.set(ManaSpendSubjectFact::Equip, equip);
    traits
}

fn ids(definitions: &[Restriction]) -> Vec<ManaRestrictionId> {
    definitions
        .iter()
        .map(|definition| {
            let id = ManaRestrictionId::from_definition(*definition).unwrap();
            assert_eq!(id.definition(), Some(*definition));
            id
        })
        .collect()
}

pub(crate) fn equipment_mana_permits_only_equipment_spells_or_equip_abilities() {
    let source = ObjectId::from_parts(1, 1);
    let artifact = CardTypeId::from_index(1);
    let equipment = SubtypeId::from_index(7);
    // Retired ID ranges decode to nothing.
    for retired in [0xc000_0000, 0xc000_0001, 0xc000_0004, 0xc000_0006] {
        assert_eq!(ManaRestrictionId(retired).definition(), None);
    }
    let unit = ManaUnit {
        kind: ManaKind::Red,
        snow: false,
        amount: 1.into(),
        source: ObjectReference::Live(source),
        produced_by: EventSeq(1),
        restrictions: ids(&equipment_restriction(equipment)),
        riders: vec![],
        cast_only: None,
        expires: ManaExpiry::Step,
    };
    for (kind, allowed) in [
        (
            ManaSpendKind::EquipmentSpellWithObject(equipment_spell(equipment), source),
            true,
        ),
        (ManaSpendKind::EquipAbility(equip_ability(true)), true),
        (ManaSpendKind::ActivatedAbility(equip_ability(false)), false),
        (
            ManaSpendKind::SpellWithObject(vec![artifact].into(), source),
            false,
        ),
        (ManaSpendKind::Spell(vec![artifact].into()), false),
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
}

#[test]
fn partial_equipment_mana_keeps_restrictions_after_source_departure() {
    partial_restricted_mana_after_departure(equipment_restriction);
}

#[test]
fn partial_nongeneric_mana_keeps_restrictions_after_source_departure() {
    partial_restricted_mana_after_departure(|_| [Restriction::NotForGenericCosts]);
}

#[test]
fn partial_cast_only_mana_keeps_restrictions_after_source_departure() {
    partial_restricted_mana_after_departure(|_| [Restriction::cast_any()]);
}

#[test]
fn partial_activation_only_mana_keeps_restrictions_after_source_departure() {
    partial_restricted_mana_after_departure(|_| [Restriction::activate_any()]);
}

fn partial_restricted_mana_after_departure<const N: usize>(
    definitions: impl Fn(SubtypeId) -> [Restriction; N],
) {
    use crate::game::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone};
    use crate::state::{MagicEventKind, ObjectRole, RulesSource, ZoneKind};
    use vizier_core::{MatchId, PlayerId};
    const SUBJECT: &str = "00000000-0000-4000-8000-00000000ee01";
    let card = serde_json::json!({
        "oracle_id": SUBJECT, "name": "Generic Mana Source", "layout": "normal",
        "type_line": "Artifact — Equipment", "oracle_text": "Equip {1}",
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
    let equipment = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for("Equipment")
        .expect("Equipment");
    let definitions = definitions(equipment);
    let definitions = definitions.as_slice();
    let restrictions = ids(definitions);
    let casts_only = definitions == [Restriction::cast_any()];
    let activates_only = definitions == [Restriction::activate_any()];
    let unit = ManaUnit {
        kind: ManaKind::Red,
        snow: false,
        amount: 3.into(),
        source: ObjectReference::Live(source),
        produced_by: EventSeq(1),
        restrictions: restrictions.clone(),
        riders: vec![],
        cast_only: None,
        expires: ManaExpiry::Never,
    };
    let allowed_requirement = if definitions == [Restriction::NotForGenericCosts] {
        ManaRequirement::Colored(crate::state::Color::Red, 1.into())
    } else {
        ManaRequirement::Generic(1.into())
    };
    let first = spend_mana(
        &[unit],
        std::slice::from_ref(&allowed_requirement),
        &if activates_only {
            ManaSpendKind::ActivatedAbility(vec![].into())
        } else {
            ManaSpendKind::EquipmentSpellWithObject(equipment_spell(equipment), source)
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
    assert_eq!(remaining[0].restrictions, restrictions);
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
        &if casts_only {
            ManaSpendKind::Spell(vec![].into())
        } else {
            ManaSpendKind::EquipAbility(equip_ability(true))
        },
        &ManaSpendPermissions::default(),
        UnlimitedMana::default(),
    )
    .unwrap();
    assert_eq!(second.remaining[0].amount, 1.into());
    assert_eq!(second.remaining[0].restrictions, restrictions);
    assert!(
        spend_mana(
            &second.remaining,
            &[ManaRequirement::Generic(1.into())],
            &if activates_only {
                ManaSpendKind::Spell(vec![].into())
            } else {
                ManaSpendKind::ActivatedAbility(vec![].into())
            },
            &ManaSpendPermissions::default(),
            UnlimitedMana::default()
        )
        .is_none()
    );
}
