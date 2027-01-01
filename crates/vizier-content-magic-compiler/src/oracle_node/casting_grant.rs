//! A casting keyword that a rule or an effect gives to a card (rules 113.6
//! and 702.1). The granted ability is a static ability of the card that the
//! casting owner of the engine reads from the card's abilities, so that
//! losing all abilities removes it (rule 613.1f).

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::attachment::GrantedAbility;
use super::frame::NodeAbility;
use super::static_ability::NodeStatic;
use crate::{AbilityZone, GrantedCasting, RulesTextToken, SourceDisplay, SourceToken};

/// The cost "equal to its mana cost" (rule 118.9).
pub(super) fn own_mana_cost(cost: &ir::Cost) -> bool {
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::ManaCostOf(ir::ObjectRef::Source)]
    )
}

/// An escape cost specifies mana and a number of other cards of the
/// graveyard to exile (rule 702.138a).
fn escape(cost: &ir::Cost) -> Option<GrantedCasting> {
    let [
        price,
        ir::CostPart::Move {
            selections,
            destination,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let (ir::ObjectFilter::Not(excluded), exile_count) =
        super::cost::graveyard_exile(selections, destination)?
    else {
        return None;
    };
    if exile_count == 0
        || !matches!(
            excluded.as_ref(),
            ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
        )
    {
        return None;
    }
    if matches!(price, ir::CostPart::ManaCostOf(ir::ObjectRef::Source)) {
        return Some(GrantedCasting::Escape { exile_count });
    }
    let ir::CostPart::Mana(symbols) = price else {
        return None;
    };
    let [
        ir::ManaSymbol::Generic(generic),
        ir::ManaSymbol::Color(color),
    ] = symbols.as_slice()
    else {
        return None;
    };
    Some(GrantedCasting::FixedEscape {
        generic: *generic,
        kind: super::vocabulary::fixed_mana_kind(color)?,
        exile_count,
    })
}

/// The flashback that a grant states: the printed permission of rule
/// 702.34a with the card's own mana cost.
fn flashback(rule: &ir::CastingRule) -> Option<GrantedCasting> {
    use ir::ObjectFilter::CardType as Type;
    let ir::CastingRule::Permission {
        origin: ir::CastingOrigin::Flashback,
        player: ir::PlayerRef::OwnerOf(source),
        from:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::OwnerOf(owned)),
                zone: ir::EventZone::Graveyard,
            },
        require: ir::ObjectFilter::AnyOf(types),
        cost,
        leave_stack: Some(ir::Destination::Exile),
    } = rule
    else {
        return None;
    };
    (matches!(source.as_ref(), ir::ObjectRef::Source)
        && matches!(owned.as_ref(), ir::ObjectRef::Source)
        && matches!(
            types.as_slice(),
            [Type(CardType::Instant), Type(CardType::Sorcery)]
                | [Type(CardType::Sorcery), Type(CardType::Instant)]
        )
        && own_mana_cost(cost))
    .then_some(GrantedCasting::Flashback)
}

/// The casting ability that the granted `ability` is, when it is one that the
/// casting owner reads.
pub(super) fn read(ability: &ir::Ability) -> Option<GrantedCasting> {
    if let ir::Ability::WithPresentation { ability, .. } = ability {
        return read(ability);
    }
    if let ir::Ability::Casting(rule) = ability {
        return flashback(rule);
    }
    let ir::Ability::Mechanic {
        mechanic,
        cost,
        amount: None,
        filter: None,
    } = ability
    else {
        return None;
    };
    if matches!(mechanic, ir::Mechanic::Retrace) {
        return cost.is_none().then_some(GrantedCasting::Retrace);
    }
    if matches!(mechanic, ir::Mechanic::JumpStart) {
        return cost.is_none().then_some(GrantedCasting::JumpStart);
    }
    let cost = cost.as_ref()?;
    // "The flashback cost is equal to its mana cost."
    if matches!(mechanic, ir::Mechanic::Flashback) {
        return own_mana_cost(cost).then_some(GrantedCasting::Flashback);
    }
    if matches!(mechanic, ir::Mechanic::Mayhem) {
        return own_mana_cost(cost).then_some(GrantedCasting::Mayhem);
    }
    if matches!(mechanic, ir::Mechanic::Harmonize) {
        return own_mana_cost(cost).then_some(GrantedCasting::Harmonize);
    }
    if matches!(mechanic, ir::Mechanic::Escape) {
        return escape(cost);
    }
    None
}

/// The static ability that `grant` is. It functions in the graveyard.
pub(super) fn ability(grant: GrantedCasting) -> GrantedAbility {
    GrantedAbility {
        ability: NodeAbility::Static(NodeStatic {
            contribution: None,
            effects: Vec::new(),
            program: grant.program(),
            zones: Some(vec![AbilityZone::Graveyard]),
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }),
        display: Some(SourceDisplay {
            tokens: vec![SourceToken::Fixed(RulesTextToken::Text(
                grant.keyword_name().to_owned(),
            ))],
        }),
        keyword: true,
        joined: false,
    }
}

/// Whether `ability` is a granted casting ability.
pub(super) fn is_casting(ability: &NodeAbility) -> bool {
    matches!(ability, NodeAbility::Static(node) if node.program.operations.iter().any(
        |operation| matches!(
            operation,
            vizier_rules::Operation::EmitRestriction {
                kind: vizier_rules::RestrictionKind::CastingAbility,
                ..
            }
        )
    ))
}
