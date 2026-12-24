//! A land's controller may have to choose a new host for its Aura.
//! Keep the destruction, the controller observation and the selected
//! result together until the engine can resume the choice (608.2d).

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::attached_destroy_damage_program as program;
use vizier_rules::ValueType;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};

#[derive(Clone, Copy, Debug)]
pub(super) enum Reattachment {
    Destroyed,
    Choosing { damage: Option<i64> },
    Selected { result: u32, damage: Option<i64> },
    Attached,
}

pub(super) fn controller(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::ControllerOf(object) if matches!(object.as_ref(), ir::ObjectRef::EventSubject))
}

pub(super) fn optional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    body: &ir::Program,
) -> Lowered<()> {
    scope.reattachment = Some(Reattachment::Choosing { damage: None });
    lowering.field("body", |lowering| {
        super::body::lower_program(lowering, scope, body)
    })?;
    if matches!(scope.reattachment, Some(Reattachment::Attached)) {
        Ok(())
    } else {
        Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("optional attachment"),
        ))
    }
}

/// The source's enchant restriction narrows the lands that can be chosen.
/// The selection may be empty only when no legal land exists.
pub(super) fn select(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    choice: &super::choose::Choice<'_>,
    damage: Option<i64>,
) -> Lowered<()> {
    if let Some(result) = scope.result
        && controller(choice.player)
        && matches!(choice.count, ir::Count::AsManyAsCan(ir::Expr::Constant(1)))
        && matches!(
            choice.objects,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::CardType(CardType::Land),
            }
        )
    {
        scope.reattachment = Some(Reattachment::Selected { result, damage });
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Slot("new land selection"),
    ))
}

pub(super) fn attach(
    lowering: &mut Lowering,
    scope: &mut Scope,
    host: &ir::ObjectRef,
    result: u32,
    damage: Option<i64>,
) -> Lowered<()> {
    if !scope.final_step || !super::objects::after_singleton(host, result) {
        return Err(lowering.refuse("ObjectRef", host, NodeCapability::Binding("selected host")));
    }
    // The two existing continuation contracts differ in when they query
    // the controller. The mandatory choice uses the pre-destruction value
    // for both damage and selection. The optional choice queries afterward.
    let program = match damage {
        Some(amount) => program::build(amount, true),
        None => program::destroy_then_optional_reattach(),
    };
    scope.emitter.parameter(ValueType::Object); // the Aura
    scope.emitter.parameter(ValueType::Object); // the host when it became tapped
    if !scope.emitter.emit_sole_program(program) {
        return Err(lowering.refuse(
            "ObjectRef",
            host,
            NodeCapability::Slot("attachment continuation"),
        ));
    }
    scope.reattachment = Some(Reattachment::Attached);
    Ok(())
}

/// A pending host choice must reach the attach instruction in its own
/// scope. No independent operation can share this continuation.
pub(super) fn complete(
    lowering: &mut Lowering,
    scope: &Scope,
    program: &ir::Program,
) -> Lowered<bool> {
    if scope.reattachment.is_none() {
        return Ok((program.instructions.len() == 1
            || scope
                .target_reattachment
                .is_some_and(|choice| choice.attached))
            && scope.emitter.is_sole_program());
    }
    if matches!(scope.reattachment, Some(Reattachment::Attached)) && scope.emitter.is_sole_program()
    {
        return Ok(true);
    }
    Err(lowering.refuse(
        "Program",
        program,
        NodeCapability::Binding("attachment continuation"),
    ))
}

/// A resolution choice whose domain excludes the Aura's current host.
#[derive(Clone, Copy, Debug)]
pub(super) struct TargetChoice {
    result: u32,
    same_type: bool,
    attached: bool,
}

fn target_aura(object: &ir::ObjectRef) -> bool {
    matches!(
        object,
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

fn original_host(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(aura) if target_aura(aura))
}

pub(super) fn target_choice(
    scope: &Scope,
    choice: &super::choose::Choice<'_>,
) -> Option<TargetChoice> {
    use ir::ObjectFilter as F;
    if !matches!(
        scope.resolution,
        super::bindings::Resolution::Spell | super::bindings::Resolution::Activated
    ) || scope.final_step
        || !scope.emitter.body_is_empty()
        || scope.target_reattachment.is_some()
        || !matches!(choice.player, ir::PlayerRef::AbilityController)
        || !matches!(choice.count, ir::Count::AsManyAsCan(ir::Expr::Constant(1)))
        || !choice.constraints.is_empty()
    {
        return None;
    }
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: F::AllOf(filters),
    } = choice.objects
    else {
        return None;
    };
    let [types, F::Not(old), rest @ ..] = filters.as_slice() else {
        return None;
    };
    if !matches!(old.as_ref(), F::SameObject(host) if original_host(host)) {
        return None;
    }
    let same_type = if matches!(types, F::CardType(CardType::Creature))
        && rest.is_empty()
        && scope.resolution == super::bindings::Resolution::Activated
    {
        false
    } else if let (F::AnyOf(kinds), [F::SharesTypeFrom { types, with }]) = (types, rest) {
        if scope.resolution != super::bindings::Resolution::Spell
            || !matches!(
                kinds.as_slice(),
                [F::CardType(CardType::Creature), F::CardType(CardType::Land)]
            )
            || !matches!(types.as_slice(), [CardType::Creature, CardType::Land])
            || !original_host(with)
        {
            return None;
        }
        true
    } else {
        return None;
    };
    Some(TargetChoice {
        result: scope.result?,
        same_type,
        attached: false,
    })
}

