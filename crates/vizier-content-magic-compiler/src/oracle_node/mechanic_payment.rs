//! Casting elections belong to one printed ability. A cast trigger reads
//! them on the stack, an entry trigger reads them across the zone change
//! (400.7d). A token copy inherits no payment.
use super::super::{casting, cost, cost_gaps, mechanic_cast, values};
use super::{
    Lowered, Lowering, NodeAbility, NodeCapability, NodePart, Parameters, copy_program, mechanic,
    spec, triggered,
};
use crate::compiler::keyword_procedures::PaymentCapture;
use crate::gather::Gather as _;
use crate::{
    AbilityZone, AdditionalCostExtension, AdditionalCostSpec, ManaCostExpr, ManaSymbol,
    TriggerCapture, TriggerConditionSpec, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{ReplicateCost, SquadCost};
use vizier_rules::{ActionKind, Capability, Operation, ProgramKind, ValueType};

fn mana(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<ManaCostExpr> {
    let mana = mechanic_cast::declared_cost(lowering, ability, parameters)?;
    if mana.symbols.contains(&ManaSymbol::Variable) {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("variable payment")));
    }
    Ok(mana)
}

/// A replicate or squad cost with parts beside its mana (rules 702.56a and
/// 702.157a). The mana can be none. The other parts go on the ability, and
/// one payment of the cost takes each of them once.
fn with_parts(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<(ManaCostExpr, Vec<AdditionalCostSpec>)> {
    let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
    else {
        return mana(lowering, ability, parameters).map(|mana| (mana, Vec::new()));
    };
    if cost
        .parts
        .iter()
        .all(|part| matches!(part, ir::CostPart::Mana(_)))
    {
        return mana(lowering, ability, parameters).map(|mana| (mana, Vec::new()));
    }
    let mut symbols = Vec::new();
    let mut parts = Vec::new();
    for part in &cost.parts {
        if let ir::CostPart::Mana(printed) = part {
            let declared = mechanic_cast::declared_mana(lowering, cost, printed)?;
            if declared.symbols.contains(&ManaSymbol::Variable) {
                return Err(lowering.refuse(
                    "Ability",
                    ability,
                    NodeCapability::Slot("variable payment"),
                ));
            }
            symbols.extend(declared.symbols);
            continue;
        }
        let lowered = casting::components::lower(lowering, part)?;
        let Some(lowered) = lowered.filter(|lowered| {
            matches!(
                lowered.as_slice(),
                [AdditionalCostSpec::Exhaust(_)
                    | AdditionalCostSpec::Extension(
                        AdditionalCostExtension::TapPermanentCount { .. }
                            | AdditionalCostExtension::DiscardChosenCard
                    )]
            )
        }) else {
            return Err(lowering.refuse("Cost", cost, cost_gaps::declared(cost)));
        };
        parts.extend(lowered);
    }
    Ok((ManaCostExpr { symbols }, parts))
}

pub(super) fn kicker(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    repeatable: bool,
) -> Lowered<NodeAbility> {
    let (mana_cost, components) = match parameters {
        Parameters {
            cost: Some(cost),
            amount: None,
            filter: None,
        } if !repeatable => super::super::kicker::declared(lowering, ability, cost)?,
        parameters => (mana(lowering, ability, parameters)?, Vec::new()),
    };
    let mut declaration = mechanic_cast::declared(
        if repeatable { "Multikicker" } else { "Kicker" },
        mechanic_cast::NodeDeclaration::Kicker(
            crate::KickerCost {
                mana_cost,
                repeatable,
                second: None,
            },
            components,
        ),
        Vec::new(),
    );
    let NodeAbility::Group(group) = &mut declaration else {
        unreachable!()
    };
    group.listed = true;
    Ok(declaration)
}

/// The parts that one payment of the ability's cost takes beside its mana.
fn paid_by(mut node: NodeAbility, parts: &[AdditionalCostSpec]) -> NodeAbility {
    if let NodeAbility::Group(group) = &mut node {
        for part in &mut group.parts {
            if let NodeAbility::Triggered(trigger) = &mut part.ability {
                trigger.body.additional_costs = parts.to_vec();
            }
        }
    }
    node
}

/// Storm, conspire and replicate all copy the source spell. The observer
/// determines the count, including the zero or one payment for conspire.
pub(super) fn cast_copy(
    keyword: &'static str,
    id: &'static str,
    capture: Option<TriggerCapture>,
    payment: Option<PaymentCapture>,
) -> NodeAbility {
    let mut trigger = spec(TriggerEventKind::SpellCast, TriggerSubject::Any);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    let mut ability = triggered(
        trigger,
        Vec::new(),
        copy_program(None),
        Vec::new(),
        Some(vec![AbilityZone::Stack]),
    );
    let NodeAbility::Triggered(t) = &mut ability else {
        unreachable!()
    };
    t.trigger.captures = Some(capture.into_iter().gather());
    t.body.payment_capture = payment;
    mechanic(Some(keyword), vec![NodePart::new(ability, id, id)])
}

/// Gravestorm copies the spell for each permanent that was put into a
/// graveyard from the battlefield this turn (rule 702.69a). The count is read
/// as the trigger resolves, so it includes a permanent that died in response.
pub(super) fn gravestorm(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    super::bare(lowering, ability, parameters)?;
    let mut scope = super::amount::triggered_scope();
    let spell = scope.emitter.parameter(ValueType::Object);
    let put_there = ir::Expr::EventHistory {
        event: Box::new(ir::EventSpec::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
            objects: ir::ObjectFilter::Any,
        }),
        measure: ir::HistoryMeasure::Occurrences,
        window: ir::HistoryWindow::ThisTurn,
    };
    let count = values::lower_int(lowering, &mut scope, &put_there)?;
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::CopyStackObject));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CopyStackObject,
        inputs: vec![spell, count],
        continuation_slot: Some(0),
        item_bound: 1024,
    });
    let mut trigger = spec(TriggerEventKind::SpellCast, TriggerSubject::Source);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    let mut node = triggered(
        trigger,
        Vec::new(),
        scope.emitter.finish(ProgramKind::TriggerResolution),
        Vec::new(),
        Some(vec![AbilityZone::Stack]),
    );
    let NodeAbility::Triggered(t) = &mut node else {
        unreachable!()
    };
    t.trigger.captures = Some(Vec::new());
    Ok(mechanic(
        Some("Gravestorm"),
        vec![NodePart::new(
            node,
            "keyword.gravestorm",
            "keyword.gravestorm",
        )],
    ))
}

