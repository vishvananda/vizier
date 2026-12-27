//! Bind the draw-specific static rules from the live restriction inventory.

use vizier_content_magic::{ProgramId, StaticRestriction};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ProtectedPlayers;

use super::{EngineFault, query::RulesQuery};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DrawRuleKind {
    RevealCreature,
    RevealWithLifePayment(i64),
    SkipDrawStep,
    OptionalSkipWithAttackRestriction,
    OptionalTurnDrawWithLifeGain(i64),
    /// A body in place of the draw. The pack holds the steps of the rule's
    /// program.
    Body {
        optional: bool,
        /// The first draw of the drawing player's draw step is not watched.
        except_first: bool,
        /// Only the first such draw of a turn is watched.
        first_each_turn: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DrawRule {
    pub source: ObjectId,
    pub program: ProgramId,
    pub kind: DrawRuleKind,
    /// Which of the equal rules of this source this one is, so that each
    /// applies once to a draw (rule 614.5).
    pub ordinal: u16,
}

/// A rule's applicability is independent of the revealed card or a potential
/// payer's ability to pay. Those facts are read when applying the rule.
pub(super) fn live(query: RulesQuery<'_>, player: PlayerId) -> Result<Vec<DrawRule>, EngineFault> {
    let mut rules = Vec::new();
    for restriction in query.live_static_restrictions()?.iter() {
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
            StaticRestriction::DrawRule(ref rule) => {
                let Some(you) = restriction.you(query) else {
                    continue;
                };
                let watched = match rule.players {
                    ProtectedPlayers::Controller => you == player,
                    ProtectedPlayers::Opponents => query.players_are_opponents(you, player),
                    ProtectedPlayers::Each => true,
                    // Only a damage rule names such a player.
                    ProtectedPlayers::None
                    | ProtectedPlayers::Chosen
                    | ProtectedPlayers::Enchanted => false,
                };
                if !watched {
                    continue;
                }
                DrawRuleKind::Body {
                    optional: rule.optional,
                    except_first: rule.except_first_in_draw_step,
                    first_each_turn: rule.first_each_turn,
                }
            }
            _ => continue,
        };
        let any_player = matches!(
            kind,
            DrawRuleKind::RevealWithLifePayment(_) | DrawRuleKind::Body { .. }
        );
        if !any_player && query.controller(restriction.source) != Some(player) {
            continue;
        }
        rules.push(DrawRule {
            source: restriction.source,
            program: restriction.program,
            kind,
            ordinal: 0,
        });
    }
    rules.sort_unstable_by_key(|rule| (rule.source, rule.program));
    let mut previous = None;
    let mut ordinal = 0_u16;
    for rule in &mut rules {
        let key = (rule.source, rule.program);
        ordinal = if previous == Some(key) {
            ordinal.saturating_add(1)
        } else {
            0
        };
        previous = Some(key);
        rule.ordinal = ordinal;
    }
    Ok(rules)
}
