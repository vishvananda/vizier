//! The four abilities of the Ring emblem (rule 701.54c). No card prints
//! them, so they are stated here and lowered by the ordinary owners.
//!
//! Each triggered ability takes its body from the lowering of an ability with
//! the same instructions. Its trigger then watches the Ring-bearer from the
//! command zone, where the engine's Ring observer reads it. The emblem has an
//! ability of level N once the Ring has tempted its player N times.
//!
//! Work: four abilities, once for each catalog that holds a temptation.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_content_magic::{RulesTextToken, StaticObjectFilter, Supertype, TargetObjectDomain};
use vizier_rules::{
    ContributionKind, ObjectPredicate, ObjectStateFact, Operation, ProgramKind, RestrictionKind,
    Ruleset,
};

use super::context::Lowering;
use super::emit::Emitter;
use super::{NodeAbility, compiled, frame, static_ability, trigger};
use crate::gather::Gather as _;
use crate::{
    AbilityZone, CompiledAbility, SourceDisplay, SourceToken, StaticControllerScope,
    StaticObjectRelation, StaticPermanentSelector, TargetSpecPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};

const LEGENDARY: &str =
    "Your Ring-bearer is legendary and can't be blocked by creatures with greater power.";
const ATTACKS: &str = "Whenever your Ring-bearer attacks, draw a card, then discard a card.";
const BLOCKED: &str = "Whenever your Ring-bearer becomes blocked by a creature, the blocking \
                       creature's controller sacrifices it at end of combat.";
const DAMAGE: &str =
    "Whenever your Ring-bearer deals combat damage to a player, each opponent loses 3 life.";

pub(crate) fn abilities(ruleset: &Ruleset) -> Result<Vec<CompiledAbility>, String> {
    let mut abilities = compile(0, None, LEGENDARY, legendary(), ruleset)?;
    let attack = body(
        ruleset,
        upkeep(),
        vec![
            ir::Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(1),
            },
            ir::Operation::Discard {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(1),
                random: false,
            },
        ],
    )?;
    let attack = watching(
        attack,
        TriggerEventKind::AttackersDeclared,
        TriggerSubject::Any,
    )?;
    abilities.extend(compile(1, Some(2), ATTACKS, attack, ruleset)?);
    let blocked = body(
        ruleset,
        becomes_blocked(),
        vec![sacrifice_at_end_of_combat()],
    )?;
    let blocked = watching(
        blocked,
        TriggerEventKind::CombatBlock,
        TriggerSubject::CombatAttacker,
    )?;
    abilities.extend(compile(2, Some(3), BLOCKED, blocked, ruleset)?);
    let damage = body(
        ruleset,
        upkeep(),
        vec![ir::Operation::LoseLife {
            players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(3),
        }],
    )?;
    let damage = watching(damage, TriggerEventKind::Damage, TriggerSubject::Any)?;
    abilities.extend(compile(3, Some(4), DAMAGE, damage, ruleset)?);
    Ok(abilities)
}

fn compile(
    ordinal: u32,
    level: Option<u32>,
    text: &str,
    ability: NodeAbility,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledAbility>, String> {
    let display = SourceDisplay {
        tokens: vec![SourceToken::Fixed(RulesTextToken::Text(text.to_owned()))],
    };
    let mut abilities = compiled::compiled_ability(
        0,
        usize::try_from(ordinal).map_err(|_| "Ring ability ordinal")?,
        ordinal,
        text.to_owned(),
        display,
        ability,
        ruleset,
    )
    .map_err(|error| format!("invalid Ring ability {ordinal}: {error}"))?;
    // The level gates the ability of the emblem, not the delayed trigger that
    // it creates.
    for ability in abilities.iter_mut().filter(|ability| ability.intrinsic) {
        ability.class_level = level;
    }
    Ok(abilities)
}

/// The static ability of the first temptation.
fn legendary() -> NodeAbility {
    let mut emitter = Emitter::default();
    let supertype = emitter.constant(Supertype::Legendary.runtime_tag());
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::GrantSupertype,
        inputs: vec![supertype],
    });
    emitter.push(Operation::EmitRestriction {
        kind: RestrictionKind::CantBeBlockedByGreaterPower,
        inputs: Vec::new(),
    });
    let selector = StaticPermanentSelector {
        permanent_types: Vec::new(),
        type_match: crate::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::SourceController,
        tapped: None,
        source_tapped: None,
        object_filter: Some(StaticObjectFilter::State(ObjectStateFact::RingBearer)),
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::Any,
        predicate: None,
    };
    let mut node = static_ability::selected_contribution(
        selector,
        emitter.finish(ProgramKind::ContinuousContribution),
        Vec::new(),
        false,
    );
    node.zones = Some(vec![AbilityZone::Command]);
    NodeAbility::Static(node)
}

