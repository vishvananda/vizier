//! "You may spend mana as though it were mana of any color to activate this
//! creature's abilities" (rule 609.4b). The permission is of the source: a
//! payment for one of its activated abilities reads it.
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{OWN_ABILITY_ANY_PLAYER, OWN_ABILITY_ANY_TYPE, OWN_ABILITY_EXCEPT_MANA};
use vizier_rules::Program;

use super::context::Lowering;
use super::vocabulary;

/// The program of the permission that `spend` states. `limits` holds the
/// bits of the abilities and the players that it is for.
pub(super) fn program(spend: &ir::SpendAs, limits: i64) -> Option<Program> {
    let (actual, any_type) = match spend {
        ir::SpendAs::AnyColor => (None, false),
        ir::SpendAs::AnyType => (None, true),
        ir::SpendAs::ColorlessAsAnyColor => (Some(crate::ManaKind::Colorless), false),
        ir::SpendAs::ColorAsAnyColor(color) => (Some(kind(color)?), false),
        // A payment does not keep which mana came from a snow source.
        ir::SpendAs::SnowAsAnyColor => return None,
    };
    let bits = if any_type {
        limits | OWN_ABILITY_ANY_TYPE
    } else {
        limits
    };
    Some(crate::compiler_static::static_own_ability_mana_program(
        actual, bits,
    ))
}

fn kind(color: &ir::ManaColor) -> Option<crate::ManaKind> {
    Some(match vocabulary::fixed_color(color)? {
        crate::ManaColor::White => crate::ManaKind::White,
        crate::ManaColor::Blue => crate::ManaKind::Blue,
        crate::ManaColor::Black => crate::ManaKind::Black,
        crate::ManaColor::Red => crate::ManaKind::Red,
        crate::ManaColor::Green => crate::ManaKind::Green,
        crate::ManaColor::Colorless => crate::ManaKind::Colorless,
    })
}

/// The player rule of a permission for the abilities of the source. Only the
/// source's controller activates them (rule 602.2).
pub(super) fn rule(
    lowering: &Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
) -> Option<Program> {
    let players = if let ir::PlayerSet::All = players {
        OWN_ABILITY_ANY_PLAYER
    } else if let ir::PlayerSet::One(ir::PlayerRef::AbilityController) = players {
        0
    } else {
        return None;
    };
    let on_battlefield = matches!(
        lowering.zones.as_deref(),
        None | Some([crate::AbilityZone::Battlefield])
    );
    if !on_battlefield {
        return None;
    }
    if let ir::PlayerRule::SpendManaAs {
        spend_as,
        on: ir::ManaPayment::Abilities(abilities),
    } = rule
    {
        program(spend_as, players | except_mana(abilities)?)
    } else if let ir::PlayerRule::SpendColorAs {
        color,
        as_color: None,
        on: ir::ManaPayment::Abilities(abilities),
        others_colorless: false,
    } = rule
    {
        program(
            &ir::SpendAs::ColorAsAnyColor(color.clone()),
            players | except_mana(abilities)?,
        )
    } else {
        None
    }
}

/// The limit of a filter that names the abilities of the source.
fn except_mana(abilities: &ir::ObjectFilter) -> Option<i64> {
    let own = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::AbilityOf(holder)
            if matches!(holder.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))
    };
    let not_mana = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::OnStack(ir::StackTrait::Mana)))
    };
    if own(abilities) {
        return Some(0);
    }
    let ir::ObjectFilter::AllOf(parts) = abilities else {
        return None;
    };
    matches!(parts.as_slice(), [first, second]
        if own(first) && not_mana(second) || not_mana(first) && own(second))
    .then_some(OWN_ABILITY_EXCEPT_MANA)
}
