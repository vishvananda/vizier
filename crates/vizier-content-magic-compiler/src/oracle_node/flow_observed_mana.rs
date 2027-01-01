//! Optional mana rewards that depend on the snow supertype of the mana source.

use oracle_ir_grammar::model::ir;

use super::super::bindings::{self, Scope};
use super::super::context::Lowering;
use super::super::{body, mana};

/// Lower a branch in an isolated scope. Its optional and mana nodes each
/// bind their own operand; the caller consumes only the resulting fact.
fn observed_optional_reward(program: &ir::Program) -> Option<mana::ObservedManaReward> {
    let mut branch = Scope {
        observed_reward_stage: Some(bindings::ObservedRewardStage::Optional),
        ..Scope::default()
    };
    body::lower_program(&mut Lowering::default(), &mut branch, program).ok()?;
    branch.observed_reward
}

/// Compose the two independently lowered optional rewards with the snow
/// predicate. The deployed procedure accepts exactly one normal amount and
/// a second, greater snow-only choice, with one shared spending restriction.
pub(super) fn observed_snow_choice(
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
    sole: bool,
) -> bool {
    if !sole
        || !scope.whole_step
        || !matches!(
            scope.event_player,
            bindings::EventPlayer::ManaActivator { .. }
        )
        || !scope.emitter.program_is_empty()
        || !matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::EventSubject,
                filter: ir::ObjectFilter::Supertype(
                    oracle_ir_grammar::model::mtg_types::SuperType::Snow
                ),
            }
        )
    {
        return false;
    }
    let (Some(normal), Some(snow)) = (
        observed_optional_reward(otherwise),
        observed_optional_reward(then),
    ) else {
        return false;
    };
    let ([base], [first, extra]) = (normal.amounts.as_slice(), snow.amounts.as_slice()) else {
        return false;
    };
    if normal.color != snow.color
        || normal.restriction != snow.restriction
        || normal.restriction != crate::ManaSpendRestrictionSpec::cumulative_upkeep()
        || base != first
        || extra <= base
    {
        return false;
    }
    scope.snow_mana_bonus = Some(bindings::ObservedSnowBonus {
        color: normal.color,
        normal: *base,
        extra: *extra,
    });
    scope.mana_restriction = Some(normal.restriction);
    scope.optional_resolution = true;
    true
}