/// The resolution of an ability with these instructions after this event.
fn body(
    ruleset: &Ruleset,
    event: ir::EventSpec,
    operations: Vec<ir::Operation>,
) -> Result<NodeAbility, String> {
    let ability = ir::Ability::Triggered {
        event,
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement: ir::Announcement {
            targets: Vec::new(),
            modes: None,
        },
        body: program(operations),
        resolution_exception: None,
    };
    let mut lowering = Lowering::default();
    lowering.ruleset = Some(ruleset);
    frame::lower_ability(&mut lowering, &ability).map_err(|_| {
        format!(
            "a Ring ability does not lower: {:?}",
            lowering.into_refusals()
        )
    })
}

fn program(operations: Vec<ir::Operation>) -> ir::Program {
    ir::Program {
        instructions: (0_u32..)
            .zip(operations)
            .map(|(result, operation)| ir::Instruction::Effect {
                result: ir::ResultId(result),
                operation,
            })
            .gather(),
    }
}

/// Put the body behind a trigger that watches the Ring-bearer.
fn watching(
    ability: NodeAbility,
    event: TriggerEventKind,
    subject: TriggerSubject,
) -> Result<NodeAbility, String> {
    let NodeAbility::Triggered(mut triggered) = ability else {
        return Err("a Ring ability is not a triggered ability".to_owned());
    };
    let mut spec = trigger::spec(event, subject);
    spec.controller_scope = TriggerControllerScope::SourceController;
    spec.object_filter = Some(TargetSpecPredicate::ObjectMatching {
        domain: TargetObjectDomain::Permanent,
        predicate: ObjectPredicate::State(ObjectStateFact::RingBearer),
        inputs: Vec::new(),
    });
    triggered.trigger.spec = spec;
    triggered.trigger.alternatives = Vec::new();
    triggered.trigger.reads_source = false;
    triggered.zones = Some(vec![AbilityZone::Command]);
    Ok(NodeAbility::Triggered(triggered))
}

fn upkeep() -> ir::EventSpec {
    ir::EventSpec::Turn {
        point: ir::TurnPoint::UpkeepBegins,
        players: ir::PlayerSet::All,
    }
}

fn becomes_blocked() -> ir::EventSpec {
    ir::EventSpec::Pair {
        event: ir::PairEvent::BecomesBlockedBy,
        objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        others: ir::ObjectFilter::CardType(CardType::Creature),
    }
}

/// "The blocking creature's controller sacrifices it at end of combat."
fn sacrifice_at_end_of_combat() -> ir::Operation {
    let blocker = ir::ObjectRef::BlockPair(ir::BlockRole::Blocker);
    ir::Operation::CreateDelayedTrigger {
        event: Box::new(ir::EventSpec::Turn {
            point: ir::TurnPoint::CombatEnds,
            players: ir::PlayerSet::All,
        }),
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body: program(vec![ir::Operation::Sacrifice {
            players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(Box::new(blocker.clone()))),
            objects: ir::ObjectSet::One(blocker),
            choose: None,
        }]),
    }
}
