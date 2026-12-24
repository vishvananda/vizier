//! Combat keywords that use ordinary triggers, activations and proposals.

use super::{
    NodeAbility, NodeBody, NodePart, Parameters, TYPE, bare, mana_only, mechanic, spec, triggered,
    with_captures,
};
use crate::compiler_token::creature_token;
use crate::oracle_node::{
    activation,
    bindings::Scope,
    context::{Host, Lowered, Lowering, NodeCapability},
    emit::Emitter,
    frame::NodeActivated,
    group::scheduled_part,
    operation,
    static_ability::NodeStatic,
    vocabulary,
};
use crate::{AbilityZone, CounterKind, TriggerEventKind, TriggerSubject};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, Operation, ProgramKind, ProposalKind, ScheduleBoundaryKind,
    ScheduleStep, ValueType,
};

/// A printed keyword represented by the executable ability alone.
fn unlisted(keyword: &'static str, id: &'static str, ability: NodeAbility) -> NodeAbility {
    let NodeAbility::Group(mut group) =
        mechanic(Some(keyword), vec![NodePart::new(ability, id, id)])
    else {
        unreachable!("a mechanic groups its printed parts")
    };
    group.listed = false;
    NodeAbility::Group(group)
}

/// Outlast supplies the tap and sorcery timing in addition to its mana
/// cost. Its counter goes on the activating permanent (rule 702.107).
pub(super) fn outlast(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("outlast cost")));
    };
    let mut mana = mana_only(lowering, ability, cost)?;
    if mana.symbols.as_slice() == [crate::ManaSymbol::Generic(0)] {
        mana.symbols.clear();
    }
    let mut activation = activation::empty();
    activation.mana_cost = Some(mana);
    activation.taps_source = true;
    activation.timing = crate::ActivationTiming::Sorcery;
    let node = NodeAbility::Activated(NodeActivated {
        activation,
        body: NodeBody::from_program(source_counter(ProgramKind::Resolution)),
        mana_ability: false,
        keyword: None,
        equip: false,
    });
    Ok(unlisted("Outlast", "keyword.outlast", node))
}

/// Decayed (rule 702.147): the permanent can't block, and when it attacks,
/// its controller sacrifices it at end of combat.
pub(super) fn decayed() -> NodeAbility {
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat);
    let schedule = crate::compiler_schedule::resolution::lower_boundary_only(
        crate::compiler_schedule::resolution::Recipient::Source,
        boundary,
    )
    .expect("a schedule of the source at a combat step");
    let attack = triggered(
        spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source),
        Vec::new(),
        schedule,
        Vec::new(),
        None,
    );
    let block = NodeAbility::Static(NodeStatic {
        contribution: None,
        effects: vec![crate::EffectSpec::StaticBlockPowerRestriction(
            crate::BlockPowerRestriction::Any,
        )],
        program: crate::compiler_static::static_cant_block_program(),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    });
    mechanic(
        Some("Decayed"),
        vec![
            NodePart::new(attack, "keyword.decayed", "keyword.decayed"),
            scheduled_part(
                crate::TriggerStep::EndOfCombat,
                crate::compiler_schedule::linked_controlled_sacrifice_program(),
            ),
            NodePart::new(block, "static.cant_block", "combat.cant_block"),
        ],
    )
}

/// Both Mentor and Reinforce check one target and put +1/+1 counters on it.
pub(super) fn target_counters(count: i64, kind: ProgramKind) -> vizier_rules::Program {
    let mut emitter = Emitter::default();
    let target = emitter.target(ValueType::Target);
    emitter.require(Capability::TargetValidation);
    emitter.push(Operation::ValidateTarget {
        target,
        target_spec: 1,
    });
    let counter = emitter.constant(CounterKind::PlusOnePlusOne.runtime_tag());
    let amount = emitter.constant(count);
    emitter.require(Capability::CounterChangeProposal);
    emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::CounterChange,
        inputs: vec![target, counter, amount],
    });
    emitter.finish(kind)
}

pub(super) fn mentor(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let node = triggered(
        spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source),
        vec![vocabulary::mentor_target()],
        target_counters(1, ProgramKind::TriggerResolution),
        Vec::new(),
        None,
    );
    Ok(mechanic(
        Some("Mentor"),
        vec![NodePart::new(node, "keyword.mentor", "keyword.mentor")],
    ))
}

/// Declaring the enlisted creature and tapping it are combat actions.
/// Resolution needs the captured object even if it has since left play.
pub(super) fn enlist(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let node = triggered(
        spec(TriggerEventKind::EnlistedAsAttacker, TriggerSubject::Source),
        Vec::new(),
        vizier_content_magic::enlist_resolution(),
        vec![vizier_content_magic::enlist_contribution()],
        None,
    );
    let node = with_captures(node, &[crate::TriggerCapture::EnlistedCreature]);
    Ok(mechanic(
        Some("Enlist"),
        vec![NodePart::new(node, "keyword.enlist", "keyword.enlist")],
    ))
}

#[derive(Clone, Copy)]
pub(super) enum Bearer {
    Germ,
    Rebel,
    Hero,
}

