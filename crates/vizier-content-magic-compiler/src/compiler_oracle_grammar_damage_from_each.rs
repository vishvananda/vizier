//! Bind each legal target source to its current power and one opposing recipient.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    EffectSpec, PermanentType, SourcePowerDamage, TargetSpecPredicate,
    ability_spec::{one, spell_effects},
};

use super::Lowered;

#[path = "compiler_oracle_grammar_damage_filtered_sources.rs"]
mod filtered;

pub(super) fn spell(announcement: &ir::Announcement, operation: &ir::Operation) -> Option<Lowered> {
    use ir::{EventZone, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, TargetSlot, ZoneScope};

    let (sources, recipient) = from_each(operation)?;
    if announcement.modes.is_some() {
        return None;
    }
    match (sources, recipient) {
        (
            ObjectSet::Targets(TargetSlot(0)),
            ObjectRef::Target {
                slot: TargetSlot(1),
                index: 0,
            },
        ) => announced_sources(announcement),
        (
            ObjectSet::Zone {
                scope: ZoneScope::Shared(EventZone::Battlefield),
                kind: ObjectKind::Permanent,
                filter: ObjectFilter::CardType(CardType::Creature),
            },
            ObjectRef::Affected,
        ) if announcement.targets.is_empty() => Some((
            spell_effects(
                Vec::new(),
                vec![EffectSpec::AttributedPowerDamage(
                    SourcePowerDamage::CreatureSelfDamage,
                )],
                None,
            ),
            "spell.damage_from_each_creature_to_itself",
            "damage.from_each_creature_to_itself",
        )),
        _ => filtered::spell(announcement, sources, recipient),
    }
}

pub(super) fn entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    let (sources, recipient) = from_each(operation)?;
    filtered::entry(event, announcement, sources, recipient, source_type?)
}

fn from_each(operation: &ir::Operation) -> Option<(&ir::ObjectSet, &ir::ObjectRef)> {
    use ir::{Expr, Information, ObjectRef, ObjectSet, Property, Recipients};
    let ir::Operation::DealDamageFromEach {
        sources,
        recipients: Recipients::Objects(ObjectSet::One(recipient)),
        amount:
            Expr::ObjectProperty {
                object: ObjectRef::Affected,
                property: Property::Power,
                information: Information::CurrentOrLastKnown,
            },
    } = operation
    else {
        return None;
    };
    Some((sources, recipient))
}

fn announced_sources(announcement: &ir::Announcement) -> Option<Lowered> {
    use ir::{Count, Expr, PlayerRef, PlayerSet};

    let [sources, recipient] = announcement.targets.as_slice() else {
        return None;
    };
    if !creature_group(sources, 0, |players| {
        matches!(players, PlayerSet::One(PlayerRef::AbilityController))
    }) || !ordinary_group(recipient, 1)
        || !matches!(recipient.count, Count::Exactly(Expr::Constant(1)))
    {
        return None;
    }
    let minimum = match sources.count {
        Count::UpTo(Expr::Constant(2)) => 0,
        Count::Between {
            minimum: Expr::Constant(1),
            maximum: Expr::Constant(2),
        } => 1,
        _ => return None,
    };
    let mut sources = one(TargetSpecPredicate::SourceControllerPermanentTypes(vec![
        PermanentType::Creature,
    ]));
    sources.minimum = minimum;
    sources.maximum = 2;
    let recipient = one(recipient_predicate(recipient)?);
    Some((
        spell_effects(
            vec![sources, recipient],
            vec![EffectSpec::AttributedPowerDamage(
                SourcePowerDamage::AnnouncedTargets,
            )],
            None,
        ),
        "spell.damage_from_each_target",
        "damage.from_each_announced_source",
    ))
}

fn recipient_predicate(group: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    use ir::{ObjectFilter as Filter, ObjectSet, PlayerRef, PlayerSet, TargetSlot};

    if creature_group(group, 1, |players| {
        matches!(
            players,
            PlayerSet::OpponentsOf(PlayerRef::AbilityController)
        )
    }) {
        return Some(TargetSpecPredicate::OpponentPermanentTypes(vec![
            PermanentType::Creature,
        ]));
    }
    let Filter::AllOf(filters) = &group.filter else {
        return None;
    };
    let ([Filter::CardType(CardType::Creature), Filter::Not(excluded)]
    | [Filter::Not(excluded), Filter::CardType(CardType::Creature)]) = filters.as_slice()
    else {
        return None;
    };
    matches!(
        excluded.as_ref(),
        Filter::InSet(objects) if matches!(objects.as_ref(), ObjectSet::Targets(TargetSlot(0)))
    )
    .then(|| TargetSpecPredicate::PermanentTypesOtherThanTarget {
        target_group: 1,
        card_types: vec![PermanentType::Creature],
    })
}

fn creature_group(
    group: &ir::TargetSpec,
    ordinal: u16,
    controller_matches: impl FnOnce(&ir::PlayerSet) -> bool,
) -> bool {
    use ir::ObjectFilter as Filter;

    if !ordinary_group(group, ordinal) {
        return false;
    }
    let Filter::AllOf(filters) = &group.filter else {
        return false;
    };
    let ([
        Filter::CardType(CardType::Creature),
        Filter::ControlledBy(players),
    ]
    | [
        Filter::ControlledBy(players),
        Filter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return false;
    };
    controller_matches(players)
}

fn ordinary_group(group: &ir::TargetSpec, ordinal: u16) -> bool {
    use ir::{EventZone, ObjectKind, TargetKind};

    group.slot.0 == ordinal
        && group.players.is_none()
        && group.chooser.is_none()
        && group.constraints.is_empty()
        && group.distribute.is_none()
        && matches!(
            &group.kind,
            TargetKind::Object(ir::ObjectDomain { kind: ObjectKind::Permanent, zones }) if zones.as_slice() == [EventZone::Battlefield]
        )
}
