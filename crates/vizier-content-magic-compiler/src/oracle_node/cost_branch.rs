//! The casting facts of Gift, Teamwork and Madness spells.
//!
//! `cast_branch` joins the two bodies. Here are only the delivery of a gift,
//! the two target restrictions that the engine reads from an election, and
//! Madness forms selected by the discard instruction.
use oracle_ir_grammar::model::ir;
use vizier_content_magic::GiftKind;
use vizier_rules::{
    ActionKind, Capability, Operation, ProposalKind, QueryKind, Register, ValueType,
};

use super::super::cast_branch;
use super::super::cast_forms;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::frame::{self, NodeAbility, NodeBody};
use super::super::group::{self, GroupKind, NodeGroup, PartRole};
use super::super::mechanic_cast::NodeDeclaration;

#[cfg(test)]
#[path = "cost_branch_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "cost_branch_modal_tests.rs"]
mod modal_tests;

fn counted_facts(
    lowering: &mut Lowering,
    ability: &ir::Ability,
) -> Option<Vec<super::super::bindings::CountedBranchFact>> {
    let ir::Ability::Spell { announcement, body } = ability else {
        return None;
    };
    if announcement.modes.is_some() || !announcement.targets.is_empty() {
        return None;
    }
    super::super::body::counted_branch_facts(lowering, body)
}

pub(super) fn madness(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeAbility> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("announced X of a madness cost in a casting branch"),
        )
    };
    let mana = super::super::mechanic_cast::declared_cost(
        lowering,
        ability,
        super::super::mechanic::Parameters {
            cost: Some(cost),
            amount: None,
            filter: None,
        },
    )?;
    if mana
        .symbols
        .iter()
        .filter(|symbol| matches!(symbol, crate::ManaSymbol::Variable))
        .count()
        != 1
    {
        return Err(refuse(lowering));
    }
    let declaration = super::super::mechanic_cast::madness(
        lowering,
        ability,
        super::super::mechanic::Parameters {
            cost: Some(cost),
            amount: None,
            filter: None,
        },
    )?;
    let NodeAbility::Group(mut group) = declaration else {
        return Err(refuse(lowering));
    };
    let spell = if matches!(paid, ir::Ability::Spell { announcement, .. }
        if !announcement.targets.is_empty())
    {
        // The card's mana cost and the madness cost are separate X scopes
        // (rules 107.3 and 702.35a). An ordinary cast never binds this X.
        let mut ordinary = lowering.field("unpaid", |lowering| {
            frame::spell_form(lowering, unpaid, false)
        })?;
        let previous = std::mem::replace(&mut lowering.spell_x, true);
        let other = lowering.field("paid", |lowering| frame::spell_form(lowering, paid, false));
        lowering.spell_x = previous;
        let other = other?;
        let integers = |body: &NodeBody| {
            body.program
                .parameters
                .iter()
                .filter(|p| p.value_type == ValueType::Int)
                .count()
        };
        if previous
            || ordinary.reads_announced_x
            || !other.reads_announced_x
            || integers(&ordinary) != 0
            || integers(&other) != 1
        {
            return Err(refuse(lowering));
        }
        // The shared frame records that a form reads X. Each program
        // retains its own parameters, targets and contributions.
        ordinary.reads_announced_x = true;
        let body = cast_branch::forms(
            lowering,
            ability,
            ordinary,
            other,
            crate::CastingBranchSpec::Madness,
        )?;
        group::part(NodeAbility::Spell(body), PartRole::Printed)
    } else {
        counted_madness(lowering, ability, paid, unpaid)?
    };
    group.parts.push(spell);
    Ok(NodeAbility::Group(group))
}

