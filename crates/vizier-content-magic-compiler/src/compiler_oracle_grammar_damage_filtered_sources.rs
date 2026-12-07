//! Bind controlled battlefield subtype sets and a legal damage recipient.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::filtered_source_damage::SourceFilter;

use crate::{
    EffectSpec, PermanentType, SourcePowerDamage, TargetSpecControllerRelation,
    TargetSpecPredicate,
    ability_spec::{one, spell_effects, trigger_ast_with_targets},
};

use super::super::{Lowered, is_source_entry, tokens};
use super::{creature_group, ordinary_group};

pub(super) fn spell(
    announcement: &ir::Announcement,
    sources: &ir::ObjectSet,
    recipient: &ir::ObjectRef,
) -> Option<Lowered> {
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
    let subtypes = filters.iter().find_map(|filter| match filter {
        Filter::AnyOf(subtypes) => Some(subtypes.as_slice()),
        _ => None,
    })?;
    let [Filter::Subtype(first), Filter::Subtype(second)] = subtypes else {
        return None;
    };
    let (mut first, mut second) = (
        tokens::creature_subtype(first)?,
        tokens::creature_subtype(second)?,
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
    Some((
        spell_effects(
            vec![one(target)],
            vec![EffectSpec::AttributedPowerDamage(
                SourcePowerDamage::FilteredSources(filter),
            )],
            None,
        ),
        "spell.damage_by_controlled_subtypes",
        "damage.from_filtered_battlefield_sources",
    ))
}

pub(super) fn entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    sources: &ir::ObjectSet,
    recipient: &ir::ObjectRef,
    source_type: PermanentType,
) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    let target = one_recipient(announcement, recipient)?;
    if !is_source_entry(event)
        || source_type != PermanentType::Creature
        || !creature_group(target, 0, |players| {
            matches!(
                players,
                PlayerSet::OpponentsOf(PlayerRef::AbilityController)
            )
        })
    {
        return None;
    }
    let filters = controlled_filters(sources)?;
    if filters.len() != 3 || !filters.iter().any(|filter| {
        matches!(filter, Filter::Not(excluded) if matches!(excluded.as_ref(), Filter::SameObject(ObjectRef::Source)))
    }) {
        return None;
    }
    let subtype = filters.iter().find_map(|filter| match filter {
        Filter::Subtype(subtype) => tokens::creature_subtype(subtype),
        _ => None,
    })?;
    let target = TargetSpecPredicate::OpponentPermanentTypes(vec![PermanentType::Creature]);
    let filter = SourceFilter::OtherControlledSubtype {
        subtype: subtype.to_owned(),
    };
    Some((
        trigger_ast_with_targets(
            crate::compiler_triggers::entry_damage::entry_trigger(Some(source_type)),
            vec![one(target)],
            vec![EffectSpec::AttributedPowerDamage(
                SourcePowerDamage::FilteredSources(filter),
            )],
        ),
        "trigger.damage_by_other_controlled_subtype",
        "trigger.damage_from_filtered_battlefield_sources",
    ))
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
