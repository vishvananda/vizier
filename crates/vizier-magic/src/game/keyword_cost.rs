//! The static rules that change a keyword cost: flashback, dash and buyback.
//! Such a rule changes the keyword cost itself, before the total of rule
//! 601.2f is made. So its reductions take at most the generic mana that the
//! keyword cost holds (rule 118.7c) and none of a tax or of another addition.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{CostExprId, StaticGenericCostModification};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{KeywordCast, SpellChange};

use super::MagicEngine;
use super::in_flight::InFlightSubject;
use super::spell_change::AWAITED_SPELL_CHANGE;
use crate::state::{CastMethod, DashCost, ManaRequirement, RulesSource, StackChoices};

const SOURCE: RulesSource = RulesSource::Rule(AWAITED_SPELL_CHANGE);

/// The keyword cost of this kind that the cast of `object` pays, if it pays
/// one.
fn paid(
    engine: &MagicEngine,
    object: ObjectId,
    caster: PlayerId,
    choices: &StackChoices,
    cast: KeywordCast,
) -> Option<CostExprId> {
    match cast {
        KeywordCast::Flashback => {
            if let Some(id) = choices.offered {
                let face = engine.pack.default_face(engine.card_definition(object)?)?;
                return super::casting_abilities::named_flashback(&engine.pack, face, id);
            }
            // Before the spell is announced, the card in the graveyard says
            // which cost a cast of it pays.
            let flashback = engine.rules_query().stack_spell(object).map_or_else(
                || super::flashback::can_cast(engine, object, caster),
                |spell| spell.cast_via == CastMethod::Alternative(super::flashback::FLASHBACK_CAST),
            );
            if !flashback {
                return None;
            }
            super::flashback::cost_id(engine, object, caster).or_else(|| {
                let definition = engine.card_definition(object)?;
                engine.pack.default_face(definition)?.flashback_cost
            })
        }
        KeywordCast::Dash => (choices.dashed == DashCost::Paid)
            .then(|| super::dash::cost(engine, object))?
            .map(|(cost, _)| cost),
        KeywordCast::Buyback => choices
            .buyback_paid
            .then(|| engine.buyback_cost(InFlightSubject::Cast(object)))?
            .map(|buyback| buyback.mana_cost),
    }
}

/// The generic mana of a cost. Where the cost can be paid in several ways,
/// the way with the least generic mana counts.
fn generic(engine: &MagicEngine, cost: CostExprId, choices: &StackChoices) -> u32 {
    let Some(options) = engine
        .pack
        .locked_cost_options(cost, &choices.variables, false)
    else {
        return 0;
    };
    options
        .iter()
        .map(|option| {
            option
                .iter()
                .map(|requirement| {
                    if let ManaRequirement::Generic(amount) = requirement {
                        u32::try_from(amount.get()).unwrap_or(0)
                    } else {
                        0
                    }
                })
                .sum()
        })
        .min()
        .unwrap_or(0)
}

/// Add to `matched` what the keyword cost changes among `changes` do to the
/// cost of the spell that `caster` casts. Increases apply before reductions.
pub(super) fn modifications(
    engine: &MagicEngine,
    object: ObjectId,
    caster: PlayerId,
    choices: &StackChoices,
    changes: &[SpellChange],
    matched: &mut Vec<(RulesSource, StaticGenericCostModification)>,
) {
    for kind in [
        KeywordCast::Flashback,
        KeywordCast::Dash,
        KeywordCast::Buyback,
    ] {
        let of_kind = |raise: bool| {
            changes.iter().filter_map(move |change| {
                if let SpellChange::KeywordCost {
                    cast,
                    increase,
                    amount,
                } = change
                    && *cast == kind
                    && *increase == raise
                {
                    Some(*amount)
                } else {
                    None
                }
            })
        };
        if of_kind(true).chain(of_kind(false)).next().is_none() {
            continue;
        }
        let Some(cost) = paid(engine, object, caster, choices, kind) else {
            continue;
        };
        let mut left = generic(engine, cost, choices);
        for amount in of_kind(true) {
            left = left.saturating_add(amount);
            matched.push((SOURCE, StaticGenericCostModification::Increase(amount)));
        }
        for amount in of_kind(false) {
            let amount = amount.min(left);
            left -= amount;
            if amount > 0 {
                matched.push((
                    SOURCE,
                    StaticGenericCostModification::Reduce {
                        amount,
                        minimum_total_mana: 0,
                    },
                ));
            }
        }
    }
}