fn counted_madness(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<group::NodePart> {
    use super::super::bindings::CountedBranchFact as CountedFact;
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("announced X of a madness cost in a casting branch"),
        )
    };
    let paid = counted_facts(lowering, paid).ok_or_else(|| refuse(lowering))?;
    let unpaid = counted_facts(lowering, unpaid).ok_or_else(|| refuse(lowering))?;
    let (
        [
            CountedFact::Tokens(paid_token, ir::Expr::AnnouncedX),
            CountedFact::Life(ir::Expr::AnnouncedX),
        ],
        [
            CountedFact::Tokens(token, ir::Expr::Constant(count)),
            CountedFact::Life(ir::Expr::Constant(life)),
        ],
    ) = (paid.as_slice(), unpaid.as_slice())
    else {
        return Err(refuse(lowering));
    };
    if paid_token != token || count != life {
        return Err(refuse(lowering));
    }
    let fixed = u16::try_from(*count).map_err(|_| refuse(lowering))?;
    let tapped = match token.entry_mode {
        crate::TokenEntryMode::Standard => false,
        crate::TokenEntryMode::Tapped => true,
        crate::TokenEntryMode::TappedAttacking => return Err(refuse(lowering)),
    };
    let program = vizier_rules::alternative_counted_tokens_and_life(
        vizier_rules::AlternativeCountCost::Madness,
        fixed,
        tapped,
    )
    .ok_or_else(|| refuse(lowering))?;
    let mut body = NodeBody::from_program(program);
    body.tokens.push(token.as_ref().clone());
    let mut spell = group::part(NodeAbility::Spell(body), PartRole::Printed);
    spell.syntax_form = Some("spell.alternative_cost_equal_token_life");
    spell.mechanic_id = Some("object.create_token");
    Ok(spell)
}

fn branch(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
    query: QueryKind,
) -> Lowered<NodeBody> {
    if query == QueryKind::SpellUsedTeamwork
        && let ir::Ability::Spell { announcement, .. } = unpaid
        && announcement.modes.is_some()
    {
        return crate::oracle_node::entwine::teamwork_both(lowering, ability, paid, unpaid);
    }
    let (normalized, conditional_target) = if query == QueryKind::SpellUsedTeamwork {
        conditional_teamwork_target(unpaid, paid).map_or((None, None), |(spell, maximum)| {
            (Some(spell), Some(maximum))
        })
    } else {
        (None, None)
    };
    let implicit_source = query == QueryKind::GiftWasPromised;
    let mut ordinary = frame::spell_form(
        lowering,
        normalized.as_ref().unwrap_or(unpaid),
        implicit_source,
    )?;
    let other = frame::spell_form(lowering, paid, implicit_source)?;
    // The gift election is locked before target announcement. The existing
    // target predicate switches from the printed type restriction to any
    // spell using that same election, including on resolution revalidation.
    let mut widened = other.clone();
    let gift_types = if query == QueryKind::GiftWasPromised
        && let ([ordinary_target], [paid_target]) =
            (ordinary.targets.as_slice(), widened.targets.as_mut_slice())
    {
        let types = if let crate::TargetSpecPredicate::SpellType(kind) = &ordinary_target.predicate
        {
            Some(vec![kind.oracle_name().to_owned()])
        } else if let crate::TargetSpecPredicate::SpellCardTypes(types) = &ordinary_target.predicate
        {
            Some(types.clone())
        } else {
            None
        };
        if types.is_some() && paid_target.predicate == crate::TargetSpecPredicate::Spell {
            paid_target.predicate = ordinary_target.predicate.clone();
            types
        } else {
            None
        }
    } else {
        None
    };
    let branch = if let QueryKind::GiftWasPromised = query {
        crate::CastingBranchSpec::Gift
    } else {
        crate::CastingBranchSpec::Teamwork
    };
    // One target predicate that reads the election serves only where the
    // two bodies are otherwise one program.
    let one_program = !cast_forms::differ_beside_program(&ordinary, &widened);
    if !one_program && conditional_target.is_some() {
        ordinary = frame::spell_form(lowering, unpaid, implicit_source)?;
    }
    if !one_program {
        return cast_branch::forms(lowering, ability, ordinary, other, branch);
    }
    let mut body = cast_branch::join(lowering, ability, ordinary, widened, query)?;
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("targets that depend on a casting branch"),
        )
    };
    if let Some(types) = gift_types {
        body.targets[0].predicate = crate::TargetSpecPredicate::GiftConditionalSpellTypes(types);
    }
    if let Some(maximum) = conditional_target {
        let [target] = body.targets.as_mut_slice() else {
            return Err(refuse(lowering));
        };
        let crate::TargetSpecPredicate::PermanentTypes(types) = &target.predicate else {
            return Err(refuse(lowering));
        };
        target.predicate = crate::TargetSpecPredicate::TeamworkConditionalManaValue {
            types: types.clone(),
            maximum,
        };
    }
    cast_branch::admit(lowering, paid, &mut body.program)?;
    Ok(body)
}

