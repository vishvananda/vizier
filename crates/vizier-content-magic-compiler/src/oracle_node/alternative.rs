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
    let mana = super::mechanic_cast::declared_cost(
        lowering,
        ability,
        Parameters {
            cost: Some(cost),
            amount: None,
            filter: None,
        },
    )?;
    // Awaken can replace the printed price with an explicit zero cost.
    // A zero component of a longer price is still noncanonical.
    let free_awaken =
        keyword == "Awaken" && matches!(mana.symbols.as_slice(), [crate::ManaSymbol::Generic(0)]);
    // The overload payment cursor announces X for the selected form.
    if !free_awaken
        && mana.symbols.iter().any(|symbol| {
            matches!(symbol, crate::ManaSymbol::Generic(0))
                || (keyword != "Overload" && matches!(symbol, crate::ManaSymbol::Variable))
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
    let normal = lowering.field("unpaid", |lowering| branch(lowering, unpaid))?;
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
            let other = lowering.field("paid", |lowering| branch(lowering, paid))?;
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
