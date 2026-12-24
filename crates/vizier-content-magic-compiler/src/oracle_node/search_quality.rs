//! Typed qualities for a private, bounded library selection.
//!
//! Each accepted term contributes one independent selector. Unsupported or
//! duplicate operands refuse the complete quality rather than weaken it.

use super::vocabulary::permanent_subtype_name as subtype_name;
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SuperType},
};
use vizier_content_magic::{
    RegionCardType, Supertype,
    bound_library_search::{
        ManaValueBound, ManaValueComparison, ManaValueFilter, NameFilter, SearchFilter,
        SubtypeFilter,
    },
};

/// Lower qualities which the shared search owner binds during resolution.
/// Simple qualities use the existing resolution-choice owner instead.
pub(super) fn instruction(filter: &ir::ObjectFilter, maximum: u16) -> Option<SearchFilter> {
    bind(filter, maximum, false)
}

/// Some decisions must be bound in the resolution program even when the
/// filter alone could be expressed by a resolution object choice.
pub(super) fn bind(
    filter: &ir::ObjectFilter,
    maximum: u16,
    required: bool,
) -> Option<SearchFilter> {
    let members = if let ir::ObjectFilter::AllOf(members) = filter {
        members.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut result = SearchFilter {
        card_types: 0,
        exclude_card_types: false,
        supertype: None,
        exclude_supertype: false,
        maximum,
        policy: vizier_rules::LibrarySelectionPolicy::default(),
        subtypes: None,
        names: None,
        mana_value: None,
    };
    let mut subtype_disjunction = false;
    for member in members {
        if matches!(member, ir::ObjectFilter::Any) {
            continue;
        }
        if result.card_types == 0
            && let Some(types) = card_types(member)
        {
            result.card_types = types;
            continue;
        }
        if result.names.is_none()
            && let Some(names) = names(member)
        {
            result.names = Some(names);
            continue;
        }
        if result.supertype.is_none()
            && let ir::ObjectFilter::Supertype(kind) = member
        {
            result.supertype = Some(supertype(kind));
            continue;
        }
        if result.supertype.is_none()
            && let ir::ObjectFilter::Not(inner) = member
            && let ir::ObjectFilter::Supertype(kind) = inner.as_ref()
        {
            result.supertype = Some(supertype(kind));
            result.exclude_supertype = true;
            continue;
        }
        if result.card_types == 0
            && let ir::ObjectFilter::Not(inner) = member
            && let ir::ObjectFilter::CardType(kind) = inner.as_ref()
        {
            result.card_types = card_type(kind)?;
            result.exclude_card_types = true;
            continue;
        }
        if result.subtypes.is_none()
            && let Some((subtypes, disjunction)) = subtypes(member)
        {
            result.subtypes = Some(subtypes);
            subtype_disjunction = disjunction;
            continue;
        }
        if result.mana_value.is_none()
            && let ir::ObjectFilter::Property {
                property: ir::Property::ManaValue,
                test,
            } = member
        {
            result.mana_value = Some(mana_value(test)?);
            continue;
        }
        return None;
    }
    if let Some(SubtypeFilter::AnyOf(names)) = &result.subtypes
        && result.card_types == vizier_content_magic::PermanentType::Land.runtime_bit()
        && !result.exclude_card_types
        && names.len() == vizier_content_magic::BasicLandType::ALL.len()
        && vizier_content_magic::BasicLandType::ALL
            .into_iter()
            .all(|land| names.iter().any(|name| name == land.oracle_name()))
    {
        result.subtypes = Some(SubtypeFilter::BasicLandType);
    }
    let single_permanent_subtype = result.card_types == RegionCardType::PERMANENT_MASK
        && matches!(&result.subtypes, Some(SubtypeFilter::AnyOf(names)) if names.len() == 1)
        && result.supertype.is_none();
    let instruction = required
        || matches!(filter, ir::ObjectFilter::Any)
        || result.names.is_some()
        || result.mana_value.is_some()
        || result.exclude_card_types
        || result.exclude_supertype
        || single_permanent_subtype
        || matches!(result.subtypes, Some(SubtypeFilter::BasicLandType))
        || (subtype_disjunction && matches!(filter, ir::ObjectFilter::AllOf(_)));
    instruction.then_some(result)
}

/// A bounded subtype choice can represent a single upper bound and one
/// required subtype. Preserve all permanent types, including battles.
pub(super) fn bounded_subtype(filter: &ir::ObjectFilter) -> Option<crate::TargetSpecPredicate> {
    let quality = instruction(filter, 1)?;
    if quality.exclude_card_types || quality.supertype.is_some() || quality.names.is_some() {
        return None;
    }
    let SubtypeFilter::AnyOf(required_subtypes) = quality.subtypes? else {
        return None;
    };
    if required_subtypes.len() != 1 {
        return None;
    }
    let mana = quality.mana_value?;
    let [
        ManaValueComparison {
            comparison: vizier_rules::IntegerComparison::LessThanOrEqual,
            bound: ManaValueBound::Constant(limit),
        },
    ] = mana.comparisons.as_slice()
    else {
        return None;
    };
    let card_types = if quality.card_types == RegionCardType::PERMANENT_MASK {
        crate::BoundedZoneCardTypes::Permanent
    } else if quality.card_types == crate::PermanentType::Creature.runtime_bit() {
        crate::BoundedZoneCardTypes::Specific(vec![crate::PermanentType::Creature])
    } else {
        return None;
    };
    Some(
        crate::TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone: crate::AbilityZone::Library,
            card_types,
            required_subtypes,
            maximum_mana_value: u32::try_from(*limit).ok()?,
        },
    )
}