pub(super) fn replicate(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let mut parts = Vec::new();
    let cost = if let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
        && let [ir::CostPart::Energy(ir::Expr::Constant(n))] = cost.parts.as_slice()
        && *n > 0
    {
        ReplicateCost::Energy(
            u16::try_from(*n)
                .map_err(|_| lowering.refuse("Cost", cost, NodeCapability::Slot("energy count")))?,
        )
    } else if let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
        && let [ir::CostPart::ManaCostOf(ir::ObjectRef::Source)] = cost.parts.as_slice()
    {
        ReplicateCost::SpellMana
    } else {
        let (mana, others) = with_parts(lowering, ability, parameters)?;
        parts = others;
        ReplicateCost::Mana(mana)
    };
    Ok(paid_by(
        cast_copy(
            "Replicate",
            "keyword.replicate",
            None,
            Some(PaymentCapture::Replicate(cost)),
        ),
        &parts,
    ))
}

/// The trigger of a casualty that a rule gives to spells: the casting
/// election pays it, and each payment makes one copy (rule 702.153a).
pub(in crate::oracle_node) fn granted_casualty(power: u16) -> NodeAbility {
    cast_copy(
        "Casualty",
        "keyword.casualty",
        None,
        Some(PaymentCapture::Replicate(ReplicateCost::Casualty(power))),
    )
}

fn entry_copy(
    cost: Option<ManaCostExpr>,
    payment: Option<PaymentCapture>,
    program: vizier_rules::Program,
    size: i64,
    syntax: &'static str,
    id: &'static str,
) -> NodeAbility {
    let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    trigger.to_zone = Some(AbilityZone::Battlefield);
    trigger.intervening_condition = cost.map(TriggerConditionSpec::SourceOffspringPaid);
    let mut ability = triggered(
        trigger,
        Vec::new(),
        program,
        Vec::new(),
        Some(vec![AbilityZone::Battlefield]),
    );
    let NodeAbility::Triggered(t) = &mut ability else {
        unreachable!()
    };
    t.trigger.captures = Some(Vec::new());
    t.body.payment_capture = payment;
    t.body
        .tokens
        .push(crate::compiler_copy_token::creature(size, size));
    mechanic(None, vec![NodePart::new(ability, syntax, id)])
}

pub(super) fn squad(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let mut parts = Vec::new();
    let cost = if let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
        && let [
            ir::CostPart::Move {
                selections,
                destination,
            },
        ] = cost.parts.as_slice()
        && let Some((ir::ObjectFilter::Any, count)) = cost::graveyard_exile(selections, destination)
    {
        SquadCost::ExileGraveyard(count)
    } else {
        let (mana, others) = with_parts(lowering, ability, parameters)?;
        parts = others;
        SquadCost::Mana(mana)
    };
    let node = entry_copy(
        None,
        Some(PaymentCapture::Squad(cost)),
        vizier_content_magic::squad_program::program(),
        0,
        "keyword.squad",
        "squad",
    );
    Ok(paid_by(node, &parts))
}

pub(super) fn offspring(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let cost = mana(lowering, ability, parameters)?;
    let program = crate::compiler_copy_token::program(
        crate::EffectRecipient::Source,
        vizier_rules::ActionKind::Copy,
        1,
        1,
        true,
    )
    .expect("copy of source");
    Ok(entry_copy(
        Some(cost),
        None,
        program,
        1,
        "keyword.offspring",
        "offspring",
    ))
}
