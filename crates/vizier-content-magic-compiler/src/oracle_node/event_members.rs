//! Owner of the members of a grouped event: "those creatures", "them" and
//! "that many" after "whenever one or more" (rule 603.2c). The trigger stores
//! each member once, as one list. A count or a value reads the whole list, a
//! member that left as it last existed (rule 608.2h). An action takes only the
//! members that are still where the event left them (rule 400.7).
//!
//! Work: the collector of the event makes one pass over its members, and each
//! read of the list one pass over the stored members.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::event_members::{groups_dealers, hides_members};
use vizier_rules::{Capability, Operation, Register, SelectorKind, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::{self, Objects};
use super::trigger::NodeTrigger;
use super::{event_attack, filter, frame};
use crate::{
    AbilityZone, TriggerCapture, TriggerEventKind, TriggerObservationCondition, TriggerSpec,
    TriggerSubject,
};

/// Where the members are when the trigger resolves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    /// The event left them on the battlefield or in a public zone.
    Present,
    /// The event removed them from the battlefield or a graveyard.
    Departed,
    /// The sources of the damage that one observation of a watch holds.
    Dealers,
}

impl Group {
    /// Whether the set names these members.
    fn names(self, objects: &ir::ObjectSet) -> bool {
        match self {
            Self::Present | Self::Departed => matches!(objects, ir::ObjectSet::EventGroup),
            Self::Dealers => matches!(objects, ir::ObjectSet::Damage(ir::DamageSubject::Source)),
        }
    }
}

/// The graveyard that the event's move crossed, which says what "those cards"
/// of a graveyard measure can name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Crossing {
    Left,
    Entered,
}

impl Crossing {
    fn of(from: Option<AbilityZone>, to: Option<AbilityZone>) -> Option<Self> {
        match (
            from == Some(AbilityZone::Graveyard),
            to == Some(AbilityZone::Graveyard),
        ) {
            (true, false) => Some(Self::Left),
            (false, true) => Some(Self::Entered),
            (true, true) | (false, false) => None,
        }
    }
}

/// The members that one program can read.
#[derive(Clone, Copy, Debug)]
pub(super) struct Members {
    group: Group,
    crossing: Option<Crossing>,
    /// The one set input of the program that holds them.
    input: Option<Register>,
}

impl Members {
    #[cfg(test)]
    pub(super) fn crossed(crossing: Option<Crossing>) -> Self {
        Self {
            group: Group::Departed,
            crossing,
            input: None,
        }
    }
    /// The program's input that holds them, once an instruction read it.
    pub(super) fn input(self) -> Option<Register> {
        self.input
    }
    /// How the event's move crossed a graveyard, if it did.
    pub(super) fn crossing(self) -> Option<Crossing> {
        self.crossing
    }
}

/// The members that the trigger of a body offers to the body's program.
pub(super) fn kept(trigger: &NodeTrigger) -> Option<Members> {
    Some(Members {
        group: group(trigger)?,
        crossing: Crossing::of(trigger.spec.from_zone, trigger.spec.to_zone),
        input: None,
    })
}

/// The members that the trigger of a body can keep. A declaration of
/// attackers is one event also when the subscription does not yet group it.
pub(super) fn group(trigger: &NodeTrigger) -> Option<Group> {
    let spec = &trigger.spec;
    if let TriggerSubject::MatchingDamage(watch) = spec.subject {
        let one = trigger.alternatives.is_empty() && spec.additional_events.is_empty();
        return (one && groups_dealers(watch)).then_some(Group::Dealers);
    }
    // "Those creatures" of a spell that targets them: the cast observer
    // takes them from the announced targets (rule 601.2c).
    if targeted_by_spell(spec) || manifest_dread(spec) {
        return trigger.alternatives.is_empty().then_some(Group::Present);
    }
    let grouped = spec.subject == TriggerSubject::SimultaneousMatching
        || spec.event == TriggerEventKind::AttackersDeclared && spec.subject == TriggerSubject::Any;
    if !grouped
        || !trigger.alternatives.is_empty()
        || !spec.additional_events.is_empty()
        || hides_members(spec.from_zone, spec.to_zone)
    {
        return None;
    }
    Some(
        if spec.to_zone != Some(AbilityZone::Battlefield)
            && matches!(
                spec.from_zone,
                Some(AbilityZone::Battlefield | AbilityZone::Graveyard)
            )
        {
            Group::Departed
        } else {
            Group::Present
        },
    )
}

// Rule 701.62. The player performs one action, even with an empty
// library. Its members are the cards it actually put into that graveyard.
fn manifest_dread(spec: &TriggerSpec) -> bool {
    spec.event == TriggerEventKind::PlayerAction(crate::PlayerAction::ManifestDread)
        && spec.subject == TriggerSubject::Any
        && spec.additional_events.is_empty()
        && spec.object_filter.is_none()
}

fn targeted_by_spell(spec: &TriggerSpec) -> bool {
    spec.event == TriggerEventKind::SpellCast
        && spec.additional_events.is_empty()
        && matches!(
            spec.observation_condition,
            Some(TriggerObservationCondition::SpellTargetsPermanentTypes(_))
        )
}

fn input(lowering: &mut Lowering, scope: &mut Scope) -> Option<(Group, Register)> {
    let members = scope.event_members.as_mut()?;
    let register = *members
        .input
        .get_or_insert_with(|| scope.emitter.parameter(ValueType::ObjectSet));
    lowering.event_members_read = true;
    Some((members.group, register))
}

