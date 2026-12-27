//! The modes of a triggered ability. A player chooses them as the ability is
//! put on the stack (rule 603.3c), so the program of a mode reads only what
//! the ability itself holds: its targets, its source and its controller.

use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{CaptureKind, CaptureSpec, Operation, Program, Register, ValueType};

use super::{Frame, NodeBody, NodeCapability, NodeMode, TYPE};
use crate::oracle_node::bindings::EventPlayer;
use crate::oracle_node::context::{Lowered, Lowering};
use crate::oracle_node::ir;
use crate::oracle_node::trigger::NodeTrigger;

/// Bind the inputs of each mode of a trigger whose event supplies no inputs of
/// its own to modes. The work is linear in the modes and their parameters.
pub(super) fn bind(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    frame: Frame,
    trigger: &NodeTrigger,
    body: &mut NodeBody,
) -> Lowered<()> {
    if trigger.supports_modes() {
        // These events supply their inputs to a mode as they are.
        let reads_player = body
            .modes
            .as_ref()
            .is_some_and(|modes| modes.modes.iter().any(|mode| mode.event_player.is_some()));
        if reads_player {
            return Err(refuse_event_value(lowering, ability));
        }
        return Ok(());
    }
    let Some(modes) = body.modes.as_mut() else {
        return Ok(());
    };
    // Such an event can name a second permanent, which a mode cannot keep.
    let pair = matches!(frame, Frame::Triggered { pair: Some(_), .. });
    let observed = match frame {
        Frame::Triggered {
            observed_permanent, ..
        } => observed_permanent,
        Frame::Spell
        | Frame::Activated { .. }
        | Frame::AuraSuccessor
        | Frame::SourceDeparture { .. }
        | Frame::ObservedDeparture => None,
    };
    // A value of the event has no parameter here. The program of a mode
    // would read such a parameter as the source or the controller.
    let source_subject = matches!(
        frame,
        Frame::Triggered {
            source_subject: true,
            ..
        }
    );
    let holds_player = matches!(
        frame,
        Frame::Triggered {
            event_player: EventPlayer::Available,
            ..
        }
    );
    let holds_subject = source_subject || observed.is_some() || super::observes_cast(frame);
    if reads_event(ability, holds_subject, holds_player) {
        return Err(refuse_event_value(lowering, ability));
    }
    // An entry or a departure stores its object as a capture, which the
    // catalog checks on the program of the ability. That program is the one
    // of the first mode that reads the object. An ability with no chosen
    // mode has no such program.
    let captured_read = observed
        .is_some_and(|observed| !observed.captures().is_empty())
        .then(|| modes.modes.iter().position(|mode| mode.reads_event_object))
        .flatten();
    if captured_read.is_some() && modes.minimum == 0 {
        return Err(refuse_event_value(lowering, ability));
    }
    for mode in &mut modes.modes {
        bind_mode(lowering, ability, pair, mode)?;
    }
    if !body.program.operations.is_empty()
        && let Some(primary) = modes.modes.get(captured_read.unwrap_or(0))
    {
        body.program = primary.program.clone();
        body.event_player = primary.event_player;
    }
    Ok(())
}

fn bind_mode(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    pair: bool,
    mode: &mut NodeMode,
) -> Lowered<()> {
    let mut own = NodeBody {
        targets: mode.targets.clone(),
        ..NodeBody::from_program(mode.program.clone())
    };
    own.event_player = mode.event_player;
    // "You" is the controller of the ability, whoever the event names.
    super::bind_controller(lowering, &mut own)?;
    let mut program = own.program;
    let mut objects = Vec::new();
    let mut unheld = false;
    for parameter in &program.parameters {
        match parameter.value_type {
            ValueType::Object => objects.push(*parameter),
            ValueType::Player | ValueType::Target | ValueType::Definition | ValueType::Ability => {}
            ValueType::Bool
            | ValueType::Int
            | ValueType::ObjectSet
            | ValueType::Region
            | ValueType::TargetSet
            | ValueType::Cost
            | ValueType::Payment
            | ValueType::Characteristics
            | ValueType::Duration
            | ValueType::ScheduleBoundary
            | ValueType::EventProposal
            | ValueType::EventSet
            | ValueType::DecisionOptionSet
            | ValueType::Visibility
            | ValueType::Unit
            | ValueType::PlayerSet
            | ValueType::Subtype
            | ValueType::DamageResult
            | ValueType::EntryValueDomain
            | ValueType::VoteDomain
            | ValueType::CapturedRule
            | ValueType::CombatMembership
            | ValueType::CardName
            | ValueType::Color
            | ValueType::BasicLandType
            | ValueType::CounterKind => unheld = true,
        }
    }
    // A mode names one object: the permanent of the event, which the engine
    // reads from the event, or the source.
    let held = !unheld
        && match objects.as_slice() {
            [] => true,
            [_] if mode.reads_event_object => !pair,
            [source] => !pair && hold_source(&mut program, *source),
            [_, _, ..] => false,
        };
    if !held {
        return Err(refuse_event_value(lowering, ability));
    }
    mode.program = program;
    Ok(())
}

fn refuse_event_value(
    lowering: &mut Lowering,
    ability: &ir::Ability,
) -> crate::oracle_node::context::Refused {
    lowering.refuse(
        TYPE,
        ability,
        NodeCapability::Engine("modal trigger mode that reads an event value"),
    )
}

/// Whether a mode names an object or a player that no parameter of a mode
/// can hold. The work is linear in the size of the modes.
fn reads_event(ability: &ir::Ability, holds_subject: bool, holds_player: bool) -> bool {
    let ir::Ability::Triggered { announcement, .. } = ability else {
        return false;
    };
    let mut read = EventRead {
        holds_subject,
        holds_player,
        found: false,
    };
    if let Some(selection) = &announcement.modes {
        selection.options.walk(&mut read);
    }
    read.found
}

struct EventRead {
    /// The subject of each event is the source of the ability, or the frame
    /// binds the permanent or the cast spell of the event.
    holds_subject: bool,
    /// The ability stores the player of its event.
    holds_player: bool,
    found: bool,
}

impl Visitor for EventRead {
    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.found |= matches!(
            object,
            ir::ObjectRef::EventOther
                | ir::ObjectRef::EventDestination
                | ir::ObjectRef::EventStackObject
                | ir::ObjectRef::Damage(..)
                | ir::ObjectRef::BlockPair(..)
        ) || !self.holds_subject && matches!(object, ir::ObjectRef::EventSubject);
        true
    }

    fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
        self.found |= matches!(player, ir::PlayerRef::EventOtherPlayer)
            || !self.holds_player && matches!(player, ir::PlayerRef::EventSubject);
        true
    }
}

/// Record that `source` is the source of the ability, which the engine reads
/// from the source capture and not from the objects of the event.
fn hold_source(program: &mut Program, source: Register) -> bool {
    let held = |capture: &CaptureSpec| {
        capture.kind == CaptureKind::SourceAtCreation
            && program.operations.iter().any(|operation| {
                matches!(operation, Operation::Capture { capture_tag, value }
                    if *capture_tag == capture.tag && *value == source)
            })
    };
    if program.captures.iter().any(held) {
        return true;
    }
    // Another value of the mode can hold the first tag: a permission to cast
    // keeps the controller of the ability.
    let Some(tag) = (0..8).find(|tag| program.captures.iter().all(|capture| capture.tag != *tag))
    else {
        return false;
    };
    program.captures.push(CaptureSpec {
        tag,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    });
    program.operations.insert(
        0,
        Operation::Capture {
            capture_tag: tag,
            value: source,
        },
    );
    true
}