/// Normalize only the target restriction that the engine can make dependent
/// on the locked teamwork election. Every other announcement field is still
/// checked by independently lowering and comparing both branches.
fn conditional_teamwork_target(
    unpaid: &ir::Ability,
    paid: &ir::Ability,
) -> Option<(ir::Ability, i64)> {
    use ir::{Comparison, Expr, NumberTest, ObjectFilter, Property};
    let ir::Ability::Spell {
        announcement: paid_announcement,
        ..
    } = paid
    else {
        return None;
    };
    let [paid_target] = paid_announcement.targets.as_slice() else {
        return None;
    };
    let ObjectFilter::CardType(paid_type) = &paid_target.filter else {
        return None;
    };
    let paid_type = super::super::vocabulary::permanent_type(paid_type)?;
    let mut normalized = unpaid.clone();
    let ir::Ability::Spell { announcement, .. } = &mut normalized else {
        return None;
    };
    let [target] = announcement.targets.as_mut_slice() else {
        return None;
    };
    let ObjectFilter::AllOf(filters) = &target.filter else {
        return None;
    };
    let [first, second] = filters.as_slice() else {
        return None;
    };
    let same_type = |filter: &ObjectFilter| {
        if let ObjectFilter::CardType(kind) = filter {
            super::super::vocabulary::permanent_type(kind).as_ref() == Some(&paid_type)
        } else {
            false
        }
    };
    let numeric = if same_type(first) {
        second
    } else if same_type(second) {
        first
    } else {
        return None;
    };
    let ObjectFilter::Property {
        property: Property::ManaValue,
        test:
            NumberTest::Compare {
                comparison: Comparison::LessOrEqual,
                value: Expr::Constant(maximum),
            },
    } = numeric
    else {
        return None;
    };
    if *maximum < 0 {
        return None;
    }
    let maximum = *maximum;
    target.filter = paid_target.filter.clone();
    Some((normalized, maximum))
}

/// Lower the shared spell branch and return the numeric cost for the face
/// assembler to declare through the teamwork restriction program.
pub(in crate::oracle_node) fn teamwork(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<(u16, NodeBody)> {
    let [ir::CostPart::Teamwork(threshold)] = cost.parts.as_slice() else {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("teamwork cost")));
    };
    let threshold = u16::try_from(*threshold)
        .map_err(|_| lowering.refuse("Cost", cost, NodeCapability::Slot("teamwork cost")))?;
    Ok((
        threshold,
        branch(
            lowering,
            ability,
            paid,
            unpaid,
            QueryKind::SpellUsedTeamwork,
        )?,
    ))
}

