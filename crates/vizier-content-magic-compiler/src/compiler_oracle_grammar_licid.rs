//! Reversible Aura forms and the typed host of their attached abilities.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, EnchantmentType},
};

use super::{
    Lowered, activation_costs::mana_and_tap, aura, creature_permanent, single_target,
    unrestricted_activation,
};
use ir::{Change, CostPart, Instruction, ObjectRef, ObjectSet, Operand, Operation};

pub(in super::super) fn face_host(abilities: &[ir::Ability]) -> Option<aura::Host> {
    abilities
        .iter()
        .any(|mut ability| {
            while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
                ability = inner;
            }
            match ability {
                ir::Ability::Activated {
                    origin: ir::ActivationOrigin::Ordinary,
                    cost,
                    limits,
                    announcement,
                    body,
                } => activated(cost, limits, announcement, body).is_some(),
                _ => false,
            }
        })
        .then_some(aura::Host::Creature)
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unrestricted_activation(limits) || !creature_permanent(single_target(announcement)?) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: ir::EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
                    changes,
                    duration:
                        ir::Duration::UntilPaid {
                            player: ir::PlayerRef::AbilityController,
                            cost: end,
                        },
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::Attach {
                    attachments: ObjectSet::One(ObjectRef::Source),
                    host:
                        ObjectRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        Change::LosesAbility(lost),
        Change::SetCardTypes(card_types),
        Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Enchantment(subtypes))),
        Change::GrantAbility(enchant),
    ] = changes.as_slice()
    else {
        return None;
    };
    if !matches!(lost.as_ref(), Operand::Term { family, form, operands }
        if family == "CheckHasable" && form == "ThisAbility" && operands.is_empty())
        || !matches!(card_types.as_slice(), [CardType::Enchantment])
        || !matches!(subtypes.as_slice(), [EnchantmentType::Aura])
        || !matches!(
            enchant.as_ref(),
            ir::Ability::Enchant {
                hosts: ir::EnchantHosts::Permanents(ir::ObjectFilter::CardType(CardType::Creature)),
            }
        )
    {
        return None;
    }
    let [CostPart::Mana(symbols)] = end.parts.as_slice() else {
        return None;
    };
    let payment = super::super::casting::parsed_mana_symbols(symbols)?;
    let [crate::ManaSymbol::Kind(end_cost)] = payment.symbols.as_slice() else {
        return None;
    };
    Some(crate::compiler_licid::form(
        mana_and_tap(&cost.parts)?,
        Vec::new(),
        *end_cost,
    ))
}
