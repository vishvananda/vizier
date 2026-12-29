//! Alternate costs choose a second spell program at announcement (601.2b).
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, CastingForm, NodeAbility};
use super::group::{GroupKind, NodeGroup, NodePart};
use super::mechanic::Parameters;
use crate::ManaCostExpr;

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    keyword: &str,
    cost: &ir::Cost,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeAbility> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("casting form beside another procedure"),
        )
    };
    let variable_cleave = if keyword == "Cleave" && !lowering.spell_x {
        match cost.parts.as_slice() {
            [ir::CostPart::ManaWithX { mana, x: None }] if variable_cleave_forms(unpaid, paid) => {
                Some(mana)
            }
            _ => None,
        }
    } else {
        None
    };
    let cleave_x = variable_cleave.is_some();
    let mana = if let Some(symbols) = variable_cleave {
        let mana = super::mechanic_cast::declared_mana(lowering, cost, symbols)?;
        if mana
            .symbols
            .iter()
            .filter(|symbol| matches!(symbol, crate::ManaSymbol::Variable))
            .count()
            != 1
        {
            return Err(refuse(lowering));
        }
        mana
    } else {
        super::mechanic_cast::declared_cost(
            lowering,
            ability,
            Parameters {
                cost: Some(cost),
                amount: None,
                filter: None,
            },
        )?
    };
    // Awaken can replace the printed price with an explicit zero cost.
    // A zero component of a longer price is still noncanonical.
    let free_awaken =
        keyword == "Awaken" && matches!(mana.symbols.as_slice(), [crate::ManaSymbol::Generic(0)]);
    // The overload payment cursor announces X for the selected form.
    if !free_awaken
        && mana.symbols.iter().any(|symbol| {
            matches!(symbol, crate::ManaSymbol::Generic(0))
                || (keyword != "Overload"
                    && !cleave_x
                    && matches!(symbol, crate::ManaSymbol::Variable))
        })
    {
        return Err(refuse(lowering));
    }
    let branch = |lowering: &mut Lowering, form: &ir::Ability| {
        if keyword == "Cleave" {
            return frame::spell_form(lowering, form, false);
        }
        let NodeAbility::Spell(body) = frame::lower_ability(lowering, form)? else {
            return Err(refuse(lowering));
        };
        Ok(body)
    };
    let mut normal = lowering.field("unpaid", |lowering| branch(lowering, unpaid))?;
    if normal.modes.is_some()
        || !normal.additional_costs.is_empty()
        // Both forms of an overload name the same keyword actions, which
        // the two bodies must then agree on.
        || keyword != "Overload" && !normal.keyword_actions.is_empty()
        // Both forms of awaken create the one delayed trigger of the spell.
        || normal
            .scheduled
            .as_ref()
            .is_some_and(|part| !(keyword == "Awaken" && part.is_created_watch()))
        || normal.payment.is_some()
        || normal.number_choice.is_some()
        || normal.object_choice.is_some()
    {
        return Err(refuse(lowering));
    }
    let (form, other) = match keyword {
        "Awaken" => {
            let spec = awaken_spec(unpaid, paid, mana).ok_or_else(|| refuse(lowering))?;
            let mut other = normal.clone();
            other.targets.push(crate::ability_spec::one(
                crate::compiler_earthbend::land_target(),
            ));
            let registers =
                vizier_rules::verify(&normal.program, &vizier_rules::NativeRegistry::default())
                    .map_err(|_| refuse(lowering))?
                    .register_count;
            crate::compiler_awaken::append(
                &mut other.program,
                u16::try_from(registers).map_err(|_| refuse(lowering))?,
                u32::try_from(other.targets.len()).map_err(|_| refuse(lowering))?,
                spec.amount,
            )
            .map_err(|_| refuse(lowering))?;
            (CastingForm::Awaken(spec), other)
        }
        "Cleave" | "Overload" => {
            let previous_x = lowering.spell_x;
            lowering.spell_x |= cleave_x;
            let other = lowering.field("paid", |lowering| branch(lowering, paid));
            lowering.spell_x = previous_x;
            let mut other = other?;
            if cleave_x {
                if !variable_cleave_programs(&normal, &other) {
                    return Err(refuse(lowering));
                }
                normal.reads_announced_x = true;
                other.reads_announced_x = true;
            }
            if other.object_choice.is_some() {
                return Err(refuse(lowering));
            }
            // Rule 702.96a: the overloaded spell has no targets. The grammar
            // gives its "each" text as the second body.
            let form = if keyword == "Cleave" {
                CastingForm::Cleave(mana)
            } else {
                if !other.targets.is_empty() {
                    return Err(refuse(lowering));
                }
                // The engine admits no decision in the program of a form.
                if other
                    .program
                    .required_capabilities
                    .contains(&vizier_rules::Capability::PlayerDecision)
                {
                    return Err(lowering.refuse(
                        "Ability",
                        ability,
                        NodeCapability::Engine("decision in the overload form of a spell"),
                    ));
                }
                CastingForm::Overload(mana)
            };
            (form, other)
        }
        _ => return Err(refuse(lowering)),
    };
    let (keyword, syntax, mechanic) = match &form {
        CastingForm::Awaken(_) => ("Awaken", "keyword.awaken", "casting.awaken"),
        CastingForm::Cleave(_) => ("Cleave", "keyword.cleave", "casting.cleave"),
        CastingForm::Overload(_) => ("Overload", "keyword.overload", "casting.overload"),
        CastingForm::Branch(_) => return Err(refuse(lowering)),
    };
    let Some(normal) = super::cast_forms::two_forms(normal, other, form) else {
        return Err(refuse(lowering));
    };
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword,
        listed: false,
        declaration: None,
        parts: vec![NodePart::new(NodeAbility::Spell(normal), syntax, mechanic)],
        catalog: None,
    })))
}

