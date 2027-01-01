//! The values that a trigger event supplies to its resolving body.
use super::{EventPlayer, Frame, NodeTrigger, captures, ir, observes_other_player, staged};

/// The source attacks the same defender when either block status
/// becomes known. A creature that blocks supplies no defender.
pub(super) fn supplies_defender(event: crate::TriggerEventKind) -> bool {
    use crate::TriggerEventKind;
    matches!(
        event,
        TriggerEventKind::AttackersDeclared
            | TriggerEventKind::BecomesBlocked
            | TriggerEventKind::AttackerUnblocked
    )
}

/// Flags describing how a trigger's event condition affects its frame.
#[derive(Clone, Copy)]
pub(super) struct TriggerFrameOptions {
    pub(super) unconditional: bool,
    pub(super) tested_at_event: bool,
    pub(super) card_readable: bool,
}

/// Choose the bindings the event makes available to the resolving body.
/// A refused event still gets a body audit, with no implicit event values.
pub(super) fn trigger_frame(
    host: Option<super::super::context::Host>,
    trigger: Option<&mut NodeTrigger>,
    unconditional: bool,
    card_readable: bool,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Frame {
    frame_by_role(
        host,
        trigger,
        TriggerFrameOptions {
            unconditional,
            tested_at_event: false,
            card_readable,
        },
        announcement,
        body,
        false,
    )
}

/// "At the beginning of each (other) player's step", without a condition.
fn other_players_step(trigger: &NodeTrigger) -> bool {
    let spec = &trigger.spec;
    spec.event == crate::TriggerEventKind::StepOrPhase
        && observes_other_player(spec)
        && spec.additional_events.is_empty()
        && spec.observation_condition.is_none()
        && trigger.captures.is_none()
}

/// "Whenever a player casts a spell", without a condition.
fn any_spell_cast(trigger: &NodeTrigger) -> bool {
    let spec = &trigger.spec;
    spec.event == crate::TriggerEventKind::SpellCast
        && spec.subject == crate::TriggerSubject::Any
        && spec.controller_scope == crate::TriggerControllerScope::Any
        && spec.object_filter == Some(crate::TargetSpecPredicate::Spell)
        && spec.additional_events.is_empty()
        && spec.observation_condition.is_none()
        && trigger.captures.is_none()
}

/// A copy stores its controller only for the role that the program names
/// (rule 707.10), so the cast that the copy joins names it the same way.
fn observes_copies(spec: &crate::TriggerSpec) -> bool {
    use crate::TriggerEventKind::SpellCopied;
    spec.event == SpellCopied || spec.additional_events.contains(&SpellCopied)
}

/// "Whenever this or another permanent dies".
fn observes_deaths(trigger: &NodeTrigger) -> bool {
    let spec = &trigger.spec;
    spec.event == crate::TriggerEventKind::ZoneChange
        && spec.subject == crate::TriggerSubject::SourceOrMatching
        && spec.from_zone == Some(crate::AbilityZone::Battlefield)
        && spec.to_zone == Some(crate::AbilityZone::Graveyard)
        && trigger.captures.as_deref() == Some(&[crate::TriggerCapture::ZoneChangePredecessor])
}

/// Whether the body alone takes event inputs: no intervening "if", or one
/// that reads the fixed record of a cast.
fn body_binds_alone(spec: &crate::TriggerSpec) -> bool {
    matches!(
        spec.intervening_condition,
        None | Some(crate::TriggerConditionSpec::CastFact(_))
    )
}

fn departure_frame(
    host: Option<super::super::context::Host>,
    trigger: &mut NodeTrigger,
    options: TriggerFrameOptions,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Frame> {
    use crate::{AbilityZone, TriggerCapture, TriggerEventKind, TriggerSubject};
    let spec = &trigger.spec;
    let single = trigger.alternatives.is_empty();
    let source_changes_zone =
        spec.event == TriggerEventKind::ZoneChange && spec.subject == TriggerSubject::Source;
    let departs = single
        && source_changes_zone
        && (spec.from_zone == Some(AbilityZone::Battlefield)
            || (spec.from_zone.is_none() && spec.to_zone == Some(AbilityZone::Graveyard)));
    if staged::attached_departure(trigger)
        && staged::aura_successor(host, trigger, options.unconditional, announcement, body)
    {
        trigger.spec.zone_change_reason = crate::ZoneChangeReasonFilter::DiesOrExiled;
        trigger.captures = Some(vec![TriggerCapture::SourceZoneChangeSuccessor]);
        return Some(Frame::AuraSuccessor);
    }
    if departs {
        return Some(Frame::SourceDeparture {
            battlefield: spec.from_zone == Some(AbilityZone::Battlefield),
            successor_zone: captures::event_successor_zone(
                trigger,
                options.card_readable,
                announcement,
            ),
        });
    }
    (single && observes_deaths(trigger)).then_some(Frame::ObservedDeparture)
}

/// [`trigger_frame`], with the player of the event named by role where
/// `by_role` is set and every observer supplies it.
pub(super) fn frame_by_role(
    host: Option<super::super::context::Host>,
    trigger: Option<&mut NodeTrigger>,
    options: TriggerFrameOptions,
    announcement: &ir::Announcement,
    body: &ir::Program,
    by_role: bool,
) -> Frame {
    use crate::{AbilityZone, TriggerEventKind, TriggerSubject};
    let TriggerFrameOptions {
        unconditional,
        card_readable,
        ..
    } = options;
    let Some(trigger) = trigger else {
        // The event is refused already. Its body reads the source as any
        // triggered body can, so only its own gaps are reported.
        let mut frame = captures::unbound_trigger();
        if let Frame::Triggered { reads_source, .. } = &mut frame {
            *reads_source = true;
        }
        return frame;
    };
    if let Some(frame) = departure_frame(host, trigger, options, announcement, body) {
        return frame;
    }
    let spec = &trigger.spec;
    let single = trigger.alternatives.is_empty();
    let source_changes_zone =
        spec.event == TriggerEventKind::ZoneChange && spec.subject == TriggerSubject::Source;
    let host_departs = staged::attached_departure(trigger);
    let event_player = trigger_event_player(trigger, options, announcement, by_role);
    let damage_amount = captures::event_amount(trigger, unconditional, announcement);
    Frame::Triggered {
        reads_source: trigger.reads_source,
        clash_outcome: captures::clash_outcome(trigger, unconditional, announcement),
        finished_vote: single
            && unconditional
            && spec.event == TriggerEventKind::FinishVoting
            && spec.additional_events.is_empty()
            && announcement.targets.is_empty()
            && announcement.modes.is_none(),
        // A joined observer may see the source enter or the object related
        // to that source die. Both retain the ability source, but the latter
        // does not make it a live battlefield permanent.
        identity_source: !single
            && std::iter::once(spec)
                .chain(&trigger.alternatives)
                .all(|event| {
                    event.subject == TriggerSubject::Source
                        || event.observation_condition
                            == Some(crate::TriggerObservationCondition::HauntedCreatureDies)
                })
            && std::iter::once(spec)
                .chain(&trigger.alternatives)
                .any(|event| {
                    event.observation_condition
                        == Some(crate::TriggerObservationCondition::HauntedCreatureDies)
                }),
        schedule_parent: super::super::delayed::general::Parent::of(trigger),
        step_event: single && spec.event == TriggerEventKind::StepOrPhase,
        beginning_combat: single && unconditional && staged::beginning_combat(trigger),
        attack_declaration: single
            && unconditional
            && staged::declaration_capture(trigger, announcement),
        controlled_attack_declaration: single
            && unconditional
            && staged::controlled_declaration(trigger, announcement),
        attached_departure: host_departs
            && unconditional
            && captures::attached_creature_departure(host, trigger, announcement),
        attached_graveyard_event: host_departs
            && unconditional
            && staged::attached_graveyard(host, trigger, announcement),
        event_successor_zone: captures::event_successor_zone(trigger, card_readable, announcement),
        // A discard or sacrifice can supply a *possible* graveyard successor
        // even if a replacement sent the card elsewhere. A measure of a card
        // put there needs the destination in the observation itself.
        graveyard_arrival: single
            && spec.event == TriggerEventKind::ZoneChange
            && spec.to_zone == Some(AbilityZone::Graveyard)
            && spec.additional_events.is_empty(),
        subject_role: staged::subject_role(trigger, unconditional),
        pair: (single
            && unconditional
            && (spec.event == TriggerEventKind::CombatBlock
                // "Equipped creature blocks a creature" observes one side.
                || (spec.event == TriggerEventKind::CreatureBlocks
                    && spec.subject == TriggerSubject::AttachedObject)
                || (spec.event == TriggerEventKind::AttackersDeclared
                    && matches!(
                        spec.subject,
                        TriggerSubject::AttacksAttachedPlayer
                            | TriggerSubject::PlayerAttacksSourceController
                    )))
            && announcement.targets.is_empty()
            && announcement.modes.is_none())
        .then_some(spec.subject),
        source_entry: source_changes_zone && spec.to_zone == Some(AbilityZone::Battlefield),
        // "Deals damage" of the source itself names the source as dealer.
        source_dealer: std::iter::once(spec)
            .chain(&trigger.alternatives)
            .all(|event| {
                event.event == TriggerEventKind::Damage
                    && matches!(
                        event.subject,
                        TriggerSubject::Source | TriggerSubject::SourceCombatDamage
                    )
            }),
        // A damage event can distinguish the other object instead.
        source_subject: std::iter::once(spec)
            .chain(&trigger.alternatives)
            .all(|event| {
                event.subject == TriggerSubject::Source && event.event != TriggerEventKind::Damage
            }),
        // A condition program reads the event's object by its role, so it
        // takes nothing from the body. A condition that the event's observer
        // holds as a typed test has its own inputs.
        observed_permanent: if body_binds_alone(&trigger.spec) {
            super::super::event_subject::ObservedPermanent::available(trigger, announcement)
        } else {
            None
        },
        discarded_card: if unconditional && announcement.targets.is_empty() {
            trigger.controller_discard()
        } else {
            None
        },
        attached_tap_source: !single && staged::shares_attached_host(trigger),
        // The entry actor is a player. This event has no object parameter
        // competing with the source of a public selection.
        observes_object: event_player != EventPlayer::EntryActor
            && std::iter::once(spec)
                .chain(&trigger.alternatives)
                .any(|event| {
                    super::super::group_trigger::is_described(event)
                        || event.subject != TriggerSubject::Source
                            // A damage watch stores no object that could
                            // take the place of the source.
                            && !matches!(event.subject, TriggerSubject::MatchingDamage(_))
                            && vizier_content_magic::stored_event_values(
                                event.event,
                                event.subject,
                                &[],
                                false,
                                false,
                            )
                            .holds(vizier_content_magic::EventRole::Object)
                }),
        event_player,
        damage_amount,
    }
}

fn trigger_event_player(
    trigger: &NodeTrigger,
    options: TriggerFrameOptions,
    announcement: &ir::Announcement,
    by_role: bool,
) -> EventPlayer {
    use crate::{AbilityZone, TriggerCapture, TriggerEventKind, TriggerSubject};
    let TriggerFrameOptions {
        unconditional,
        tested_at_event,
        ..
    } = options;
    let spec = &trigger.spec;
    let single = trigger.alternatives.is_empty();
    if attack_group(trigger) {
        if trigger.captures.as_deref() == Some(&[TriggerCapture::DefendingPlayer]) {
            if trigger.attacker_is_active {
                EventPlayer::GroupAttacked(None)
            } else {
                EventPlayer::GroupDefender(None)
            }
        } else if trigger
            .captures
            .as_ref()
            .is_some_and(|named| !named.is_empty())
        {
            EventPlayer::CaptureOnRead
        } else {
            EventPlayer::Unavailable
        }
    } else if unconditional && announcement.targets.is_empty() && trigger.observes_discard_cause() {
        EventPlayer::DiscardCause(None)
    } else if (by_role
        || observes_copies(spec)
        // A cast ordinal belongs to the cast alone. The copy alternative
        // still supplies its player to the same resolution program.
        || (spec.event == TriggerEventKind::SpellCast
            && trigger.alternatives.iter().any(observes_copies))
        || spec.observation_condition
            == Some(crate::TriggerObservationCondition::SpellNameInCasterGraveyard))
        && super::super::event_player::supplied(trigger)
    {
        EventPlayer::Requested
    } else if single
        && unconditional
        && spec.event == TriggerEventKind::AttackersDeclared
        && spec.additional_events.is_empty()
        && trigger.captures.is_none()
        && spec.subject != TriggerSubject::Source
        && super::super::group_trigger::is_described(spec)
        && targets_of_the_attacked(announcement)
    {
        EventPlayer::Defender(None)
    } else if whole_declaration(trigger) {
        EventPlayer::CaptureOnRead
    } else if single
        && spec.event == TriggerEventKind::AttackersDeclared
        && spec.additional_events.is_empty()
        && trigger.captures.as_deref() == Some(&[TriggerCapture::DefendingPlayer])
        && (spec.subject == TriggerSubject::Source
            || super::super::group_trigger::is_described(spec))
    {
        EventPlayer::Requested
    } else if single
        && (unconditional || tested_at_event)
        && spec.event == TriggerEventKind::AbilityActivated
        && spec
            .activation_kind_filter
            .observes_production(spec.activation_cost_filter)
        && spec.controller_scope != crate::TriggerControllerScope::OpponentOfSourceController
    {
        EventPlayer::ManaActivator {
            own: spec.controller_scope == crate::TriggerControllerScope::SourceController,
            chosen_color: spec.activation_kind_filter
                == crate::TriggerActivationKindFilter::ManaOfChosenColor,
        }
    } else if single
        && unconditional
        && trigger.captures.as_deref() == Some(&[TriggerCapture::BattlefieldEntryActor])
    {
        EventPlayer::EntryActor
    } else if single && unconditional && other_players_step(trigger) {
        EventPlayer::TurnPlayer
    } else if single && unconditional && any_spell_cast(trigger) {
        EventPlayer::SpellCaster(crate::ResolutionPaymentOutcome::Paid)
    } else if single
        && unconditional
        && spec.event == TriggerEventKind::SpellCast
        && spec.subject == TriggerSubject::Any
        && spec.controller_scope == crate::TriggerControllerScope::OpponentOfSourceController
        && (matches!(
            spec.object_filter,
            Some(
                crate::TargetSpecPredicate::Spell
                    | crate::TargetSpecPredicate::SpellNoncreature
                    | crate::TargetSpecPredicate::SpellType(crate::PermanentType::Creature)
            )
        ) || (spec.object_filter.is_none()
            && matches!(
                spec.observation_condition,
                Some(crate::TriggerObservationCondition::QualifiedSpellCastOrdinal { .. })
            )))
        && spec.additional_events.is_empty()
        && (spec.observation_condition.is_none()
            || matches!(
                spec.observation_condition,
                Some(crate::TriggerObservationCondition::QualifiedSpellCastOrdinal { .. })
            ))
        && trigger.captures.is_none()
    {
        EventPlayer::SpellCaster(crate::ResolutionPaymentOutcome::Declined)
    } else if single
        && unconditional
        && super::super::event_subject::Role::of(trigger)
            == super::super::event_subject::Role::AttachedDamagePlayer
    {
        EventPlayer::CaptureOnRead
    } else if single
        && unconditional
        && spec.additional_events.is_empty()
        && trigger.captures.is_none()
        && (spec.observation_condition.is_none()
            && (matches!(
                spec.event,
                TriggerEventKind::LifeChange | TriggerEventKind::LifeGain
            ) || (spec.event == TriggerEventKind::AbilityActivated
                && spec.controller_scope
                    == crate::TriggerControllerScope::OpponentOfSourceController))
            || spec.event == TriggerEventKind::BecomesTarget)
    {
        EventPlayer::Requested
    } else if single && observes_other_player(spec) {
        EventPlayer::Available
    } else if single
        && unconditional
        && (spec.event == TriggerEventKind::SpellCast
            || (trigger.observes_discard() && announcement.targets.is_empty())
            || (spec.event == TriggerEventKind::DrawCard
                && matches!(
                    spec.observation_condition,
                    None | Some(crate::TriggerObservationCondition::DrawOrdinal(1..))
                )
                && spec.controller_scope != crate::TriggerControllerScope::AttachedController)
            || (spec.event == TriggerEventKind::ZoneChange
                && spec.from_zone.is_none()
                && spec.to_zone == Some(AbilityZone::Battlefield)
                && spec.controller_scope
                    == crate::TriggerControllerScope::OpponentOfSourceController
                && spec.observation_condition.is_none()))
        && spec.subject == TriggerSubject::Any
        && trigger.captures.is_none()
    {
        EventPlayer::CaptureOnRead
    } else if single
        && supplies_defender(spec.event)
        && spec.additional_events.is_empty()
        && spec.subject == TriggerSubject::Source
        && trigger.captures.is_none()
        && ((unconditional && spec.observation_condition.is_none())
            || matches!(
                spec.observation_condition,
                Some(crate::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(_))
            ))
    {
        EventPlayer::Defender(None)
    } else {
        EventPlayer::Unavailable
    }
}

/// Whether a target is controlled by the defending player of the creature
/// that attacked (rule 508.5), whom the trigger then keeps.
fn targets_of_the_attacked(announcement: &ir::Announcement) -> bool {
    use ir::ObjectFilter as F;
    announcement.targets.iter().any(|target| {
        matches!(&target.filter, F::AllOf(filters) if filters.iter().any(|filter| {
            matches!(filter, F::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::DefendingPlayerOf(attacker)))
                if matches!(attacker.as_ref(), ir::ObjectRef::EventSubject))
        }))
    })
}