pub(super) fn attach_target(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    attachments: &ir::ObjectSet,
    host: &ir::ObjectRef,
    mut choice: TargetChoice,
) -> Lowered<()> {
    if choice.attached
        || !scope.final_step
        || !matches!(attachments, ir::ObjectSet::One(aura) if target_aura(aura))
        || !super::objects::after_singleton(host, choice.result)
        || !scope.emitter.target_aura_reattachment()
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("selected Aura host"),
        ));
    }
    let types = if choice.same_type {
        vec![crate::PermanentType::Creature, crate::PermanentType::Land]
    } else {
        vec![crate::PermanentType::Creature]
    };
    scope.object_choice = Some(crate::ResolutionObjectChoiceSpec {
        predicate: crate::TargetSpecPredicate::PermanentTypes(types),
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 1,
        maximum: 1,
        reveal: false,
    });
    choice.attached = true;
    scope.target_reattachment = Some(choice);
    Ok(())
}

pub(super) fn check_target(
    lowering: &mut Lowering,
    scope: &Scope,
    program: &ir::Program,
    targets: &[crate::TargetSpec],
) -> Lowered<()> {
    let Some(choice) = scope.target_reattachment else {
        return Ok(());
    };
    let types = if choice.same_type {
        vec![crate::PermanentType::Creature, crate::PermanentType::Land]
    } else {
        vec![crate::PermanentType::Creature]
    };
    if choice.attached
        && matches!(targets, [target]
        if target.minimum == 1 && target.maximum == 1 && target.distinct
            && target.count_binding == crate::TargetCountBinding::Fixed
            && target.chooser == crate::TargetChooser::AbilityController
            && matches!(&target.predicate, crate::TargetSpecPredicate::PermanentAttachedToTypes { required_subtypes, attached_to_types }
                if required_subtypes.as_slice() == ["Aura"] && *attached_to_types == types))
    {
        return Ok(());
    }
    Err(lowering.refuse(
        "Program",
        program,
        NodeCapability::Binding("Aura target and host choice"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    #[test]
    fn targeted_aura_reattachment_lowers_choice_and_action() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (kind, text, types) in [
            (
                "Artifact",
                "{4}, {T}: Attach target Aura attached to a creature to another creature.",
                vec![crate::PermanentType::Creature],
            ),
            (
                "Instant",
                "Attach target Aura attached to a creature or land to another permanent of that type.",
                vec![crate::PermanentType::Creature, crate::PermanentType::Land],
            ),
        ] {
            let source = crate::oracle_node::tests::probe_source(kind, text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{text}: {:?}",
                compiler.audit_nodes(&source)
            );
            let card = result.unwrap();
            let ability = &card.abilities[0];
            assert_eq!(
                ability.program,
                vizier_content_magic::aura_reattachment::program()
            );
            let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
            assert_eq!(
                choice.predicate,
                crate::TargetSpecPredicate::PermanentTypes(types)
            );
            assert_eq!((choice.minimum, choice.maximum), (1, 1));
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }

    #[test]
    fn target_choice_refuses_wrong_chooser_or_count() {
        let objects: ir::ObjectSet = serde_json::from_value(serde_json::json!({"kind":"Zone","args":{
            "scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},
                {"kind":"Not","args":{"kind":"SameObject","args":{"kind":"AttachedTo","args":{"kind":"Target","args":{"slot":0,"index":0}}}}}
            ]}}})).unwrap();
        let scope = Scope {
            resolution: super::super::bindings::Resolution::Activated,
            result: Some(0),
            ..Scope::default()
        };
        let player = ir::PlayerRef::AbilityController;
        let count = ir::Count::Exactly(ir::Expr::Constant(1));
        let choice = super::super::choose::Choice {
            player: &player,
            objects: &objects,
            count: &count,
            constraints: &[],
        };
        assert!(target_choice(&scope, &choice).is_none());
    }
}
