//! Detain on a single announced target or on an up-to-two target group.

use oracle_ir_grammar::model::ir;
use vizier_rules::CapturedRuleKind;

use crate::ability_spec::{one, spell_effects, step_trigger_spec, trigger_ast_with_targets};
use crate::{
    AbilityAst, CapturedRuleProcedure, CapturedRuleSelection, EffectDuration, EffectRecipient,
    EffectSpec, SourceTapCondition, TargetSpec, TriggerControllerScope, TriggerStep,
};

use super::{
    Lowered, entry_target::opponent_permanent, is_source_entry, lone_target_slot, single_operation,
    target_domain,
};

pub(super) fn spell(announcement: &ir::Announcement, operation: &ir::Operation) -> Option<Lowered> {
    let (target, effect) = detain(announcement, operation)?;
    Some((
        spell_effects(vec![target], vec![effect], None),
        "detain.target",
        "detain.target",
    ))
}

pub(super) fn trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let (target, effect) = detain(announcement, single_operation(body)?)?;
    let trigger = if is_source_entry(event) {
        let AbilityAst::TriggeredEffects { trigger, .. } =
            crate::compiler_triggers::source_entry_trigger_ast(None, None, Vec::new())
        else {
            return None;
        };
        *trigger
    } else if matches!(
        event,
        ir::EventSpec::Turn {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            point: ir::TurnPoint::UpkeepBegins,
        }
    ) {
        step_trigger_spec(
            TriggerStep::Upkeep,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Any,
        )
    } else {
        return None;
    };
    Some((
        trigger_ast_with_targets(trigger, vec![target], vec![effect]),
        "detain.target",
        "detain.target",
    ))
}

fn detain(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<(TargetSpec, EffectSpec)> {
    use ir::{Count, Expr::Constant, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet};

    let target = lone_target_slot(announcement)?;
    (target.players.is_none()
        && target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        ))
    .then_some(())?;
    let mut spec = one(opponent_permanent(&target.filter)?);
    let rule = CapturedRuleKind::Detain;
    let duration = EffectDuration::Permanent;
    let effect = match (&target.count, operation) {
        (
            Count::Exactly(Constant(1)),
            Operation::Keyword {
                actor: PlayerSet::One(PlayerRef::AbilityController),
                action:
                    ir::KeywordAction::Detain {
                        object:
                            ObjectRef::Target {
                                slot: ir::TargetSlot(0),
                                index: 0,
                            },
                    },
            },
        ) => EffectSpec::CreateRuleEffect {
            rule,
            recipient: EffectRecipient::Target,
            duration,
        },
        (
            Count::UpTo(Constant(2)),
            Operation::KeywordEach {
                actor: PlayerSet::One(PlayerRef::AbilityController),
                action: ir::ObjectKeywordAction::Detain,
                objects: ObjectSet::Targets(ir::TargetSlot(0)),
            },
        ) => {
            spec.minimum = 0;
            spec.maximum = 2;
            EffectSpec::ApplyCapturedRules(CapturedRuleProcedure {
                selection: CapturedRuleSelection::LegalTargetGroup { maximum: 2 },
                rules: vec![(rule, duration)],
                optional: false,
            })
        }
        _ => return None,
    };
    Some((spec, effect))
}
