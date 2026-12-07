//! Spell-wide Flash timing permission with its printed EOT boundary.

use oracle_ir_grammar::model::ir;

use crate::{EffectDuration, EffectRecipient, EffectSpec, ability_spec::spell_effects};

use super::{Lowered, branches, unannounced};

pub(super) fn lower(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Change, Duration, EffectEvaluation, EffectSubjects, Instruction, ObjectFilter, ObjectRef,
        Operation, PlayerRef, PlayerRule, PlayerSet, SpellTiming,
    };

    if !unannounced(announcement) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Players(PlayerSet::One(PlayerRef::AbilityController)),
                    changes,
                    duration: Duration::EndOfTurn,
                    evaluation: EffectEvaluation::LiveObjects,
                },
            ..
        },
        Instruction::Effect {
            operation: draw, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        Change::PlayerRule(PlayerRule::SpellTiming {
            spells: ObjectFilter::Any,
            timing: SpellTiming::Flash,
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    let count = branches::draw_count(draw)?;
    Some((
        spell_effects(
            Vec::new(),
            vec![
                EffectSpec::CreateRuleEffect {
                    rule: vizier_rules::CapturedRuleKind::CastSpellsAsThoughFlash,
                    recipient: EffectRecipient::AbilityController,
                    duration: EffectDuration::UntilEndOfTurn,
                },
                EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: crate::NumberExpr::Constant(i64::from(count)),
                    recipient: EffectRecipient::AbilityController,
                }),
            ],
            None,
        ),
        "spell.cast_spells_as_though_flash_this_turn",
        "casting.flash_until_end_of_turn",
    ))
}