/// A grouped declaration that names its player in the trigger itself: one
/// trigger for each attacked player or planeswalker, or one for a declaration
/// whose printed subject is the attacking player.
pub(super) fn attack_group(trigger: &NodeTrigger) -> bool {
    matches!(
        trigger.spec.observation_condition,
        Some(crate::TriggerObservationCondition::AttackGroup { .. })
    ) || trigger.spec.event == crate::TriggerEventKind::AttackersDeclared
        && trigger.spec.subject == crate::TriggerSubject::SimultaneousMatching
        && trigger.captures.as_deref() == Some(&[crate::TriggerCapture::AttackingPlayer])
}

/// "Whenever a player attacks": one trigger for a whole declaration, whose
/// one player is the attacking player (rule 508.1). "Whenever you attack" has
/// no "that player".
pub(super) fn whole_declaration(trigger: &NodeTrigger) -> bool {
    trigger.alternatives.is_empty()
        && trigger.captures.is_none()
        && trigger.spec.event == crate::TriggerEventKind::AttackersDeclared
        && trigger.spec.subject == crate::TriggerSubject::Any
        && trigger.spec.controller_scope == crate::TriggerControllerScope::Any
        && trigger.spec.additional_events.is_empty()
        && trigger.spec.observation_condition.is_none()
}

pub(super) fn clash_outcome(
    frame: Frame,
    modal: bool,
) -> Option<super::super::bindings::ClashOutcome> {
    matches!(
        frame,
        Frame::Triggered {
            clash_outcome: true,
            ..
        }
    )
    .then(super::super::bindings::ClashOutcome::default)
    .filter(|_| !modal)
}

pub(super) fn reads_amount(scope: &super::Scope) -> bool {
    scope.damage_amount.is_read()
        || scope
            .clash_outcome
            .as_ref()
            .and_then(|clash| clash.amount)
            .is_some()
}
