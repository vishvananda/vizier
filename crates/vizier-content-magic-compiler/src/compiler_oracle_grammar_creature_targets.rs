//! Creature target filters shared by spells and activations.
use super::super::{activation, creature_target, target_domain, target_move};
use crate::{TargetSpecControllerRelation, TargetSpecPredicate};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(crate) fn characteristic_conjunction(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::SuperType;

    let filters = match filter {
        Filter::AllOf(filters) => filters.as_slice(),
        filter => std::slice::from_ref(filter),
    };
    let mut predicate = crate::compiler_clause_parts::creature_characteristics(
        Vec::new(),
        TargetSpecControllerRelation::Any,
    );
    let TargetSpecPredicate::PermanentCharacteristics {
        required_types,
        required_subtypes,
        required_supertypes,
        excluded_keywords,
        controller,
        attacking,
        exclude_source,
        ..
    } = &mut predicate
    else {
        return None;
    };
    required_types.clear();
    for filter in filters {
        match filter {
            Filter::CardType(CardType::Creature) if required_types.is_empty() => {
                required_types.push(crate::PermanentType::Creature);
            }
            Filter::Subtype(subtype) if required_subtypes.is_empty() => {
                required_subtypes.push(target_move::permanent_subtype(subtype)?);
            }
            Filter::Supertype(SuperType::Legendary) if required_supertypes.is_empty() => {
                required_supertypes.push("Legendary".into());
            }
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
                if *controller == TargetSpecControllerRelation::Any =>
            {
                *controller = TargetSpecControllerRelation::SourceController;
            }
            Filter::Attacking if attacking.is_none() => *attacking = Some(true),
            Filter::Not(excluded) => match excluded.as_ref() {
                Filter::SameObject(ObjectRef::Source) if !*exclude_source => *exclude_source = true,
                Filter::HasKeyword(keyword) if excluded_keywords.is_empty() => {
                    excluded_keywords.push(super::super::super::keywords::granted_flag(keyword)?);
                }
                _ => return None,
            },
            _ => return None,
        }
    }
    (!required_types.is_empty() || !required_subtypes.is_empty()).then_some(predicate)
}

