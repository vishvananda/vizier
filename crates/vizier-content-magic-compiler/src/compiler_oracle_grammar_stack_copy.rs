//! Lower one targeted spell copy with optional new targets.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{EffectSpec, SpellCopySpec, TargetSpecPredicate, ability_spec};

use super::Lowered;

pub(super) fn observed_spell(
    program: &ir::Program,
    reminder: bool,
) -> Option<(EffectSpec, &'static str, &'static str)> {
    use ir::PlayerRef::AbilityController;
    let optional = super::optional_triggers::controller_optional(program);
    let ir::Operation::CopyOnStack {
        actor: ir::PlayerSet::One(AbilityController),
        object: ir::ObjectRef::EventSubject,
        card: None,
        exceptions,
        times: ir::Expr::Constant(1),
        targets: ir::NewTargets::May,
    } = super::single_operation(optional.unwrap_or(program))?
    else {
        return None;
    };
    if !exceptions.is_empty() {
        return None;
    }
    let copy = EffectSpec::CopyTargetSpell(SpellCopySpec::SourceOnce);
    let effect = if optional.is_some() {
        EffectSpec::Primitive(crate::EffectPrimitive::Optional {
            chooser: None,
            effects: vec![Box::new(copy)],
        })
    } else {
        copy
    };
    let mechanic = if reminder {
        "copy.observed_spell.reminder"
    } else {
        "copy.observed_spell"
    };
    Some((effect, "trigger.copy_observed_spell", mechanic))
}

const COPY_MECHANIC: &str = "copy.target_spell_with_optional_new_targets";

pub(super) fn target_is_controlled(
    target: &ir::TargetSpec,
    operation: &ir::Operation,
) -> Option<bool> {
    use ir::{
        EventZone, Expr, NewTargets, ObjectFilter as Filter, ObjectKind, ObjectRef, Operation,
        PlayerRef, PlayerSet, TargetSlot,
    };
    let Operation::CopyOnStack {
        actor: PlayerSet::One(PlayerRef::AbilityController),
        object: ObjectRef::Target {
            slot: TargetSlot(0),
            index: 0,
        },
        card: None,
        exceptions,
        times: Expr::Constant(1),
        targets: NewTargets::May,
    } = operation
    else {
        return None;
    };
    if !exceptions.is_empty() || !super::target_domain(target, &ObjectKind::Spell, EventZone::Stack)
    {
        return None;
    }
    let (types, controlled) = match &target.filter {
        Filter::AnyOf(types) => (types, false),
        Filter::AllOf(filters) => match filters.as_slice() {
            [
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                Filter::AnyOf(types),
            ]
            | [
                Filter::AnyOf(types),
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            ] => (types, true),
            _ => return None,
        },
        _ => return None,
    };
    matches!(
        types.as_slice(),
        [
            Filter::CardType(CardType::Instant),
            Filter::CardType(CardType::Sorcery)
        ] | [
            Filter::CardType(CardType::Sorcery),
            Filter::CardType(CardType::Instant)
        ]
    )
    .then_some(controlled)
}

fn target(controlled: bool) -> crate::TargetSpec {
    let card_types = vec!["Instant".into(), "Sorcery".into()];
    ability_spec::one(if controlled {
        TargetSpecPredicate::SpellCardTypesControlledBySourceController(card_types)
    } else {
        TargetSpecPredicate::SpellCardTypes(card_types)
    })
}

pub(super) fn spell(spec: &ir::TargetSpec, operation: &ir::Operation) -> Option<Lowered> {
    let controlled = target_is_controlled(spec, operation)?;
    Some((
        ability_spec::spell_effects(
            vec![target(controlled)],
            vec![EffectSpec::CopyTargetSpell(SpellCopySpec::Target {
                replacement_colors: None,
            })],
            None,
        ),
        "spell.copy_target_instant_or_sorcery_with_new_targets",
        COPY_MECHANIC,
    ))
}

pub(super) fn entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    if !super::is_source_entry(event) {
        return None;
    }
    let controlled = target_is_controlled(super::single_target(announcement)?, operation)?;
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
        None,
        None,
        vec![EffectSpec::CopyTargetSpell(SpellCopySpec::Target {
            replacement_colors: None,
        })],
    );
    let crate::AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.push(target(controlled));
    Some((
        ast,
        "trigger.source_enters_copy_target_spell",
        COPY_MECHANIC,
    ))
}