/// Every member, for a reader that does not act on them. `None` when the set
/// is not the event's, or the program has no members.
pub(super) fn all(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Register> {
    if !scope.event_members?.group.names(objects) {
        return None;
    }
    input(lowering, scope).map(|(_, register)| register)
}

/// The members that an instruction acts on.
pub(super) fn acted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    if !scope.event_members?.group.names(objects) {
        return None;
    }
    let (group, all) = input(lowering, scope)?;
    if group == Group::Departed {
        return Some(Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("action on the members that left their zone"),
        )));
    }
    let present = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: present,
        selector: SelectorKind::PresentObjects,
        inputs: vec![all],
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    });
    Some(Ok(Objects::Set(
        present,
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    )))
}

/// The members in a graveyard that fit a description (rule 608.2d). `None`
/// when the set is not a description of the event's members there.
pub(super) fn described(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    let ir::ObjectSet::Matching {
        objects: inner,
        filter,
    } = objects
    else {
        return None;
    };
    let ir::ObjectSet::InZone {
        objects: members,
        zone: ir::EventZone::Graveyard,
    } = inner.as_ref()
    else {
        return None;
    };
    scope.event_members?.group.names(members).then(|| {
        let filter = lowering.field("filter", |lowering| {
            filter::lower_filter(lowering, scope, filter)
        })?;
        // A member that left the graveyard is a new object (rule 400.7), so
        // the members that are present are there still.
        let Some(Objects::Set(set, maximum)) = acted(lowering, scope, members).transpose()? else {
            return Err(lowering.refuse(
                "ObjectSet",
                inner,
                NodeCapability::Slot("set of members"),
            ));
        };
        let out = objects::select_matching(lowering, scope, set, maximum, filter)?;
        Ok(Objects::Set(out, maximum))
    })
}

/// The only condition of the trigger is that its controller is the monarch
/// as the event happens ("while you're the monarch"). It reads no member, so
/// the body still gets every one. A turn condition has no run yet: the one
/// card that prints it is a plane whose program the catalog refuses.
pub(super) fn guards_the_event_alone(ability: &ir::Ability) -> bool {
    let ir::Ability::Triggered {
        event: ir::EventSpec::Filtered { condition, .. },
        intervening_if: None,
        ..
    } = ability
    else {
        return false;
    };
    matches!(
        condition,
        ir::Condition::PlayerState {
            player: ir::PlayerRef::AbilityController,
            state: ir::PlayerState::Monarch,
        }
    )
}

/// Make the trigger of a body that read the members keep them. The list takes
/// the place of each other value that the trigger could store.
pub(super) fn keep(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut NodeTrigger,
    body: &frame::NodeBody,
    guarded: bool,
    limited: bool,
) -> Lowered<()> {
    let ir::Ability::Triggered { event, .. } = ability else {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Lowering));
    };
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse("Ability", ability, NodeCapability::Engine(gap)))
    };
    // The condition reads the event before the trigger stores its members.
    if guarded {
        return refuse(lowering, "grouped members under a trigger condition");
    }
    // The collector of a departure that triggers once stores no member.
    if limited && group(trigger) == Some(Group::Departed) {
        return refuse(lowering, "limited departure trigger with its members");
    }
    if body.modes.is_some()
        || body.payment.is_some()
        || body.payment_preparation.is_some()
        || body.payment_branches.is_some()
        || body.payment_alternate.is_some()
        || body.controller_sacrifice.is_some()
        || body.spell_payment.is_some()
        || body.event_player.is_some()
        || body.observed_permanent.is_some()
        || body.event_amount_read
        || body.event_successor_read
        || body.exploit_read
        || body.activated_stack_read
        || body
            .program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == ValueType::ObjectSet)
            .count()
            != 1
    {
        return refuse(lowering, "grouped members beside another resolution input");
    }
    if trigger.spec.subject != TriggerSubject::SimultaneousMatching
        && group(trigger) != Some(Group::Dealers)
        && !targeted_by_spell(&trigger.spec)
        && !manifest_dread(&trigger.spec)
    {
        group_attackers(lowering, event, trigger)?;
    }
    trigger.captures = Some(vec![TriggerCapture::EventMembers]);
    Ok(())
}

/// A body that names the attackers needs the subscription that tests each of
/// them, "whenever one or more creatures attack" (rule 508.3).
fn group_attackers(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    trigger: &mut NodeTrigger,
) -> Lowered<()> {
    if trigger.spec.observation_condition.is_none()
        && let ir::EventSpec::Batch {
            event: inner,
            per: ir::BatchPer::Whole,
            count: None,
            including: None,
        } = event
        && let ir::EventSpec::Attack {
            attackers,
            by,
            defenders: ir::AttackDefenders::Any,
        } = inner.as_ref()
    {
        let grouped = event_attack::group_declaration(lowering, attackers, by.as_ref(), 1, false)?;
        trigger.spec.subject = grouped.spec.subject;
        trigger.spec.object_filter = grouped.spec.object_filter;
        trigger.spec.controller_scope = grouped.spec.controller_scope;
        return Ok(());
    }
    Err(lowering.refuse(
        "EventSpec",
        event,
        NodeCapability::Engine("members of this attack event"),
    ))
}