fn card_type(kind: &CardType) -> Option<u8> {
    if matches!(kind, CardType::Battle) {
        Some(RegionCardType::Battle.runtime_bit())
    } else if matches!(kind, CardType::Instant) {
        Some(RegionCardType::Instant.runtime_bit())
    } else if matches!(kind, CardType::Sorcery) {
        Some(RegionCardType::Sorcery.runtime_bit())
    } else {
        super::vocabulary::permanent_type(kind)
            .map(vizier_content_magic::PermanentType::runtime_bit)
    }
}

pub(super) fn all_permanent_types(filter: &ir::ObjectFilter) -> bool {
    card_types(filter) == Some(RegionCardType::PERMANENT_MASK)
}

fn card_types(filter: &ir::ObjectFilter) -> Option<u8> {
    if let ir::ObjectFilter::CardType(kind) = filter {
        return card_type(kind);
    }
    let ir::ObjectFilter::AnyOf(members) = filter else {
        return None;
    };
    members
        .iter()
        .try_fold(0, |mask, member| {
            let ir::ObjectFilter::CardType(kind) = member else {
                return None;
            };
            Some(mask | card_type(kind)?)
        })
        .filter(|mask| *mask != 0)
}

pub(super) fn supertype(kind: &SuperType) -> Supertype {
    match kind {
        SuperType::Basic => Supertype::Basic,
        SuperType::Snow => Supertype::Snow,
        SuperType::Legendary => Supertype::Legendary,
        SuperType::Ongoing => Supertype::Ongoing,
        SuperType::World => Supertype::World,
    }
}

fn subtypes(filter: &ir::ObjectFilter) -> Option<(SubtypeFilter, bool)> {
    if matches!(filter, ir::ObjectFilter::HasBasicLandType) {
        return Some((SubtypeFilter::BasicLandType, false));
    }
    if let ir::ObjectFilter::Subtype(kind) = filter {
        return Some((
            SubtypeFilter::AnyOf(vec![subtype_name(kind)?.to_owned()]),
            false,
        ));
    }
    let ir::ObjectFilter::AnyOf(members) = filter else {
        return None;
    };
    if !(2..=vizier_rules::MAXIMUM_SUBTYPE_ALTERNATIVES).contains(&members.len()) {
        return None;
    }
    let names = members
        .iter()
        .map(|member| {
            let ir::ObjectFilter::Subtype(kind) = member else {
                return None;
            };
            Some(subtype_name(kind)?.to_owned())
        })
        .collect::<Option<Vec<_>>>()?;
    Some((SubtypeFilter::AnyOf(names), true))
}

fn names(filter: &ir::ObjectFilter) -> Option<NameFilter> {
    let (exclude, inner) = if let ir::ObjectFilter::Not(inner) = filter {
        (true, inner.as_ref())
    } else {
        (false, filter)
    };
    let names = if let ir::ObjectFilter::Name(name) = inner {
        vec![name.clone()]
    } else if let ir::ObjectFilter::AnyOf(members) = inner {
        if !(2..=vizier_rules::MAXIMUM_NAME_ALTERNATIVES).contains(&members.len()) {
            return None;
        }
        members
            .iter()
            .map(|member| {
                let ir::ObjectFilter::Name(name) = member else {
                    return None;
                };
                Some(name.clone())
            })
            .collect::<Option<Vec<_>>>()?
    } else {
        return None;
    };
    Some(NameFilter { exclude, names })
}

fn mana_value(test: &ir::NumberTest) -> Option<ManaValueFilter> {
    let (any, terms) = match test {
        ir::NumberTest::Compare { .. } => (false, std::slice::from_ref(test)),
        ir::NumberTest::AllOf(terms) => (false, terms.as_slice()),
        ir::NumberTest::AnyOf(terms) => (true, terms.as_slice()),
        ir::NumberTest::AnyProperty { .. } => return None,
    };
    if !(1..=vizier_rules::MAXIMUM_MANA_VALUE_COMPARISONS).contains(&terms.len()) {
        return None;
    }
    let comparisons = terms
        .iter()
        .map(|term| {
            let ir::NumberTest::Compare { comparison, value } = term else {
                return None;
            };
            let bound = if let ir::Expr::Constant(n) = value {
                ManaValueBound::Constant(*n)
            } else if matches!(value, ir::Expr::AnnouncedX) {
                ManaValueBound::ChosenX
            } else {
                return None;
            };
            Some(ManaValueComparison {
                comparison: integer_comparison(comparison)?,
                bound,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(ManaValueFilter { any, comparisons })
}

pub(super) fn integer_comparison(
    comparison: &ir::Comparison,
) -> Option<vizier_rules::IntegerComparison> {
    use ir::Comparison;
    use vizier_rules::IntegerComparison;
    Some(match comparison {
        Comparison::Equal => IntegerComparison::Equal,
        Comparison::NotEqual => IntegerComparison::NotEqual,
        Comparison::Less => IntegerComparison::LessThan,
        Comparison::LessOrEqual => IntegerComparison::LessThanOrEqual,
        Comparison::Greater => IntegerComparison::GreaterThan,
        Comparison::GreaterOrEqual => IntegerComparison::GreaterThanOrEqual,
        Comparison::SameParity | Comparison::DifferentParity => return None,
    })
}
