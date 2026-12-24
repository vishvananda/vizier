//! Lower printed resource instructions into issued choices in execution order.
#[path = "compiler_resource_payment_condition.rs"]
mod condition;
use crate::{EffectPrimitive, EffectRecipient, EffectSpec};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, Register, ResourcePaymentKind as Kind,
    ValueType,
};

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    if matches!(spec.effects.last(), Some(EffectSpec::Conditional { .. })) {
        let mut base = spec.clone();
        let conditional = base.effects.pop()?;
        let program = lower(&base)?;
        return condition::append(program, &conditional);
    }
    if spec.effects.is_empty() || !spec.targets.is_empty() {
        return None;
    }
    let phases = spec
        .effects
        .iter()
        .map(|effect| {
            let EffectSpec::Primitive(EffectPrimitive::ResourcePayment {
                resource,
                life_loss,
                optional,
                recipient,
            }) = effect
            else {
                return None;
            };
            Some(Payment {
                resource: *resource,
                life_loss: *life_loss,
                optional: *optional,
                recipient: *recipient,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    program(&phases)
}

pub(crate) struct Payment {
    pub resource: Kind,
    pub life_loss: i64,
    pub optional: bool,
    pub recipient: EffectRecipient,
}

pub(crate) fn program(phases: &[Payment]) -> Option<Program> {
    if phases.is_empty() {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let mut operations = Vec::new();
    let mut capabilities = std::collections::BTreeSet::from([
        Capability::CoreAction(ActionKind::PayResourceOrLoseLife),
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::ZoneMoveProposal,
        Capability::LifeChangeProposal,
    ]);
    for (ordinal, effect) in phases.iter().enumerate() {
        let base = u16::try_from(ordinal)
            .ok()?
            .checked_mul(5)?
            .checked_add(1)?;
        let players = Register::new(base, ValueType::PlayerSet);
        let item = Register::new(base + 1, ValueType::Player);
        let resource_reg = Register::new(base + 2, ValueType::Int);
        let loss = Register::new(base + 3, ValueType::Int);
        let optional_reg = Register::new(base + 4, ValueType::Bool);
        let Payment {
            resource,
            life_loss,
            optional,
            recipient,
        } = effect;
        if !resource.allows_terms(*life_loss, *optional)
            || (*resource == Kind::SacrificeArtifactCreatureAndLand
                && *recipient != EffectRecipient::AbilityController)
            || !matches!(
                recipient,
                EffectRecipient::AbilityController
                    | EffectRecipient::AllPlayers
                    | EffectRecipient::OpponentsOfAbilityController
            )
        {
            return None;
        }
        if *recipient == EffectRecipient::OpponentsOfAbilityController && phases.len() != 1 {
            return None;
        }
        let each_player = *recipient == EffectRecipient::AllPlayers;
        let opponents = *recipient == EffectRecipient::OpponentsOfAbilityController;
        let action = Operation::ApplyAction {
            kind: ActionKind::PayResourceOrLoseLife,
            inputs: vec![
                if each_player || opponents {
                    item
                } else {
                    player
                },
                resource_reg,
                loss,
                optional_reg,
            ],
            continuation_slot: Some(u16::try_from(ordinal).ok()?),
            item_bound: resource.maximum_objects(),
        };
        operations.extend([
            Operation::ConstInt {
                out: resource_reg,
                value: i64::from(resource.tag()),
            },
            Operation::ConstInt {
                out: loss,
                value: *life_loss,
            },
            Operation::ConstBool {
                out: optional_reg,
                value: *optional,
            },
        ]);
        if each_player || opponents {
            capabilities.insert(Capability::CandidateSelection);
            operations.push(Operation::Select {
                out: players,
                selector: vizier_rules::SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            });
            operations.push(Operation::ForEach {
                collection: players,
                item,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: if opponents {
                    let opponent = Register::new(base + 5, ValueType::Bool);
                    capabilities.insert(Capability::StateQuery);
                    vec![
                        Operation::Query {
                            out: opponent,
                            kind: vizier_rules::QueryKind::PlayersAreOpponents,
                            inputs: vec![player, item],
                        },
                        Operation::If {
                            condition: opponent,
                            then_operations: vec![action],
                            else_operations: Vec::new(),
                        },
                    ]
                } else {
                    vec![action]
                },
            });
        } else {
            operations.push(action);
        }
    }
    operations.push(Operation::Return);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}
