//! Bind the draw-specific static rules from the live restriction inventory.

use vizier_content_magic::{ProgramId, StaticRestriction};
use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, query::RulesQuery};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DrawRuleKind {
    RevealCreature,
    RevealWithLifePayment(i64),
    SkipDrawStep,
    OptionalSkipWithAttackRestriction,
    OptionalTurnDrawWithLifeGain(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DrawRule {
    pub source: ObjectId,
    pub program: ProgramId,
    pub kind: DrawRuleKind,
}

/// A rule's applicability is independent of the revealed card or a potential
/// payer's ability to pay. Those facts are read when applying the rule.
pub(super) fn live(query: RulesQuery<'_>, player: PlayerId) -> Result<Vec<DrawRule>, EngineFault> {
    let mut rules = Vec::new();
    for restriction in query.live_static_restrictions()? {
        let kind = match restriction.restriction {
            StaticRestriction::ReplaceDrawWithRevealTopCreature => DrawRuleKind::RevealCreature,
            StaticRestriction::RevealedDrawDeniableForLife { life } => {
                DrawRuleKind::RevealWithLifePayment(life)
            }
            StaticRestriction::SkipDrawDuringDrawStep => DrawRuleKind::SkipDrawStep,
            StaticRestriction::OptionalSkipDrawDuringDrawStep => {
                DrawRuleKind::OptionalSkipWithAttackRestriction
            }
            StaticRestriction::OptionalSkipDrawStepGainLife { life } => {
                DrawRuleKind::OptionalTurnDrawWithLifeGain(life)
            }
            _ => continue,
        };
        if !matches!(kind, DrawRuleKind::RevealWithLifePayment(_))
            && query.controller(restriction.source) != Some(player)
        {
            continue;
        }
        rules.push(DrawRule {
            source: restriction.source,
            program: restriction.program,
            kind,
        });
    }
    rules.sort_unstable_by_key(|rule| (rule.source, rule.program));
    Ok(rules)
}
