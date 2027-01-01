//! Player-rule permissions from the affected player's graveyard.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{Program, RestrictionKind};

use super::super::mechanic_cast::AlternativeCast;

/// The reference names a procedure, while the face binder resolves its cost.
pub(super) fn source_alternative(rule: &ir::PlayerRule) -> Option<AlternativeCast> {
    let ir::PlayerRule::PlayPermission {
        cards: ir::ObjectSet::One(ir::ObjectRef::Source),
        origins,
        action: ir::CardPlayAction::CastSpell,
        filter: ir::ObjectFilter::Any,
        terms: Some(terms),
        cast_effects: None,
        counter_payment: None,
    } = rule
    else {
        return None;
    };
    if origins.0.as_slice() != [ir::EventZone::Graveyard] {
        return None;
    }
    let ir::PlayTerms {
        cost: ir::PlayCost::Using(keyword),
        limit: None,
        during: None,
        spend_as: None,
        into_exile: false,
        condition: None,
        effects,
        flash: false,
        may_look: false,
        then: None,
        face_down: None,
        cast_filter: None,
    } = terms.as_ref()
    else {
        return None;
    };
    if !effects.is_empty() {
        return None;
    }
    if let ir::CostedKeyword::Mutate = keyword {
        Some(AlternativeCast::Mutate)
    } else if let ir::CostedKeyword::Blitz = keyword {
        Some(AlternativeCast::Blitz)
    } else if let ir::CostedKeyword::Warp = keyword {
        Some(AlternativeCast::Warp)
    } else {
        None
    }
}

/// The land action itself supplies the land type even when a filter is Any.
/// All other operands must agree with the runtime permission's scope.
pub(super) fn lower(rule: &ir::PlayerRule) -> Option<Program> {
    if let Some(maximum) = own_turn_permanent_cast(rule) {
        return Some(vizier_rules::graveyard_cast_permission::program(maximum));
    }
    let ir::PlayerRule::PlayPermission {
        cards,
        origins,
        action: ir::CardPlayAction::PlayLand,
        filter,
        terms: None,
        cast_effects: None,
        counter_payment: None,
    } = rule
    else {
        return None;
    };
    if origins.0.as_slice() != [ir::EventZone::Graveyard] || !land_or_any(filter) {
        return None;
    }
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::Affected),
                zone: ir::EventZone::Graveyard,
            },
        kind: ir::ObjectKind::Card,
        filter: selection_filter,
    } = cards
    else {
        return None;
    };
    if !land_or_any(selection_filter) {
        return None;
    }
    Some(crate::compiler_effects::constant_restriction_program(
        Vec::new(),
        RestrictionKind::PlayLandsFromGraveyard,
    ))
}

fn land_or_any(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::Any | ir::ObjectFilter::CardType(CardType::Land)
    )
}

/// The existing cast permission has a fixed once-per-own-turn normal-cost
/// contract. Only admit operands exactly represented by that contract.
fn own_turn_permanent_cast(rule: &ir::PlayerRule) -> Option<u16> {
    let ir::PlayerRule::PlayPermission {
        cards:
            ir::ObjectSet::Zone {
                scope:
                    ir::ZoneScope::Players {
                        players: ir::PlayerSet::One(ir::PlayerRef::Affected),
                        zone: ir::EventZone::Graveyard,
                    },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            },
        origins,
        action: ir::CardPlayAction::CastSpell,
        filter: ir::ObjectFilter::AllOf(filters),
        terms: Some(terms),
        cast_effects: None,
        counter_payment: None,
    } = rule
    else {
        return None;
    };
    if origins.0.as_slice() != [ir::EventZone::Graveyard] {
        return None;
    }
    let ir::PlayTerms {
        limit: Some(ir::PlayLimit::EachTurn(1)),
        during: Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        cost: ir::PlayCost::Normal,
        spend_as: None,
        into_exile: false,
        condition: None,
        effects,
        flash: false,
        may_look: false,
        then: None,
        face_down: None,
        cast_filter: None,
    } = terms.as_ref()
    else {
        return None;
    };
    if !effects.is_empty() || filters.len() != 2 {
        return None;
    }
    let mut types_found = false;
    let mut maximum = None;
    for filter in filters {
        if let ir::ObjectFilter::AnyOf(types) = filter {
            let permanent = [
                CardType::Artifact,
                CardType::Battle,
                CardType::Creature,
                CardType::Enchantment,
                CardType::Land,
                CardType::Planeswalker,
            ];
            if types_found
                || types.len() != permanent.len()
                || !permanent.iter().all(|required| {
                    types.iter().any(|item| {
                        matches!(item, ir::ObjectFilter::CardType(actual)
                    if std::mem::discriminant(actual) == std::mem::discriminant(required))
                    })
                })
            {
                return None;
            }
            types_found = true;
        } else if let ir::ObjectFilter::Property {
            property: ir::Property::ManaValue,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::LessOrEqual,
                    value: ir::Expr::Constant(value),
                },
        } = filter
        {
            if maximum.is_some() {
                return None;
            }
            maximum = Some(u16::try_from(*value).ok()?);
        } else {
            return None;
        }
    }
    if types_found { maximum } else { None }
}

/// A face binding, rather than a static restriction program, owns this
/// permission. Keep its typed operands available to that binding hook.
pub(super) fn source_discard_cast(
    rule: &ir::PlayerRule,
) -> Option<vizier_content_magic::GraveyardDiscard> {
    let ir::PlayerRule::PlayPermission {
        cards: ir::ObjectSet::One(ir::ObjectRef::Source),
        origins,
        action: ir::CardPlayAction::CastSpell,
        filter: ir::ObjectFilter::Any,
        terms: Some(terms),
        cast_effects: None,
        counter_payment: None,
    } = rule
    else {
        return None;
    };
    if origins.0.as_slice() != [ir::EventZone::Graveyard] {
        return None;
    }
    let ir::PlayTerms {
        cost: ir::PlayCost::Additional(ir::Operand::Cost(cost)),
        limit: None,
        during: None,
        spend_as: None,
        into_exile: false,
        condition: None,
        effects,
        flash: false,
        may_look: false,
        then: None,
        face_down: None,
        cast_filter: None,
    } = terms.as_ref()
    else {
        return None;
    };
    if !effects.is_empty() {
        return None;
    }
    let [
        ir::CostPart::Discard {
            count: ir::Expr::Constant(count),
            filter: ir::ObjectFilter::Any,
            random: false,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    match count {
        1 => Some(vizier_content_magic::GraveyardDiscard::One),
        2 => Some(vizier_content_magic::GraveyardDiscard::Two),
        _ => None,
    }
}
