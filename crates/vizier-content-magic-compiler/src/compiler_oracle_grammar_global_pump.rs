//! Lower effects on battlefield creature and subtype groups.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{EffectRecipient, NumberExpr};

use super::super::{Lowered, activation, color, target_move};

pub(super) fn global_pump(filter: &ir::ObjectFilter, changes: &[ir::Change]) -> Option<Lowered> {
    use ir::Change::{GrantKeyword, Pump};
    use ir::Expr::Constant;
    if let [GrantKeyword(first), GrantKeyword(second)] = changes
        && activation::controlled_creatures(filter)
    {
        return Some(crate::compiler_temporary_pump::controlled_keyword_pair([
            super::super::super::keywords::granted_flag(first)?,
            super::super::super::keywords::granted_flag(second)?,
        ]));
    }
    let (values, keyword) = match changes {
        [
            Pump {
                power: Constant(power),
                toughness: Constant(toughness),
            },
        ] => ([*power, *toughness], None),
        [
            Pump {
                power: Constant(power),
                toughness: Constant(toughness),
            },
            GrantKeyword(keyword),
        ] => (
            [*power, *toughness],
            Some(super::super::super::keywords::granted_flag(keyword)?),
        ),
        _ => return None,
    };
    let (selector, attacking, blocking, exclude_source) =
        if let Some((selector, exclude_source)) = controlled_pump_set(filter) {
            (Some(selector), false, false, exclude_source)
        } else {
            let (selector, attacking, blocking) = global_creatures(filter)?;
            (selector, attacking, blocking, false)
        };
    Some(crate::compiler_temporary_pump::object_set_spell(
        crate::MagicCharacteristicSetSelection {
            color: None,
            attacking,
            blocking,
            exclude_source,
            selector,
            relation: crate::MagicCharacteristicSetRelation::Any,
        },
        values.map(NumberExpr::Constant),
        keyword,
    ))
}

pub(in crate::compiler::oracle_grammar) fn controlled_pump_set(
    filter: &ir::ObjectFilter,
) -> Option<(crate::ObjectSetSelector, bool)> {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    let Filter::AllOf(filters) = filter else {
        return None;
    };
    let mut selector = crate::compiler_temporary_pump::opponents_creatures_selector();
    selector.controller = Some(EffectRecipient::AbilityController);
    let controlled = |filter: &Filter| {
        matches!(
            filter,
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        )
    };
    match filters.as_slice() {
        [Filter::Subtype(kind), owner] if controlled(owner) => {
            selector.permanent_types.clear();
            selector.required_subtypes = vec![target_move::permanent_subtype(kind)?];
            Some((selector, false))
        }
        [
            Filter::CardType(CardType::Creature),
            owner,
            Filter::Not(excluded),
        ] if controlled(owner)
            && matches!(excluded.as_ref(), Filter::SameObject(ObjectRef::Source)) =>
        {
            Some((selector, true))
        }
        _ => None,
    }
}

pub(in crate::compiler::oracle_grammar) fn global_creatures(
    filter: &ir::ObjectFilter,
) -> Option<(Option<crate::ObjectSetSelector>, bool, bool)> {
    use crate::compiler_temporary_pump::color_selector;
    use ir::ObjectFilter as Filter;
    if matches!(filter, Filter::CardType(CardType::Creature)) {
        return Some((None, false, false));
    }
    let Filter::AllOf(filters) = filter else {
        return None;
    };
    match filters.as_slice() {
        [Filter::CardType(CardType::Creature), Filter::Blocking] => Some((None, false, true)),
        [Filter::CardType(CardType::Creature), Filter::Attacking] => Some((None, true, false)),
        [
            Filter::CardType(CardType::Creature),
            Filter::ControlledBy(players),
        ]
        | [
            Filter::ControlledBy(players),
            Filter::CardType(CardType::Creature),
        ] => Some((Some(creature_controller_selector(players)?), false, false)),
        [
            Filter::CardType(CardType::Creature),
            Filter::ControlledBy(players),
            role,
        ]
        | [
            Filter::CardType(CardType::Creature),
            role,
            Filter::ControlledBy(players),
        ] if matches!(role, Filter::Attacking | Filter::Blocking) => Some((
            Some(creature_controller_selector(players)?),
            matches!(role, Filter::Attacking),
            matches!(role, Filter::Blocking),
        )),
        [Filter::CardType(CardType::Creature), Filter::Color(kind)] => Some((
            Some(color_selector(color(kind)?, false, None)),
            false,
            false,
        )),
        _ => None,
    }
}

fn creature_controller_selector(players: &ir::PlayerSet) -> Option<crate::ObjectSetSelector> {
    use ir::{PlayerRef::AbilityController, PlayerSet};
    let controller = match players {
        PlayerSet::One(AbilityController) => EffectRecipient::AbilityController,
        PlayerSet::OpponentsOf(AbilityController) => EffectRecipient::OpponentsOfAbilityController,
        PlayerSet::OthersThan(AbilityController) => EffectRecipient::NotAbilityController,
        _ => return None,
    };
    let mut selector = crate::compiler_temporary_pump::opponents_creatures_selector();
    selector.controller = Some(controller);
    Some(selector)
}