/// The promised delivery executes before either spell body.
pub(super) fn gift_card(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    gift: &[ir::Program],
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeAbility> {
    let [delivery] = gift else {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("gift deliveries")));
    };
    let (kind, delivery_scope) = super::delivery(lowering, ability, delivery)?;
    let modal = [paid, unpaid].iter().any(|branch| {
        matches!(branch, ir::Ability::Spell { announcement, .. } if announcement.modes.is_some())
    });
    let mut body = if modal {
        modal_gift_body(lowering, ability, paid, unpaid)?
    } else {
        branch(lowering, ability, paid, unpaid, QueryKind::GiftWasPromised)?
    };
    // With two forms, the promised form alone delivers the gift. A joined
    // program delivers under the promise that it tests.
    let forms = !modal && body.modes.is_some();
    let (program, tokens) = if forms {
        let Some(promised) = body.modes.as_mut().and_then(|modes| modes.modes.last_mut()) else {
            return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("gift forms")));
        };
        (&mut promised.program, &mut promised.tokens)
    } else {
        (&mut body.program, &mut body.tokens)
    };
    let next = crate::compiler::spell_cantrip::next_register_index(program).ok_or_else(|| {
        lowering.refuse("Ability", ability, NodeCapability::Slot("gift registers"))
    })?;
    let count_index = next.checked_add(1).ok_or_else(|| {
        lowering.refuse("Ability", ability, NodeCapability::Slot("gift registers"))
    })?;
    let recipient = Register::new(next, ValueType::Player);
    let count = Register::new(count_index, ValueType::Int);
    let condition = match program.operations.as_slice() {
        [
            Operation::Query { out, .. },
            Operation::If { .. },
            Operation::Return,
        ] if !forms => Some(*out),
        _ if forms => None,
        _ => {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Slot("gift branch program"),
            ));
        }
    };
    let mut delivery = vec![Operation::Query {
        out: recipient,
        kind: QueryKind::GiftRecipient,
        inputs: vec![],
    }];
    match kind {
        GiftKind::Card => {
            delivery.push(Operation::ConstInt {
                out: count,
                value: 1,
            });
            delivery.push(Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![recipient, count],
            });
            program
                .required_capabilities
                .insert(Capability::DrawProposal);
        }
        GiftKind::ExtraTurn => {
            delivery.push(Operation::ApplyAction {
                kind: ActionKind::GrantExtraTurn,
                inputs: vec![recipient],
                continuation_slot: None,
                item_bound: 1,
            });
            program
                .required_capabilities
                .insert(Capability::CoreAction(ActionKind::GrantExtraTurn));
        }
        GiftKind::Food | GiftKind::Treasure | GiftKind::TappedFish | GiftKind::Octopus => {
            let [token] = delivery_scope.tokens.as_slice() else {
                return Err(lowering.refuse(
                    "Ability",
                    ability,
                    NodeCapability::Slot("gift token definition"),
                ));
            };
            let definition_index = count_index.checked_add(1).ok_or_else(|| {
                lowering.refuse("Ability", ability, NodeCapability::Slot("gift registers"))
            })?;
            let definition = Register::new(definition_index, ValueType::Definition);
            program.parameters.push(definition);
            tokens.push(token.clone());
            delivery.push(Operation::ConstInt {
                out: count,
                value: 1,
            });
            let mut inputs = vec![definition, recipient, count];
            if kind == GiftKind::TappedFish {
                let index = definition_index.checked_add(1).ok_or_else(|| {
                    lowering.refuse("Ability", ability, NodeCapability::Slot("gift registers"))
                })?;
                let tapped = Register::new(index, ValueType::Bool);
                delivery.push(Operation::ConstBool {
                    out: tapped,
                    value: true,
                });
                inputs.push(tapped);
            }
            delivery.push(Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs,
            });
            program
                .required_capabilities
                .insert(Capability::CreateTokenProposal);
        }
    }
    // The delivery is the act of giving, which observers see.
    delivery.push(Operation::ApplyAction {
        kind: ActionKind::RecordGivenGift,
        inputs: Vec::new(),
        continuation_slot: None,
        item_bound: 1,
    });
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::RecordGivenGift));
    program.required_capabilities.insert(Capability::StateQuery);
    if let Some(condition) = condition {
        program.operations.insert(
            1,
            Operation::If {
                condition,
                then_operations: delivery,
                else_operations: vec![],
            },
        );
    } else {
        program.operations.splice(0..0, delivery);
    }
    // A later decision must also be reachable after the delivery.
    if !modal {
        cast_branch::admit(lowering, paid, program)?;
    }
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Gift",
        listed: false,
        declaration: Some(NodeDeclaration::Gift(kind)),
        parts: vec![group::part(NodeAbility::Spell(body), PartRole::Printed)],
        catalog: None,
    })))
}

/// A gift resolves once before the selected modes. The existing modal
/// continuation runs the primary program as a prefix when it reads the
/// promise, then runs each selected mode. Both elections must lower to the
/// same modes: branch-dependent mode choices have no such binding contract.
fn modal_gift_body(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeBody> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("modal gift branches"),
        )
    };
    let NodeAbility::Spell(mut body) = frame::lower_ability(lowering, unpaid)? else {
        return Err(refuse(lowering));
    };
    let NodeAbility::Spell(other) = frame::lower_ability(lowering, paid)? else {
        return Err(refuse(lowering));
    };
    let Some(modes) = &body.modes else {
        return Err(refuse(lowering));
    };
    if body != other
        || modes.decision.on_resolution
        || modes.minimum != 1
        || modes.maximum != 1
        || modes.allow_repetition
        || modes.entwine.is_some()
        || modes.escalate.is_some()
        || modes.casting_form.is_some()
        || !modes.spree_costs.is_empty()
        || modes.modes.iter().any(|mode| {
            !mode.targets.is_empty()
                || !mode.tokens.is_empty()
                || !mode.continuous.is_empty()
                || mode.object_choice.is_some()
                || mode.land_return.is_some()
        })
    {
        return Err(refuse(lowering));
    }
    let mut prefix =
        super::super::emit::Emitter::default().finish(vizier_rules::ProgramKind::Resolution);
    let condition = Register::new(0, ValueType::Bool);
    prefix.required_capabilities.insert(Capability::StateQuery);
    prefix.operations = vec![
        Operation::Query {
            out: condition,
            kind: QueryKind::GiftWasPromised,
            inputs: vec![],
        },
        Operation::If {
            condition,
            then_operations: vec![],
            else_operations: vec![],
        },
        Operation::Return,
    ];
    body.program = prefix;
    Ok(body)
}
