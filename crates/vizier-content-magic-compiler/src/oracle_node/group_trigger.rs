//! A trigger on an event of each permanent that a filter describes. The
//! filter lowers to the shared object predicate, which the collector of the
//! event tests on each permanent that it observed.

use std::borrow::Cow;

use oracle_ir_grammar::model::ir;
use vizier_rules::{CaptureKind, ObjectPredicate, ObjectStateFact, Operation, Program, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::NodeBody;
use super::trigger::{self, NodeTrigger};
use super::{filter, targets};
use crate::gather::Gather as _;
use crate::{TargetSpecPredicate, TriggerEventKind, TriggerSpec, TriggerSubject};
use vizier_content_magic::RegionCardType;

/// Call this only for an event whose collector tests the filter. The subject
/// is every matching permanent, or the one creature that attacks alone.
pub(super) fn lower(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    event: TriggerEventKind,
    subject: TriggerSubject,
) -> Lowered<NodeTrigger> {
    // Outside the battlefield only a card in a graveyard has a collector, for
    // the declaration of attackers (rule 113.6k).
    let from_graveyard = lowering.graveyard_only()
        && event == TriggerEventKind::AttackersDeclared
        && subject == TriggerSubject::Any;
    if !lowering.battlefield_only() && !from_graveyard {
        return Err(lowering.field("objects", |lowering| {
            lowering.refuse(
                "ObjectFilter",
                objects,
                NodeCapability::Engine(
                    "trigger subscription that tests its subject with a predicate",
                ),
            )
        }));
    }
    let predicate = lowering.field("objects", |lowering| {
        let filter = filter::lower_reading(
            lowering,
            &mut Scope::default(),
            filter::Reads {
                source: true,
                names: true,
                ..filter::Reads::default()
            },
            objects,
        )?;
        // Block triggers are collected before the block state commits.
        if matches!(
            event,
            TriggerEventKind::AttackerUnblocked
                | TriggerEventKind::BecomesBlocking
                | TriggerEventKind::BecomesBlocked
        ) && filter.predicate.as_ref().is_some_and(reads_block_state)
        {
            return Err(lowering.refuse(
                "ObjectFilter",
                objects,
                NodeCapability::Engine("block state during the declaration"),
            ));
        }
        permanents(lowering, objects, filter)
    })?;
    let mut spec = trigger::spec(event, subject);
    spec.object_filter = Some(predicate);
    Ok(NodeTrigger::single(spec, true))
}

/// The test that an observer makes on each permanent. "A permanent" tests
/// nothing else: every permanent has a permanent type (rule 110.4).
pub(super) fn permanents(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
    mut filter: filter::Filter,
) -> Lowered<TargetSpecPredicate> {
    filter
        .predicate
        .get_or_insert(ObjectPredicate::CardTypes(RegionCardType::PERMANENT_MASK));
    targets::matching(vizier_content_magic::TargetObjectDomain::Permanent, filter)
        .map(|(_, predicate)| predicate)
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectFilter",
                objects,
                NodeCapability::Engine(
                    "trigger subscription that tests its subject with a predicate",
                ),
            )
        })
}

pub(super) fn reads_block_state(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::Blocking
            | ObjectPredicate::State(ObjectStateFact::Blocked | ObjectStateFact::Unblocked)
    ) || predicate.children().iter().any(reads_block_state)
}

/// Whether the engine's collector treats each matching permanent as a
/// subject of this trigger.
pub(super) fn is_described(spec: &TriggerSpec) -> bool {
    matches!(
        (spec.event, spec.subject),
        (
            TriggerEventKind::AttackersDeclared
                | TriggerEventKind::AttackerUnblocked
                | TriggerEventKind::BecomesBlocking
                | TriggerEventKind::BecomesBlocked
                | TriggerEventKind::PermanentTapped
                | TriggerEventKind::BecomesUntapped
                | TriggerEventKind::TurnsFaceUp
                | TriggerEventKind::Transforms
                | TriggerEventKind::Mutates
                | TriggerEventKind::Specializes
                | TriggerEventKind::BecomesTarget
                | TriggerEventKind::CountersPlaced(_)
                | TriggerEventKind::AnyCountersPlaced
                | TriggerEventKind::CounterPlaced(_)
                | TriggerEventKind::CountersRemoved(_)
                | TriggerEventKind::AnyCountersRemoved
                | TriggerEventKind::CounterRemoved(_)
                | TriggerEventKind::PlayerAction(crate::PlayerAction::TurnFaceUp),
            TriggerSubject::Any
        ) | (
            TriggerEventKind::AttackersDeclared,
            TriggerSubject::LoneAttacker
        )
    ) && matches!(
        spec.object_filter,
        Some(TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            ..
        })
    )
}

/// The collector keeps the described permanent. An object parameter of the
/// body must be that permanent or the marked source of the ability. Without
/// this check the permanent could fill another operand.
pub(super) fn check(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &NodeTrigger,
    announced: bool,
    body: &NodeBody,
) -> Lowered<()> {
    if !std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .any(is_described)
    {
        return Ok(());
    }
    // A body names "it" when the frame bound the permanent, also beside
    // targets, or when one event has no targets to take.
    // The spell or ability that chose the target is stored in place of the
    // permanent.
    let observed = usize::from(
        body.observed_permanent.is_some()
            || body.targeting_stack_read
            || (!announced && trigger.alternatives.is_empty()),
    );
    let modes = body
        .modes
        .iter()
        .flat_map(|modes| modes.modes.iter().map(|mode| &mode.program));
    let branches = body
        .payment_branches
        .iter()
        .flat_map(|branches| [&branches.0, &branches.1]);
    let mut programs = std::iter::once(&body.program)
        .chain(modes)
        .chain(body.payment_preparation.as_deref())
        .chain(branches)
        .chain(body.payment_alternate.as_ref());
    if programs.any(|program| unmarked_objects(program) > observed) {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Binding("described event object"),
        ));
    }
    Ok(())
}

/// Object parameters that no capture marks as the source of the ability.
fn unmarked_objects(program: &Program) -> usize {
    program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Object)
        .filter(|parameter| {
            !program.operations.iter().any(|operation| {
                matches!(operation, Operation::Capture { capture_tag, value }
                if value == *parameter
                    && *capture_tag != vizier_rules::DAMAGE_SOURCE_CAPTURE
                    && program.captures.iter().any(|capture| {
                        capture.tag == *capture_tag
                            && capture.kind == CaptureKind::SourceAtCreation
                    }))
            })
        })
        .count()
}

/// "A face-down creature you control is turned face up" describes the
/// permanent before it turns. Only a face-down one can turn (rule 708.8), and
/// the collector reads the permanent after it turned.
pub(super) fn before_turning(objects: &ir::ObjectFilter) -> Cow<'_, ir::ObjectFilter> {
    let face_down = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::State(ir::ObjectState::FaceDown))
    };
    if let ir::ObjectFilter::AllOf(parts) = objects
        && parts.iter().any(face_down)
    {
        Cow::Owned(ir::ObjectFilter::AllOf(
            parts
                .iter()
                .filter(|part| !face_down(part))
                .cloned()
                .gather(),
        ))
    } else {
        Cow::Borrowed(objects)
    }
}