/// Admit only paired damage and life instructions whose ordinary amount is
/// the controller's battlefield creature count and whose paid amount is X.
/// Comparing the complete instructions after substituting that operand also
/// checks their recipients, source, modifiers and result bindings.
fn variable_cleave_forms(unpaid: &ir::Ability, paid: &ir::Ability) -> bool {
    let (
        ir::Ability::Spell {
            announcement: normal_announcement,
            body: normal,
        },
        ir::Ability::Spell {
            announcement: paid_announcement,
            body: paid,
        },
    ) = (unpaid, paid)
    else {
        return false;
    };
    if normal_announcement.modes.is_some() || !same_ir(normal_announcement, paid_announcement) {
        return false;
    }
    let [normal_damage, normal_life] = normal.instructions.as_slice() else {
        return false;
    };
    let [paid_damage, paid_life] = paid.instructions.as_slice() else {
        return false;
    };
    let (
        ir::Instruction::Effect {
            operation:
                ir::Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    recipients:
                        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                            slot,
                            index: 0,
                        })),
                    amount: damage,
                    rider: None,
                    additional,
                    preventable: true,
                },
            ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::GainLife {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: life,
                },
            ..
        },
    ) = (normal_damage, normal_life)
    else {
        return false;
    };
    if slot.0 != 0
        || !additional.is_empty()
        || !controlled_creature_count(damage)
        || !same_ir(damage, life)
    {
        return false;
    }
    let mut expected_damage = normal_damage.clone();
    let mut expected_life = normal_life.clone();
    if let ir::Instruction::Effect {
        operation: ir::Operation::DealDamage { amount, .. },
        ..
    } = &mut expected_damage
    {
        *amount = ir::Expr::AnnouncedX;
    }
    if let ir::Instruction::Effect {
        operation: ir::Operation::GainLife { amount, .. },
        ..
    } = &mut expected_life
    {
        *amount = ir::Expr::AnnouncedX;
    }
    same_ir(&expected_damage, paid_damage) && same_ir(&expected_life, paid_life)
}

fn same_ir<T: serde::Serialize>(left: &T, right: &T) -> bool {
    serde_json::to_vec(left)
        .ok()
        .zip(serde_json::to_vec(right).ok())
        .is_some_and(|(left, right)| left == right)
}

fn controlled_creature_count(amount: &ir::Expr) -> bool {
    let ir::Expr::CountObjects(objects) = amount else {
        return false;
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return false;
    };
    matches!(
        filters.as_slice(),
        [
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        ] | [
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            ir::ObjectFilter::CardType(CardType::Creature)
        ]
    )
}

