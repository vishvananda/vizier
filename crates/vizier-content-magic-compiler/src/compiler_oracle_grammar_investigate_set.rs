//! Ordered investigate and selected-set effects from ordinary spell grammar.
use super::super::{Lowered, unannounced};
use crate::{AbilityAst, EffectSpec};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(super) fn lower(
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
) -> Option<Lowered> {
    use ir::{
        Change, Duration, EffectEvaluation, EffectSubjects, EventZone, Expr, Instruction,
        KeywordAction, ObjectKeywordAction, ObjectKind, ObjectRef, ObjectSet, Operation, PlayerRef,
        PlayerSet, ZoneScope,
    };
    if !unannounced(announcement) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::Keyword {
                    actor: PlayerSet::One(PlayerRef::AbilityController),
                    action: KeywordAction::Investigate { times: None },
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected:
                        EffectSubjects::Objects(ObjectSet::Zone {
                            kind: ObjectKind::Permanent,
                            scope: ZoneScope::Shared(EventZone::Battlefield),
                            filter,
                        }),
                    changes,
                    duration: Duration::EndOfTurn,
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::KeywordEach {
                    actor: PlayerSet::One(PlayerRef::AbilityController),
                    action: ObjectKeywordAction::Unsuspect,
                    objects:
                        ObjectSet::Zone {
                            kind: ObjectKind::Permanent,
                            scope: ZoneScope::Shared(EventZone::Battlefield),
                            filter: removed,
                        },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !opponent_creatures(filter)
        || !opponent_creatures(removed)
        || !matches!(
            changes.as_slice(),
            [Change::Pump {
                power: Expr::Constant(_),
                toughness: Expr::Constant(_)
            }]
        )
    {
        return None;
    }
    let (AbilityAst::SpellEffects(mut spell), _, _) =
        super::global_pump::global_pump(filter, changes)?
    else {
        return None;
    };
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
            selection, ..
        }),
    ] = spell.effects.as_slice()
    else {
        return None;
    };
    let selector = selection.selector.clone()?;
    spell
        .effects
        .insert(0, crate::compiler_investigate::effect());
    spell
        .effects
        .push(crate::compiler_suspect::unsuspect_set(selector));
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.ordered_object_set_effects",
        if reminder {
            "object.investigate_ordered_set_effects.reminder"
        } else {
            "object.investigate_ordered_set_effects"
        },
    ))
}

// Each clause must select the same known battlefield creature domain. This
// checks semantics rather than requiring equality on the external AST.
fn opponent_creatures(filter: &ir::ObjectFilter) -> bool {
    use ir::{ObjectFilter, PlayerRef, PlayerSet};
    let ObjectFilter::AllOf(filters) = filter else {
        return false;
    };
    filters.len() == 2
        && filters
            .iter()
            .any(|f| matches!(f, ObjectFilter::CardType(CardType::Creature)))
        && filters.iter().any(|f| {
            matches!(
                f,
                ObjectFilter::ControlledBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
            )
        })
}
