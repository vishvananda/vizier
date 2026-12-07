//! Announced groups returned simultaneously to their owners' hands.

use oracle_ir_grammar::model::ir;

use crate::{
    EffectPrimitive, EffectSpec, TargetSpecPredicate, ZoneMoveDestination,
    ability_spec::{one, spell_effects},
};

use super::super::{Lowered, target_domain};
use super::{battlefield_move_target, graveyard_move_target, owner_hand_target, return_hand_group};

pub(in crate::compiler::oracle_grammar::lowering) fn spell(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Count, EventZone, Expr::Constant, ObjectKind};
    let target = return_hand_group(announcement, operation)?;
    let (minimum, maximum) = match target.count {
        Count::UpTo(Constant(maximum @ 1..=3)) => (0, u16::try_from(maximum).ok()?),
        Count::Between {
            minimum: Constant(1),
            maximum: Constant(2),
        } => (1, 2),
        _ => return None,
    };
    let predicate = if target_domain(target, &ObjectKind::Permanent, EventZone::Battlefield) {
        battlefield_move_target(target)
            .or_else(|| owner_hand_target::battlefield_target(&target.filter))
            .or_else(|| battlefield_exclusions(&target.filter))?
    } else {
        graveyard_move_target::target(target)?
    };
    let mut group = one(predicate);
    group.minimum = minimum;
    group.maximum = maximum;
    Some((
        spell_effects(
            vec![group],
            vec![EffectSpec::Primitive(EffectPrimitive::MoveTarget(
                ZoneMoveDestination::OwnerHand.into(),
            ))],
            None,
        ),
        "spell.move_bounded_targets_owner_hand",
        "zone.move_bounded_targets_owner_hand",
    ))
}

fn battlefield_exclusions(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter as Filter;
    use oracle_ir_grammar::model::mtg_types::CardType;
    let Filter::AllOf(terms) = filter else {
        return None;
    };
    match terms.as_slice() {
        [Filter::CardType(CardType::Creature), Filter::Tapped]
        | [Filter::Tapped, Filter::CardType(CardType::Creature)] => {
            Some(TargetSpecPredicate::TappedCreature)
        }
        [first, second] => add_exclusion(first, second).or_else(|| add_exclusion(second, first)),
        _ => None,
    }
}

fn add_exclusion(
    kind: &ir::ObjectFilter,
    excluded: &ir::ObjectFilter,
) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter as Filter;
    let Filter::Not(excluded) = excluded else {
        return None;
    };
    let mut predicate = owner_hand_target::conjunction(std::slice::from_ref(kind))?;
    let TargetSpecPredicate::PermanentCharacteristics {
        excluded_subtypes,
        nontoken,
        ..
    } = &mut predicate
    else {
        return None;
    };
    match excluded.as_ref() {
        Filter::Subtype(subtype) => excluded_subtypes.push(super::permanent_subtype(subtype)?),
        Filter::Token => *nontoken = true,
        _ => return None,
    }
    Some(predicate)
}