/// The game binds one integer in canonical variable slot zero for the paid
/// form. The normal program must have no announced integer input.
fn variable_cleave_programs(normal: &frame::NodeBody, paid: &frame::NodeBody) -> bool {
    use vizier_rules::{Operation, ProposalKind, ValueType};
    if normal.reads_announced_x
        || !paid.reads_announced_x
        || normal.targets != paid.targets
        || !matches!(normal.targets.as_slice(), [target]
            if target.minimum == 1 && target.maximum == 1
            && matches!(&target.predicate, crate::TargetSpecPredicate::PermanentTypes(types)
                if types.len() == 2 && types.contains(&crate::PermanentType::Creature)
                    && types.contains(&crate::PermanentType::Planeswalker)))
        || normal
            .program
            .parameters
            .iter()
            .any(|p| p.value_type == ValueType::Int)
    {
        return false;
    }
    let mut integers = paid
        .program
        .parameters
        .iter()
        .filter(|p| p.value_type == ValueType::Int);
    let Some(x) = integers.next() else {
        return false;
    };
    if integers.next().is_some() {
        return false;
    }
    [ProposalKind::Damage, ProposalKind::LifeChange]
        .into_iter()
        .all(|kind| {
            let mut amounts = paid.program.operations.iter().filter_map(|operation| {
                if let Operation::ProposeEvent {
                    kind: actual,
                    inputs,
                } = operation
                    && *actual == kind
                {
                    return inputs.get(1);
                }
                None
            });
            amounts.next() == Some(x) && amounts.next().is_none()
        })
}

/// The paid form must extend the very same ordinary announcement and body
/// by one land target and an Awaken action that reads that target (702.113).
pub(crate) fn awaken_spec(
    unpaid: &ir::Ability,
    paid: &ir::Ability,
    mana_cost: ManaCostExpr,
) -> Option<crate::AwakenSpec> {
    use ir::{Expr, ObjectFilter, ObjectRef, PlayerRef, PlayerSet};
    let ir::Ability::Spell {
        announcement: ordinary,
        body: ordinary_body,
    } = unpaid
    else {
        return None;
    };
    let ir::Ability::Spell {
        announcement: awakened,
        body: awakened_body,
    } = paid
    else {
        return None;
    };
    let (land, paid_targets) = awakened.targets.split_last()?;
    let (animation, paid_body) = awakened_body.instructions.split_last()?;
    if ordinary.modes.is_some()
        || awakened.modes.is_some()
        || serde_json::to_vec(ordinary.targets.as_slice()).ok()?
            != serde_json::to_vec(paid_targets).ok()?
        || serde_json::to_vec(ordinary_body.instructions.as_slice()).ok()?
            != serde_json::to_vec(paid_body).ok()?
    {
        return None;
    }
    let ir::Instruction::Effect {
        operation:
            ir::Operation::Keyword {
                actor: PlayerSet::One(PlayerRef::AbilityController),
                action:
                    ir::KeywordAction::Awaken {
                        object: ObjectRef::Target { slot, index: 0 },
                        amount: Expr::Constant(amount),
                    },
            },
        ..
    } = animation
    else {
        return None;
    };
    let ObjectFilter::AllOf(filter) = &land.filter else {
        return None;
    };
    if land.slot.0 != slot.0
        || usize::from(land.slot.0) != paid_targets.len()
        || land.chooser.is_some()
        || land.distribute.is_some()
        || land.players.is_some()
        || !land.constraints.is_empty()
        || !matches!(land.count, ir::Count::Exactly(Expr::Constant(1)))
        || !super::targets::target_domain(
            land,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        || !matches!(
            filter.as_slice(),
            [
                ObjectFilter::CardType(CardType::Land),
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            ] | [
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                ObjectFilter::CardType(CardType::Land)
            ]
        )
    {
        return None;
    }
    Some(crate::AwakenSpec {
        amount: u16::try_from(*amount).ok()?,
        mana_cost,
    })
}

#[cfg(test)]
#[path = "alternative_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "flare_tests.rs"]
mod flare_tests;
