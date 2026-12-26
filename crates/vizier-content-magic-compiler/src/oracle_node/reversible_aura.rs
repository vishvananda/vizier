//! A paid duration ends the change of form, including its enchant ability.
//! Retain that ability until the attachment supplies the locked host.
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, EnchantmentType, SubType},
};
use vizier_rules::{ActionKind, Register};

use super::{
    bindings::{Extent, Resolution, Scope},
    context::{Lowered, Lowering, NodeCapability},
    continuous::Effect,
    frame::{NodeAbility, NodeBody},
    group::{self, PartRole},
};

#[derive(Debug)]
pub(super) struct Pending {
    cost: crate::ManaKind,
    enchant: NodeBody,
}

/// The host that an instruction of this permanent gives it, where it
/// becomes an Aura for good.
fn form_hosts(body: &ir::Program) -> Option<&ir::EnchantHosts> {
    body.instructions.iter().find_map(|instruction| {
        let ir::Instruction::Effect {
            operation:
                ir::Operation::CreateContinuousEffect {
                    source: ir::ObjectRef::Source,
                    affected:
                        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
                    changes,
                    duration: ir::Duration::Indefinite,
                    ..
                },
            ..
        } = instruction
        else {
            return None;
        };
        // An Aura that changes its own enchant ability states one already.
        let becomes_aura = changes.iter().any(|change| {
            matches!(change, ir::Change::Subtypes(ir::SubtypeEdit::Add(types))
                if matches!(types.as_slice(), [SubType::Aura]))
        });
        changes.iter().filter(|_| becomes_aura).find_map(|change| {
            if let ir::Change::GrantAbility(ability) = change
                && let ir::Ability::Enchant { hosts } = ability.as_ref()
            {
                Some(hosts)
            } else {
                None
            }
        })
    })
}

// The host is also needed to bind separate printed abilities referring to
// the enchanted permanent. The activation still goes through the frame.
pub(super) fn host(ability: &ir::Ability) -> Option<&ir::EnchantHosts> {
    if let ir::Ability::Triggered { body, .. } = ability {
        return form_hosts(body);
    }
    let ir::Ability::Activated { body, .. } = ability else {
        return None;
    };
    body.instructions.iter().find_map(|instruction| {
        if let ir::Instruction::Effect {
            operation: ir::Operation::CreateContinuousEffect {
                source: ir::ObjectRef::Source,
                affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
                changes,
                duration: ir::Duration::UntilPaid { .. },
                ..
            }, ..
        } = instruction {
            granted_hosts(changes)
        } else { None }
    })
}

fn granted_hosts(changes: &[ir::Change]) -> Option<&ir::EnchantHosts> {
    let mut loss = false;
    let mut enchantment = false;
    let mut aura = false;
    let mut grant = None;
    for change in changes {
        if let ir::Change::LosesAbility(operand) = change
            && !loss
            && matches!(operand.as_ref(), ir::Operand::Term {family, form, operands}
                if family == "CheckHasable" && form == "ThisAbility" && operands.is_empty())
        {
            loss = true;
        } else if let ir::Change::SetCardTypes(types) = change
            && !enchantment
            && matches!(types.as_slice(), [CardType::Enchantment])
        {
            enchantment = true;
        } else if let ir::Change::Subtypes(ir::SubtypeEdit::Replace(
            ir::SubtypeReplacement::Enchantment(types),
        )) = change
            && enchantment
            && !aura
            && matches!(types.as_slice(), [EnchantmentType::Aura])
        {
            aura = true;
        } else if let ir::Change::GrantAbility(ability) = change
            && grant.is_none()
            && let ir::Ability::Enchant {
                hosts:
                    hosts @ ir::EnchantHosts::Permanents(ir::ObjectFilter::CardType(CardType::Creature)),
            } = ability.as_ref()
        {
            grant = Some(hosts);
        } else {
            return None;
        }
    }
    grant.filter(|_| loss && aura)
}

pub(super) fn begin(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    if scope.resolution != Resolution::Activated
        || scope.extent != Extent::Step
        || scope.final_step
        || !scope.emitter.body_is_empty()
        || !scope.bindings.single_permanent_target()
        || scope.scheduled.is_some()
        || scope.aura_change.is_some()
        || !matches!(effect.source, ir::ObjectRef::Source)
        || !matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        || !matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("paid Aura change"),
        ));
    }
    let Some(hosts) = granted_hosts(effect.changes) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("granted enchant"),
        ));
    };
    let color = if let ir::Duration::UntilPaid {
        player: ir::PlayerRef::AbilityController,
        cost,
    } = effect.duration
        && let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice()
        && let [ir::ManaSymbol::Color(color)] = symbols.as_slice()
    {
        color
    } else {
        return Err(lowering.refuse(
            "Duration",
            effect.duration,
            NodeCapability::Engine("end payment other than one colored mana"),
        ));
    };
    let cost = super::vocabulary::mana_kind(lowering, color)?;
    let enchant = super::frame::lower_enchant(lowering, hosts)?;
    scope.aura_change = Some(Box::new(Pending { cost, enchant }));
    Ok(())
}

pub(super) fn attach(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    host: Register,
    pending: Pending,
) -> Lowered<()> {
    if !scope.final_step || !scope.emitter.body_is_empty() || scope.scheduled.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("paid Aura attachment"),
        ));
    }
    let cost = scope
        .emitter
        .constant(vizier_content_magic::mana_kind_program_tag(pending.cost));
    let ordinal = scope.emitter.constant(i64::from(u32::MAX));
    super::operation::apply(
        scope,
        ActionKind::ReversibleAuraForm,
        vec![host, cost, ordinal],
        1,
    );
    scope.scheduled = Some(Box::new(group::part(
        NodeAbility::Enchant(pending.enchant),
        PartRole::Internal,
    )));
    Ok(())
}

pub(super) fn check(
    lowering: &mut Lowering,
    scope: &Scope,
    program: &ir::Program,
    targets: &[crate::TargetSpec],
) -> Lowered<()> {
    if scope.aura_change.is_some() || scope.scheduled.as_ref().is_some_and(|part| {
        matches!(&part.ability, NodeAbility::Enchant(enchant) if enchant.targets != targets)
    }) {
        return Err(lowering.refuse("Program", program, NodeCapability::Binding("enchant host target")));
    }
    Ok(())
}