/// Each instance creates its own bearer and attaches the entering
/// Equipment to that token (rules 702.92, 702.163 and 702.182).
pub(super) fn equipment(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    bearer: Bearer,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    if lowering.host != Some(Host::EquippedCreature) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("Germ, Rebel or Hero keyword given to another Equipment"),
        ));
    }
    let (keyword, id, kind, token) = match bearer {
        Bearer::Germ => (
            "Living weapon",
            "keyword.living_weapon",
            ActionKind::TokenCreationWithSourceAttachment,
            creature_token(
                "Phyrexian Germ Token",
                vec![crate::ManaColor::Black],
                &["Phyrexian", "Germ"],
                0,
                0,
            ),
        ),
        Bearer::Rebel => (
            "For Mirrodin!",
            "keyword.for_mirrodin",
            ActionKind::TokenCreationWithSourceAttachment,
            creature_token("Rebel Token", vec![crate::ManaColor::Red], &["Rebel"], 2, 2),
        ),
        Bearer::Hero => (
            "Job select",
            "keyword.job_select",
            ActionKind::JobSelect,
            creature_token("Hero Token", Vec::new(), &["Hero"], 1, 1),
        ),
    };
    let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    trigger.to_zone = Some(AbilityZone::Battlefield);
    let mut scope = Scope::default();
    let definition = scope.emitter.parameter(ValueType::Definition);
    let controller = scope.controller();
    scope.emitter.require(Capability::CreateTokenProposal);
    operation::apply(&mut scope, kind, vec![definition, controller], 1);
    let mut node = triggered(
        trigger,
        Vec::new(),
        scope.emitter.finish(ProgramKind::TriggerResolution),
        Vec::new(),
        None,
    );
    let NodeAbility::Triggered(ability) = &mut node else {
        unreachable!("entry trigger")
    };
    ability.body.tokens.push(token);
    Ok(unlisted(keyword, id, node))
}

pub(super) fn source_counter(kind: ProgramKind) -> vizier_rules::Program {
    let mut emitter = Emitter::default();
    let source = emitter.parameter(ValueType::Target);
    let amount = emitter.constant(1);
    let counter = emitter.constant(CounterKind::PlusOnePlusOne.runtime_tag());
    emitter.require(Capability::CounterChangeProposal);
    emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::CounterChange,
        inputs: vec![source, counter, amount],
    });
    emitter.finish(kind)
}

/// Rule 702.171. Only other creatures contribute to the total.
pub(super) fn saddle(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let amount = super::constant_amount(lowering, ability, parameters)?;
    let minimum_power = u16::try_from(amount)
        .map_err(|_| lowering.refuse(TYPE, ability, NodeCapability::Slot("saddle power")))?;
    let mut activation = activation::empty();
    activation.timing = crate::ActivationTiming::Sorcery;
    activation
        .additional_costs
        .push(crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::TapCreaturesTotalPower {
                minimum_power,
                exclude_source: true,
            },
        ));
    let node = NodeAbility::Activated(NodeActivated {
        activation,
        body: NodeBody::from_program(crate::compiler_saddle::program(
            crate::AbilityKind::Activated,
        )),
        mana_ability: false,
        keyword: None,
        equip: false,
    });
    Ok(mechanic(
        Some("Saddle"),
        vec![NodePart::new(node, "keyword.saddle", "object.saddle")],
    ))
}

fn positive_amount(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<u32> {
    let amount = super::constant_amount(lowering, ability, parameters)?;
    if amount == 0 {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("positive keyword amount"),
        ));
    }
    Ok(amount)
}

/// The attacker with frenzy is the source, including when another
/// permanent grants this keyword (702.68).
pub(super) fn frenzy(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let amount = positive_amount(lowering, ability, parameters)?;
    let resolution = crate::compiler_continuous_effect::source_pump_resolution(
        &crate::NumberExpr::Constant(i64::from(amount)),
        &crate::NumberExpr::Constant(0),
        crate::EffectDuration::UntilEndOfTurn,
        ProgramKind::TriggerResolution,
    );
    let node = triggered(
        spec(TriggerEventKind::AttackerUnblocked, TriggerSubject::Source),
        Vec::new(),
        resolution,
        vec![crate::compiler_continuous_effect::source_pump_contribution()],
        None,
    );
    Ok(mechanic(
        Some("Frenzy"),
        vec![NodePart::new(node, "keyword.frenzy", "keyword.frenzy")],
    ))
}

/// Poisonous triggers once for the damaged player, independent of
/// how much combat damage was dealt (702.70).
pub(super) fn poisonous(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let amount = positive_amount(lowering, ability, parameters)?;
    let mut trigger = spec(TriggerEventKind::Damage, TriggerSubject::SourceCombatDamage);
    trigger.object_filter = Some(crate::TargetSpecPredicate::Player);
    let node = triggered(
        trigger,
        Vec::new(),
        crate::compiler_triggers::lowering::player_counter_program(CounterKind::Poison, amount),
        Vec::new(),
        None,
    );
    Ok(mechanic(
        Some("Poisonous"),
        vec![NodePart::new(
            node,
            "keyword.poisonous",
            "keyword.poisonous",
        )],
    ))
}
