//! Predicates for choosing among the cards just inspected (rule 608.2d).
use oracle_ir_grammar::model::ir::{self, ObjectFilter};
use vizier_content_magic::bound_inspection_filter::{
    InspectionFilter, InspectionPredicate as Predicate,
};

use super::{search_quality, vocabulary};

pub(crate) fn selection_filter(filter: &ObjectFilter) -> Option<InspectionFilter> {
    let mut terms = Vec::new();
    append_predicates(filter, &mut terms)?;
    // Retain the canonical order of the compact filters.
    terms.sort_by_key(|term| match term {
        Predicate::CardTypes { exclude: false, .. } => 0,
        Predicate::CardTypes { exclude: true, .. } => 1,
        Predicate::MaximumManaValue(_) => 2,
        Predicate::Power(..) => 3,
        Predicate::Any(_)
        | Predicate::Subtype(_)
        | Predicate::Supertype(_)
        | Predicate::Color(_)
        | Predicate::CardProperty(_) => 4,
    });
    Some(InspectionFilter(terms))
}

fn append_predicates(filter: &ObjectFilter, terms: &mut Vec<Predicate>) -> Option<()> {
    let predicate = if let Some(mask) = vocabulary::type_mask(filter) {
        Predicate::CardTypes {
            mask,
            exclude: false,
        }
    } else if matches!(filter, ObjectFilter::Any) {
        return Some(());
    } else if let ObjectFilter::AllOf(members) = filter {
        for member in members {
            append_predicates(member, terms)?;
        }
        return Some(());
    } else if let ObjectFilter::AnyOf(arms) = filter
        && (2..=vizier_rules::MAXIMUM_OBJECT_SUBSETS).contains(&arms.len())
    {
        let alternatives = arms
            .iter()
            .map(selection_filter)
            .collect::<Option<Vec<_>>>()?;
        if alternatives.iter().any(|arm| arm.0.is_empty()) {
            return Some(());
        }
        Predicate::Any(alternatives)
    } else if let ObjectFilter::Not(part) = filter {
        let mask = vocabulary::type_mask(part)?;
        if let Some(Predicate::CardTypes { mask: prior, .. }) = terms
            .iter_mut()
            .find(|term| matches!(term, Predicate::CardTypes { exclude: true, .. }))
        {
            *prior |= mask;
            return Some(());
        }
        Predicate::CardTypes {
            mask,
            exclude: true,
        }
    } else if let ObjectFilter::Subtype(value) = filter {
        Predicate::Subtype(vocabulary::permanent_subtype_name(value)?.to_owned())
    } else if let ObjectFilter::Supertype(value) = filter {
        Predicate::Supertype(search_quality::supertype(value))
    } else if let ObjectFilter::Color(value) = filter {
        let color = vocabulary::fixed_color(value)?;
        if color == vizier_content_magic::ManaColor::Colorless {
            return None;
        }
        Predicate::Color(color)
    } else if matches!(filter, ObjectFilter::State(ir::ObjectState::DoubleFaced)) {
        Predicate::CardProperty(vizier_rules::CardProperty::DoubleFaced)
    } else if matches!(filter, ObjectFilter::State(ir::ObjectState::HasX)) {
        Predicate::CardProperty(vizier_rules::CardProperty::ManaCostContainsX)
    } else if let ObjectFilter::Property {
        property,
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(bound),
            },
    } = filter
    {
        if matches!(property, ir::Property::ManaValue)
            && matches!(comparison, ir::Comparison::LessOrEqual)
            && *bound >= 0
        {
            Predicate::MaximumManaValue(*bound)
        } else if matches!(property, ir::Property::Power) {
            Predicate::Power(search_quality::integer_comparison(comparison)?, *bound)
        } else {
            return None;
        }
    } else {
        return None;
    };
    terms.push(predicate);
    Some(())
}

/// Rule 608.2d. A single card to hand has a dedicated resolution choice.
/// Use it only when the complete eligibility predicate is representable.
pub(crate) fn hand_predicate(filter: &ObjectFilter) -> Option<crate::TargetSpecPredicate> {
    use crate::TargetSpecPredicate as Choice;
    let zone = crate::AbilityZone::Library;
    if matches!(filter, ObjectFilter::Any) {
        return Some(Choice::SourceControllerZoneCards {
            zone,
            card_types: Vec::new(),
        });
    }
    if let ObjectFilter::AllOf(parts) = filter {
        return qualified_hand_card(parts);
    }
    if let ObjectFilter::Color(value) = filter {
        return Some(Choice::SourceControllerZoneCardsWithColors {
            zone,
            card_types: Vec::new(),
            colors: vec![vocabulary::fixed_color(value)?],
        });
    }
    if matches!(filter, ObjectFilter::Colorless) {
        return Some(Choice::SourceControllerZoneCardsWithColors {
            zone,
            card_types: Vec::new(),
            colors: vec![crate::ManaColor::Colorless],
        });
    }
    let parts = if let ObjectFilter::AnyOf(parts) = filter {
        if parts.is_empty() {
            return None;
        }
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    if let Some(card_types) = parts
        .iter()
        .map(|part| {
            let ObjectFilter::CardType(kind) = part else {
                return None;
            };
            vocabulary::zone_card_type_name(kind)
        })
        .collect::<Option<Vec<_>>>()
    {
        let permanent = vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES;
        if card_types.len() == permanent.len()
            && permanent
                .iter()
                .all(|name| card_types.iter().any(|card| card == name))
        {
            return Some(Choice::ZonePermanentCards {
                zone,
                required_subtypes: Vec::new(),
            });
        }
        return Some(Choice::SourceControllerZoneCardTypes { zone, card_types });
    }
    Some(Choice::SourceControllerZoneCardsWithAnySubtype {
        zone,
        subtypes: parts.iter().map(hand_subtype).collect::<Option<Vec<_>>>()?,
    })
}

fn hand_subtype(filter: &ObjectFilter) -> Option<String> {
    let ObjectFilter::Subtype(kind) = filter else {
        return None;
    };
    if matches!(kind, oracle_ir_grammar::model::mtg_types::SubType::Lesson) {
        Some("Lesson".to_owned())
    } else {
        vocabulary::permanent_subtype_name(kind).map(str::to_owned)
    }
}

fn qualified_hand_card(parts: &[ObjectFilter]) -> Option<crate::TargetSpecPredicate> {
    use crate::TargetSpecPredicate as Choice;
    use oracle_ir_grammar::model::mtg_types::SuperType;
    let ([ObjectFilter::CardType(kind), qualifier] | [qualifier, ObjectFilter::CardType(kind)]) =
        parts
    else {
        return None;
    };
    let zone = crate::AbilityZone::Library;
    let card_types = vec![vocabulary::permanent_type(kind)?];
    if let ObjectFilter::Property {
        property: ir::Property::ManaValue,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::Constant(n),
            },
    } = qualifier
    {
        return Some(Choice::SourceControllerZoneCardsWithTypesAndManaValue {
            zone,
            card_types,
            maximum_mana_value: u32::try_from(*n).ok()?,
        });
    }
    let (required_supertypes, required_subtypes) = if let ObjectFilter::Supertype(
        kind @ (SuperType::Basic | SuperType::Legendary),
    ) = qualifier
    {
        (
            vec![search_quality::supertype(kind).oracle_name().to_owned()],
            Vec::new(),
        )
    } else {
        (Vec::new(), vec![hand_subtype(qualifier)?])
    };
    Some(Choice::ZoneCards {
        zone,
        card_types,
        required_supertypes,
        required_subtypes,
    })
}
