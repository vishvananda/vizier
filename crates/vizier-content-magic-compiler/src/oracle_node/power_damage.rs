//! Each damage source supplies its own power (rules 120.2b and 608.2h).
//! A recipient in another target group must still be legal when damage
//! is dealt. The source group can have fewer members than at announcement.
use super::NodeBody;
use crate::{PermanentType, TargetSpecControllerRelation, TargetSpecPredicate, ability_spec::one};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::filtered_source_damage::SourceFilter;

/// Lower an attributed damage operation and its source and recipient groups.
/// The two-group form needs both groups before the body can be bound.
pub(super) fn lower(
    announcement: &ir::Announcement,
    program: &ir::Program,
    entry: bool,
) -> Option<NodeBody> {
    use ir::{EventZone, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, TargetSlot, ZoneScope};
    if announcement.modes.is_some() {
        return None;
    }
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    let (sources, recipient) = from_each(operation)?;
    if !entry {
        if matches!(
            (sources, recipient),
            (
                ObjectSet::Targets(TargetSlot(0)),
                ObjectRef::Target {
                    slot: TargetSlot(1),
                    index: 0
                }
            )
        ) {
            let targets = announced_sources(announcement)?;
            return Some(NodeBody {
                targets,
                ..NodeBody::from_program(crate::compiler_damage_from_each::announced_program())
            });
        }
        if announcement.targets.is_empty()
            && matches!(recipient, ObjectRef::Affected)
            && matches!(
                sources,
                ObjectSet::Zone {
                    scope: ZoneScope::Shared(EventZone::Battlefield),
                    kind: ObjectKind::Permanent,
                    filter: ObjectFilter::CardType(CardType::Creature)
                }
            )
        {
            return Some(NodeBody::from_program(
                crate::compiler_damage_from_each::battlefield_source_program(),
            ));
        }
    }
    let (target, filter) = if entry {
        entry_sources(announcement, sources, recipient)?
    } else {
        spell_sources(announcement, sources, recipient)?
    };
    Some(NodeBody {
        targets: vec![target],
        ..NodeBody::from_program(filter.program())
    })
}

pub(crate) fn from_each(operation: &ir::Operation) -> Option<(&ir::ObjectSet, &ir::ObjectRef)> {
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

pub(crate) fn announced_sources(announcement: &ir::Announcement) -> Option<Vec<crate::TargetSpec>> {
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
    let minimum = if matches!(sources.count, Count::UpTo(Expr::Constant(2))) {
        0
    } else if matches!(
        sources.count,
        Count::Between {
            minimum: Expr::Constant(1),
            maximum: Expr::Constant(2)
        }
    ) {
        1
    } else if matches!(sources.count, Count::Exactly(Expr::Constant(2))) {
        2
    } else {
        return None;
    };
    let mut sources = one(TargetSpecPredicate::SourceControllerPermanentTypes(vec![
        PermanentType::Creature,
    ]));
    sources.minimum = minimum;
    sources.maximum = 2;
    let recipient = one(recipient_predicate(recipient)?);
    Some(vec![sources, recipient])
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

pub(crate) fn spell_sources(
    announcement: &ir::Announcement,
    sources: &ir::ObjectSet,
    recipient: &ir::ObjectRef,
) -> Option<(crate::TargetSpec, SourceFilter)> {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    let target = one_recipient(announcement, recipient)?;
    if !creature_group(target, 0, |players| {
        matches!(players, PlayerSet::OthersThan(PlayerRef::AbilityController))
    }) {
        return None;
    }
    let filters = controlled_filters(sources)?;
    if filters.len() != 3
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
    {
        return None;
    }
    let subtypes = filters.iter().find_map(|filter| {
        let Filter::AnyOf(types) = filter else {
            return None;
        };
        Some(types.as_slice())
    })?;
    let [Filter::Subtype(first), Filter::Subtype(second)] = subtypes else {
        return None;
    };
    let (mut first, mut second) = (
        super::vocabulary::creature_type_name(first)?,
        super::vocabulary::creature_type_name(second)?,
    );
    if first == second {
        return None;
    }
    // The AST orders this union canonically. Keep the printed Wolf/Werewolf order.
    if (first, second) == ("Werewolf", "Wolf") {
        std::mem::swap(&mut first, &mut second);
    }
    let filter = SourceFilter::ControlledCreatureSubtypes {
        first: first.to_owned(),
        second: second.to_owned(),
    };
    let target = crate::compiler_fight::fight_creature(
        TargetSpecControllerRelation::NotSourceController,
        false,
    );
    Some((one(target), filter))
}

pub(crate) fn entry_sources(
    announcement: &ir::Announcement,
    sources: &ir::ObjectSet,
    recipient: &ir::ObjectRef,
) -> Option<(crate::TargetSpec, SourceFilter)> {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    let target = one_recipient(announcement, recipient)?;
    if !creature_group(target, 0, |players| {
        matches!(
            players,
            PlayerSet::OpponentsOf(PlayerRef::AbilityController)
        )
    }) {
        return None;
    }
    let filters = controlled_filters(sources)?;
    if filters.len() != 3 || !filters.iter().any(|filter| {
        matches!(filter, Filter::Not(excluded) if matches!(excluded.as_ref(), Filter::SameObject(ObjectRef::Source)))
    }) {
        return None;
    }
    let subtype = filters.iter().find_map(|filter| {
        let Filter::Subtype(kind) = filter else {
            return None;
        };
        super::vocabulary::creature_type_name(kind)
    })?;
    let target = TargetSpecPredicate::OpponentPermanentTypes(vec![PermanentType::Creature]);
    let filter = SourceFilter::OtherControlledSubtype {
        subtype: subtype.to_owned(),
    };
    Some((one(target), filter))
}

fn controlled_filters(objects: &ir::ObjectSet) -> Option<&[ir::ObjectFilter]> {
    use ir::{
        EventZone, ObjectFilter as Filter, ObjectKind, ObjectSet, PlayerRef, PlayerSet, ZoneScope,
    };
    let ObjectSet::Zone {
        scope: ZoneScope::Shared(EventZone::Battlefield),
        kind: ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    filters
        .iter()
        .any(|filter| {
            matches!(
                filter,
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        .then_some(filters)
}

fn one_recipient<'a>(
    announcement: &'a ir::Announcement,
    recipient: &ir::ObjectRef,
) -> Option<&'a ir::TargetSpec> {
    use ir::{Count, Expr, ObjectRef, TargetSlot};
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    (announcement.modes.is_none()
        && ordinary_group(target, 0)
        && matches!(target.count, Count::Exactly(Expr::Constant(1)))
        && matches!(
            recipient,
            ObjectRef::Target {
                slot: TargetSlot(0),
                index: 0
            }
        ))
    .then_some(target)
}