pub(crate) fn creature_filter(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter as Filter;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let filter = &target.filter;
    if matches!(filter, Filter::CardType(CardType::Creature)) {
        return Some(creature_target());
    }
    if activation::controlled_creatures(filter) {
        return Some(crate::compiler_clause_parts::creature_characteristics(
            Vec::new(),
            TargetSpecControllerRelation::SourceController,
        ));
    }
    let Filter::AllOf(filters) = filter else {
        return None;
    };
    if let Some(predicate) = creature_subtype_conjunction(filters) {
        return Some(predicate);
    }
    match filters.as_slice() {
        [Filter::CardType(CardType::Creature), Filter::Not(excluded)]
        | [Filter::Not(excluded), Filter::CardType(CardType::Creature)]
            if matches!(excluded.as_ref(), Filter::Tapped) =>
        {
            Some(TargetSpecPredicate::UntappedCreatureControlledBy(
                TargetSpecControllerRelation::Any,
            ))
        }
        [Filter::CardType(CardType::Creature), Filter::Color(_)]
        | [Filter::Color(_), Filter::CardType(CardType::Creature)] => {
            target_move::destruction_filter(filter)
        }
        [
            Filter::CardType(CardType::Creature),
            Filter::AnyOf(qualities),
        ]
        | [
            Filter::AnyOf(qualities),
            Filter::CardType(CardType::Creature),
        ] if qualities
            .iter()
            .all(|quality| matches!(quality, Filter::Color(_))) =>
        {
            let [_, _, ..] = qualities.as_slice() else {
                return None;
            };
            let colors = qualities
                .iter()
                .map(|quality| match quality {
                    Filter::Color(color) => super::super::color(color)
                        .filter(|color| *color != crate::ManaColor::Colorless),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(TargetSpecPredicate::PermanentTypeColors {
                card_types: vec![crate::PermanentType::Creature],
                colors,
            })
        }
        [
            Filter::CardType(CardType::Creature),
            Filter::ControlledBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)),
        ] => Some(crate::compiler_clause_parts::creature_characteristics(
            Vec::new(),
            TargetSpecControllerRelation::OpponentOfSourceController,
        )),
        [
            Filter::CardType(CardType::Creature),
            Filter::Not(excluded),
            Filter::ControlledBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)),
        ] if let Filter::Subtype(subtype) = excluded.as_ref() => {
            let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                TargetSpecControllerRelation::OpponentOfSourceController,
            );
            let TargetSpecPredicate::PermanentCharacteristics {
                excluded_subtypes, ..
            } = &mut predicate
            else {
                return None;
            };
            excluded_subtypes.push(super::super::tokens::creature_subtype(subtype)?.to_owned());
            Some(predicate)
        }
        [
            Filter::CardType(CardType::Creature),
            Filter::BlockedByObject(ir::ObjectRef::Source),
        ] => Some(TargetSpecPredicate::CreatureBlockedBySource),
        [
            Filter::CardType(CardType::Creature),
            Filter::HasKeyword(keyword),
            Filter::Attacking,
        ]
        | [
            Filter::CardType(CardType::Creature),
            Filter::Attacking,
            Filter::HasKeyword(keyword),
        ] => {
            let mut predicate = crate::compiler_clause_parts::creature_with_keyword(
                super::super::super::keywords::granted_flag(keyword)?,
            );
            let TargetSpecPredicate::PermanentCharacteristics { attacking, .. } = &mut predicate
            else {
                return None;
            };
            *attacking = Some(true);
            Some(predicate)
        }
        [
            Filter::CardType(CardType::Creature),
            Filter::AttackingDefender(defenders),
            Filter::Not(excluded),
        ] if matches!(
            defenders.as_ref(),
            ir::AttackDefenders::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        ) && matches!(excluded.as_ref(), Filter::HasKeyword(ir::Keyword::Flying)) =>
        {
            Some(TargetSpecPredicate::AttackingSourceControllerCreature {
                excluded_keywords: vec![crate::GrantedKeyword::Flying],
            })
        }
        [Filter::CardType(CardType::Creature), Filter::Attacking] => {
            let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                TargetSpecControllerRelation::Any,
            );
            let TargetSpecPredicate::PermanentCharacteristics { attacking, .. } = &mut predicate
            else {
                return None;
            };
            *attacking = Some(true);
            Some(predicate)
        }
        [
            Filter::CardType(CardType::Creature),
            Filter::Not(excluded),
            Filter::Attacking,
        ]
        | [
            Filter::CardType(CardType::Creature),
            Filter::Attacking,
            Filter::Not(excluded),
        ] => {
            let Filter::HasKeyword(keyword) = excluded.as_ref() else {
                return None;
            };
            let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                TargetSpecControllerRelation::Any,
            );
            let TargetSpecPredicate::PermanentCharacteristics {
                attacking,
                excluded_keywords,
                ..
            } = &mut predicate
            else {
                return None;
            };
            *attacking = Some(true);
            excluded_keywords.push(super::super::super::keywords::granted_flag(keyword)?);
            Some(predicate)
        }
        [Filter::CardType(CardType::Creature), Filter::Blocking] => {
            Some(TargetSpecPredicate::BlockingCreature)
        }
        [Filter::CardType(CardType::Creature), Filter::AnyOf(roles)]
            if matches!(
                roles.as_slice(),
                [Filter::Attacking, Filter::Blocking] | [Filter::Blocking, Filter::Attacking]
            ) =>
        {
            Some(TargetSpecPredicate::AttackingOrBlockingCreature)
        }
        [
            Filter::CardType(CardType::Creature),
            Filter::HasKeyword(keyword),
        ] => Some(crate::compiler_clause_parts::creature_with_keyword(
            super::super::super::keywords::granted_flag(keyword)?,
        )),
        [Filter::CardType(CardType::Creature), Filter::Not(excluded)]
        | [Filter::Not(excluded), Filter::CardType(CardType::Creature)] => {
            let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                TargetSpecControllerRelation::Any,
            );
            let TargetSpecPredicate::PermanentCharacteristics {
                excluded_keywords,
                exclude_source,
                ..
            } = &mut predicate
            else {
                return None;
            };
            match excluded.as_ref() {
                Filter::HasKeyword(keyword) => {
                    excluded_keywords.push(super::super::super::keywords::granted_flag(keyword)?);
                }
                Filter::SameObject(ir::ObjectRef::Source) => *exclude_source = true,
                _ => return None,
            }
            Some(predicate)
        }
        _ => None,
    }
}

fn creature_subtype_conjunction(filters: &[ir::ObjectFilter]) -> Option<TargetSpecPredicate> {
    use super::super::tokens::creature_subtype;
    use ir::ObjectFilter as Filter;

    let mut creature_type = false;
    let mut required = Vec::new();
    let mut excluded = Vec::new();
    for filter in filters {
        match filter {
            Filter::CardType(CardType::Creature) if !creature_type => creature_type = true,
            Filter::Subtype(subtype) => required.push(creature_subtype(subtype)?.into()),
            Filter::Not(inner) if let Filter::Subtype(subtype) = inner.as_ref() => {
                excluded.push(creature_subtype(subtype)?.into());
            }
            _ => return None,
        }
    }
    if !creature_type || (required.is_empty() && excluded.is_empty()) {
        return None;
    }

    let mut predicate = crate::compiler_clause_parts::creature_characteristics(
        Vec::new(),
        TargetSpecControllerRelation::Any,
    );
    let TargetSpecPredicate::PermanentCharacteristics {
        required_subtypes,
        excluded_subtypes,
        ..
    } = &mut predicate
    else {
        return None;
    };

    *required_subtypes = required;
    *excluded_subtypes = excluded;
    Some(predicate)
}
