//! Bind the exact incarnation of a permanent observed by a trigger.
use ir::{Condition, EventSpec, Expr, ObjectFilter, ObjectRef};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::{DamageDealer, DamageWatch};
use vizier_rules::{Capability, Operation, QueryKind, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::trigger::NodeTrigger;
use crate::{TriggerEventKind, TriggerSpec, TriggerSubject};

/// A single event can identify an object by a role rather than by a
/// zone-change capture. Give each role only the reads it can supply.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    #[default]
    None,
    TargetedSource,
    /// A described permanent became the target.
    TargetedPermanent,
    /// A player became the target. No permanent is the subject.
    TargetedPlayer,
    BlockingSource,
    StateSource,
    /// Each event of a union is about the source.
    SourceInEachEvent,
    StateGroup,
    CastSpell,
    /// "When you cast this spell": the cast spell is the source, and the
    /// event keeps it also after it leaves the stack (707.10).
    OwnCast,
    /// The spell that a cast-or-copy trigger observed (rule 707.10). It can
    /// be a copy, so no reader can take a payment of it from the event.
    CastOrCopiedSpell,
    ActivatedStackAbility,
    AttachedActivatedStackAbility,
    /// The spell or ability that the observer tested on the stack.
    StackObject,
    AttachedCombat,
    Attacker,
    /// The attacking object fixed by an attached-object trigger.
    AttachedAttacker,
    TappedOrActivated,
    /// The permanent attached when a tap event was observed.
    AttachedTapped,
    DamageDealer,
    AttachedCombatDealer,
    DamageRecipient,
    /// A player and amount retained for an attached creature's damage.
    AttachedDamagePlayer,
    /// Recipient and total of grouped controlled creature-token combat damage.
    TokenCombatDamagePlayer,
    /// The creature sacrificed by this source's exploit event, as LKI.
    ExploitedCreature,
    /// A death event carries the source's exploit provenance for that death.
    OtherControlledDeath,
}

impl Role {
    /// The event's subject is the spell that the trigger observed, whether it
    /// was cast or copied.
    pub(super) fn observes_spell(self) -> bool {
        matches!(self, Self::CastSpell | Self::CastOrCopiedSpell)
    }

    /// A spell or ability on the stack chose the target of this event.
    pub(super) fn observes_targeting(self) -> bool {
        matches!(
            self,
            Self::TargetedSource | Self::TargetedPermanent | Self::TargetedPlayer
        )
    }

    /// These event subjects are the same incarnation as the ability source.
    pub(super) fn identifies_source(self) -> bool {
        matches!(
            self,
            Self::TargetedSource
                | Self::BlockingSource
                | Self::StateSource
                | Self::SourceInEachEvent
        )
    }

    pub(super) fn of(trigger: &NodeTrigger) -> Self {
        use crate::{TriggerEventKind as E, TriggerSubject as S};
        let spec = &trigger.spec;
        let mut attached_combat = super::trigger::spec(E::AttackersDeclared, S::AttachedObject);
        attached_combat.additional_events.push(E::BecomesBlocking);
        if trigger.alternatives.is_empty() && trigger.captures.is_none() && *spec == attached_combat
        {
            return Self::AttachedCombat;
        }
        if trigger.alternatives.is_empty()
            && trigger.captures.is_none()
            && spec.event == E::ZoneChange
            && spec.subject == S::Any
            && spec.from_zone == Some(crate::AbilityZone::Battlefield)
            && spec.to_zone.is_none()
            && spec.zone_change_reason == crate::ZoneChangeReasonFilter::ExploitedBySource
            && spec.additional_events.is_empty()
        {
            return Self::ExploitedCreature;
        }
        if trigger.alternatives.is_empty()
            && trigger.captures.is_none()
            && spec.event == E::PermanentTapped
            && spec.additional_events == [E::AbilityActivated]
            && spec.activation_cost_filter == crate::TriggerActivationCostFilter::DoesNotTapSource
        {
            return Self::TappedOrActivated;
        }
        if trigger.alternatives.is_empty()
            && trigger.captures.is_none()
            && super::event_stack_object::observes(spec)
        {
            return Self::StackObject;
        }
        if trigger.alternatives.is_empty()
            && trigger.captures.is_none()
            && spec.subject == S::Any
            && (spec.event == E::SpellCast && spec.additional_events == [E::SpellCopied]
                || spec.event == E::SpellCopied && spec.additional_events.is_empty())
        {
            return Self::CastOrCopiedSpell;
        }
        // A player or a permanent becomes a target: both events have the
        // spell or ability that chose it.
        let mut specs = std::iter::once(spec).chain(&trigger.alternatives);
        if trigger.captures.is_none()
            && specs.clone().all(|next| next.event == E::BecomesTarget)
            && specs.any(|next| next.subject == S::TargetedPlayer)
        {
            return Self::TargetedPlayer;
        }
        // "Whenever this creature attacks, blocks, or becomes the target of a
        // spell": "it" is the source for each event.
        if !trigger.alternatives.is_empty()
            && trigger.captures.is_none()
            && std::iter::once(spec)
                .chain(&trigger.alternatives)
                .all(|next| next.subject == S::Source && keeps_permanent(next))
        {
            return Self::SourceInEachEvent;
        }
        if !trigger.alternatives.is_empty()
            || !spec.additional_events.is_empty()
            || trigger.captures.is_some()
        {
            return Self::None;
        }
        if spec.event == E::Damage
            && spec.subject == S::ControlledCreatureTokensCombatDamage
            && spec.controller_scope == crate::TriggerControllerScope::SourceController
            && spec.object_filter == Some(crate::TargetSpecPredicate::Player)
        {
            return Self::TokenCombatDamagePlayer;
        }
        if spec.event == E::ZoneChange
            && spec.subject == S::Any
            && spec.from_zone == Some(crate::AbilityZone::Battlefield)
            && spec.to_zone == Some(crate::AbilityZone::Graveyard)
            && spec.zone_change_reason == crate::ZoneChangeReasonFilter::Any
            && spec.controller_scope == crate::TriggerControllerScope::SourceController
            && spec.observation_condition.is_none()
            && spec.intervening_condition.is_none()
            && spec.exclude_source
            && matches!(&spec.object_filter,Some(crate::TargetSpecPredicate::PermanentTypes(kinds)) if kinds.as_slice()==[crate::PermanentType::Creature])
        {
            return Self::OtherControlledDeath;
        }
        if spec.event == E::StateTrigger
            && matches!(&spec.observation_condition,
            Some(crate::TriggerObservationCondition::PermanentSet(crate::EffectCondition::ObjectSetNonEmpty(set)))
            if set.original_expansion.is_some() && set.nontoken && set.exclude_source)
        {
            return Self::StateGroup;
        }
        if spec.event == E::StateTrigger
            && matches!(
                spec.observation_condition,
                Some(crate::TriggerObservationCondition::SourceHasKeyword(_))
            )
        {
            return Self::StateSource;
        }
        match (spec.event, spec.subject) {
            (E::PermanentTapped, S::AttachedObject) if spec.intervening_condition.is_none() => {
                Self::AttachedTapped
            }
            (E::BecomesTarget, S::Source) => Self::TargetedSource,
            (E::BecomesTarget, S::Any) => Self::TargetedPermanent,
            (E::BecomesTarget, S::TargetedPlayer) => Self::TargetedPlayer,
            (E::BecomesBlocking | E::BecomesBlocked, S::Source) => Self::BlockingSource,
            (E::SpellCast, S::Any) => Self::CastSpell,
            (E::SpellCast, S::Source) => Self::OwnCast,
            (E::AbilityActivated, S::Any)
                if spec.controller_scope == crate::TriggerControllerScope::SourceController
                    && matches!(
                        spec.activation_kind_filter,
                        crate::TriggerActivationKindFilter::NonMana
                            | crate::TriggerActivationKindFilter::Loyalty
                    ) =>
            {
                Self::ActivatedStackAbility
            }
            (E::AbilityActivated, S::AttachedObject)
                if matches!(
                    spec.activation_kind_filter,
                    crate::TriggerActivationKindFilter::NonMana
                        | crate::TriggerActivationKindFilter::Loyalty
                ) =>
            {
                Self::AttachedActivatedStackAbility
            }
            (E::AttackersDeclared, S::AttackerAgainstController) => Self::Attacker,
            (E::AttackersDeclared, S::AttachedObject)
                if spec.object_filter.is_none() && spec.intervening_condition.is_none() =>
            {
                Self::AttachedAttacker
            }
            (E::Damage, S::AttachedDamageRecipientObject) => Self::DamageRecipient,
            (E::Damage, S::AttachedCreatureDamage)
                if spec.object_filter == Some(crate::TargetSpecPredicate::Player) =>
            {
                Self::AttachedDamagePlayer
            }
            (E::Damage, S::AttachedCreatureCombatDamage)
                if spec.object_filter == Some(crate::TargetSpecPredicate::Player) =>
            {
                Self::AttachedCombatDealer
            }
            (E::Damage, S::Any)
                if matches!(
                    spec.object_filter,
                    Some(crate::TargetSpecPredicate::SpellOrCreatureColor(_))
                ) =>
            {
                Self::DamageDealer
            }
            (E::Damage, S::AttachedObject)
                if spec.object_filter == Some(crate::TargetSpecPredicate::Player)
                    && spec.controller_scope == crate::TriggerControllerScope::SourceController =>
            {
                Self::DamageDealer
            }
            _ => Self::None,
        }
    }
}

/// Only the source that exploited the event subject can read this bit.
/// The trigger owns the observation. Resolution cannot repeat the sacrifice.
pub(super) fn exploited_subject(
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<vizier_rules::Register> {
    if scope.subject_role != Role::OtherControlledDeath
        || scope.exploit_read
        || scope.bindings.announces()
        || !matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::History {
                    event: ir::ObjectHistory::Exploited(ir::ObjectRef::EventSubject),
                    window: ir::ObjectWindow::ThisGame,
                },
            }
        )
    {
        return None;
    }
    scope.ability();
    scope.exploit_read = true;
    let flag = scope.emitter.parameter(ValueType::Int);
    let zero = scope.emitter.constant(0);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left: flag,
        right: zero,
        comparison: vizier_rules::IntegerComparison::GreaterThan,
    });
    Some(out)
}

/// A choice to transform an arriving permanent needs both its new
/// incarnation and the deciding player. Its eligibility is checked
/// before any decision is offered.
pub(super) fn optional_transform(
    scope: &Scope,
    program: &ir::Program,
) -> Option<super::frame::NodeBody> {
    use ir::{Instruction, KeywordAction, PlayerRef::AbilityController};
    let [
        Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if scope.observed_permanent != Some(ObservedPermanent::Arrival)
        || !matches!(
            body.instructions.as_slice(),
            [Instruction::Effect {
                operation: ir::Operation::Keyword {
                    actor: ir::PlayerSet::One(AbilityController),
                    action: KeywordAction::Transform {
                        object: ObjectRef::EventSubject
                    },
                },
                ..
            }]
        )
    {
        return None;
    }
    Some(super::frame::NodeBody {
        observed_permanent: scope.observed_permanent,
        ..super::frame::NodeBody::from_program(
            vizier_content_magic::convert_program::optional_entered_object(),
        )
    })
}

/// Reference used by player and property queries. A battlefield entry follows
/// the new object. A departure reads the permanent as it last existed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ObservedPermanent {
    Arrival,
    /// The permanent observed at the start of its controller's step.
    StepHost,
    /// The other object bound by a two-object event, distinct from its subject.
    Other,
    /// The permanent attached at the tap, attack or block event.
    Host,
    /// The permanent captured by an unrestricted tap observation, by an
    /// observer of each permanent that a filter describes, or by a
    /// declaration that names one attacker.
    Tapped,
    Departure,
    /// The creature actually dealt damage, even if the Aura moves later.
    DamagedHost,
    /// The permanent that watched damage was dealt to.
    DamagedPermanent,
    /// The permanent that dealt watched damage.
    DealingPermanent,
    /// The source of watched damage, which can be a spell (rule 609.7).
    DealingSource,
    /// The enchanted creature that dealt the damage.
    DealingHost,
    /// The specific controlled creature that hit a player.
    CombatDealer,
    /// Watched damage that stores a dealing permanent and a damaged one. A
    /// body holds one of them, so its first reference settles which
    /// (rule 603.2c).
    DealingPair,
    /// The permanent that was tapped for mana (rule 106.12a).
    ManaSource,
    /// The damaged permanent in a body whose event subject is the dealer.
    DamagedCounterpart,
    /// The permanent of the event of the ability that created this reflexive
    /// trigger, which the creator captured (rules 603.12 and 608.2h).
    Inherited,
}

impl ObservedPermanent {
    /// Whether the parameter holds a permanent that the event left on the
    /// battlefield. Such a permanent can leave or phase out before an
    /// instruction runs, so each instruction that acts on it takes a fresh
    /// target value of the parameter.
    pub(super) fn on_battlefield(self) -> bool {
        match self {
            Self::Arrival
            | Self::Host
            | Self::Tapped
            | Self::ManaSource
            | Self::DealingHost
            | Self::CombatDealer
            | Self::DamagedPermanent
            | Self::DealingPermanent
            | Self::DealingPair
            | Self::DamagedCounterpart
            | Self::Inherited => true,
            // Other binds the second object of the event. The step and the
            // attached damage observations pass their object through their
            // own owners. A source of damage need not be a permanent.
            Self::Other
            | Self::StepHost
            | Self::Departure
            | Self::DamagedHost
            | Self::DealingSource => false,
        }
    }

    /// Whether a read of `EventSubject` takes the parameter, which keeps
    /// last known information (rules 603.10a and 608.2h).
    pub(super) fn reads_subject(self) -> bool {
        self.on_battlefield() || matches!(self, Self::Departure | Self::DealingSource)
    }

    /// Whether the event stores the source of its damage for this body.
    pub(super) fn names_dealer(self) -> bool {
        matches!(
            self,
            Self::DealingPermanent | Self::DealingPair | Self::DealingSource
        )
    }

    /// A watch stores its object only for a program that names it.
    pub(super) fn is_watched(self) -> bool {
        matches!(self, Self::DamagedPermanent | Self::DamagedCounterpart) || self.names_dealer()
    }

    /// The permanent that a body with this announcement can read.
    pub(super) fn available(
        trigger: &NodeTrigger,
        announcement: &ir::Announcement,
    ) -> Option<Self> {
        let observed = Self::observed(trigger, announcement)?;
        // A mode takes only the permanent of these observations.
        (announcement.modes.is_none()
            || matches!(
                observed,
                Self::Arrival | Self::Departure | Self::Host | Self::Tapped
            ))
        .then_some(observed)
    }

    fn observed(trigger: &NodeTrigger, announcement: &ir::Announcement) -> Option<Self> {
        use crate::AbilityZone;
        let spec = &trigger.spec;
        // An act of one object on another keeps the other object, or the
        // first one when the source is the second. An act of one object
        // keeps that one, which is the subject.
        if let TriggerEventKind::ObjectAct(act) = spec.event {
            let second = |spec: &crate::TriggerSpec| {
                spec.observation_condition == Some(crate::TriggerObservationCondition::ActsOn(None))
            };
            let uniform = trigger.alternatives.iter().all(|other| {
                matches!(other.event, TriggerEventKind::ObjectAct(_))
                    && second(other) == second(spec)
            });
            let described = act.has_one_object() && spec.subject != TriggerSubject::Source;
            return uniform.then_some(if second(spec) || described {
                Self::Tapped
            } else {
                Self::Other
            });
        }
        let targeted_host = spec.event == TriggerEventKind::AttackersDeclared
            && spec.subject == TriggerSubject::AttachedObject;
        // The announced target and the permanent seen just before it
        // left are independent inputs. Let the ordinary triggered body
        // read the predecessor without a live battlefield test (603.10a).
        let targeted_death = spec.event == TriggerEventKind::ZoneChange
            && spec.from_zone == Some(AbilityZone::Battlefield)
            // Any departure is read the same way, wherever it went.
            && spec.to_zone != Some(AbilityZone::Battlefield)
            && spec.additional_events.is_empty()
            && announcement.targets.len() == 1;
        // The zone successor contract binds announced targets beside the
        // entering permanent.
        let targeted_arrival = spec.event == TriggerEventKind::ZoneChange
            && spec.from_zone != Some(AbilityZone::Battlefield)
            && spec.to_zone == Some(AbilityZone::Battlefield)
            && spec.additional_events.is_empty();
        // A damage observation stores its object beside any targets.
        let targeted_damage = spec.event == TriggerEventKind::Damage
            && spec.additional_events.is_empty()
            && (spec.subject == TriggerSubject::DamageRecipientAttachedObject
                || matches!(spec.subject, TriggerSubject::MatchingDamage(_)));
        // Watches of damage to players and to permanents each keep the dealer.
        if announcement.targets.is_empty()
            && let Some(dealer) = Self::alternative_dealer(trigger)
        {
            return Some(dealer);
        }
        // "Enchanted creature or another creature dies": each alternative
        // keeps the permanent as it last existed (rule 603.10a).
        if announcement.targets.is_empty() && shared_departure(trigger) {
            return Some(Self::Departure);
        }
        // Several events whose observers each keep the permanent they saw
        // share the one parameter of the body.
        if !trigger.alternatives.is_empty() {
            return (announcement.targets.is_empty()
                && (shared_subject(trigger)
                    || trigger.captures.is_none() && entry_and_face_up(trigger)))
            .then_some(Self::Tapped);
        }
        if !announcement.targets.is_empty()
            && !targeted_host
            && !targeted_death
            && !targeted_arrival
            && !targeted_damage
            // A described observer keeps the permanent beside any targets.
            && !super::group_trigger::is_described(spec)
        {
            return None;
        }
        if let TriggerSubject::MatchingDamage(watch) = spec.subject {
            return Self::watched(trigger, watch);
        }
        if spec.subject == TriggerSubject::DamagedByAttachedSourceThisTurn {
            return Some(Self::Other);
        }
        if spec.event == TriggerEventKind::Damage
            && spec.subject == TriggerSubject::AttachedObject
            && spec.object_filter.is_none()
            && trigger.captures.as_deref() == Some(&[])
        {
            return Some(Self::DealingHost);
        }
        // A described attacker whose defending player the trigger keeps.
        if super::group_trigger::is_described(spec)
            && trigger.captures.as_deref() == Some(&[crate::TriggerCapture::DefendingPlayer])
        {
            return Some(Self::Tapped);
        }
        if trigger.captures.is_some() {
            return None;
        }
        if spec.event == TriggerEventKind::AbilityActivated
            && spec.additional_events.is_empty()
            && spec.activation_kind_filter == crate::TriggerActivationKindFilter::Mana
            && spec.activation_cost_filter == crate::TriggerActivationCostFilter::TapsSource
        {
            return Some(Self::ManaSource);
        }
        // The hit stores the dealer for a body that takes only it and the
        // damage of the hit.
        if spec.event == TriggerEventKind::Damage
            && spec.additional_events.is_empty()
            && spec.controller_scope == crate::TriggerControllerScope::SourceController
            && spec.object_filter == Some(crate::TargetSpecPredicate::Player)
            && (spec.subject == TriggerSubject::ControlledCreatureCombatDamage
                || matches!(
                    spec.observation_condition,
                    Some(
                        crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(_)
                    )
                ))
        {
            return Some(Self::CombatDealer);
        }
        // The observer of a declaration stores the one attacker it names.
        if spec.event == TriggerEventKind::AttackersDeclared
            && spec.additional_events.is_empty()
            && matches!(
                spec.subject,
                TriggerSubject::AttackerAgainstController | TriggerSubject::LoneAttacker
            )
        {
            return Some(Self::Tapped);
        }
        if super::group_trigger::is_described(spec)
            || matches!(
                spec.event,
                TriggerEventKind::PermanentTapped | TriggerEventKind::BecomesUntapped
            ) && spec.subject == TriggerSubject::Any
                && spec.controller_scope == crate::TriggerControllerScope::Any
                && spec.object_filter.is_none()
                && spec.additional_events.is_empty()
        {
            return Some(Self::Tapped);
        }
        if spec.event == TriggerEventKind::StepOrPhase
            && spec.subject == TriggerSubject::AttachedObject
        {
            return Some(Self::StepHost);
        }
        if spec.subject == TriggerSubject::DamageRecipientAttachedObject {
            if spec.event == TriggerEventKind::Damage {
                return Some(Self::DamagedHost);
            }
            // Tap captures a player and possibly the host object. Damage
            // captures the host and amount. Only the object is shared.
            if spec.event == TriggerEventKind::PermanentTapped
                && spec.additional_events == [TriggerEventKind::Damage]
            {
                return Some(Self::Host);
            }
        }
        if spec.subject == TriggerSubject::AttachedObject
            && matches!(
                spec.event,
                TriggerEventKind::PermanentTapped
                    | TriggerEventKind::AttackersDeclared
                    | TriggerEventKind::BecomesBlocking
                    | TriggerEventKind::BecomesBlocked
            )
        {
            return Some(Self::Host);
        }
        if spec.event != TriggerEventKind::ZoneChange {
            return None;
        }
        let observed = matches!(
            spec.subject,
            TriggerSubject::Any
                | TriggerSubject::SourceOrMatching
                | TriggerSubject::EnteredTappedPermanent
        );
        if observed
            && spec.to_zone == Some(AbilityZone::Battlefield)
            && spec.from_zone != Some(AbilityZone::Battlefield)
        {
            return Some(Self::Arrival);
        }
        // A permanent that left is read as it last existed, wherever it
        // went (rule 603.10a). A creature that the source damaged and that
        // died is one (rule 608.2h).
        if (observed
            || matches!(
                spec.subject,
                TriggerSubject::AttachedObject | TriggerSubject::DamagedBySourceThisTurn
            ))
            && spec.from_zone == Some(AbilityZone::Battlefield)
            && spec.to_zone != Some(AbilityZone::Battlefield)
        {
            return Some(Self::Departure);
        }
        None
    }

    /// The dealer that each alternative watch of damage keeps, where the text
    /// names the dealer (rules 120.2 and 603.2c).
    fn alternative_dealer(trigger: &NodeTrigger) -> Option<Self> {
        if trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || trigger.damage_subject != Some(ir::DamageSubject::Source)
        {
            return None;
        }
        let dealer = |spec: &crate::TriggerSpec| {
            let crate::TriggerSubject::MatchingDamage(watch) = spec.subject else {
                return None;
            };
            (spec.event == crate::TriggerEventKind::Damage
                && spec.additional_events.is_empty()
                && watch.stores_dealer())
            .then_some(match watch.dealer {
                DamageDealer::Permanent | DamageDealer::AttachedHost => Self::DealingPermanent,
                DamageDealer::Object | DamageDealer::Spell => Self::DealingSource,
            })
        };
        let first = dealer(&trigger.spec)?;
        trigger
            .alternatives
            .iter()
            .all(|other| dealer(other) == Some(first))
            .then_some(first)
    }

    /// The side that the text names, when each observation of the watch has
    /// one object on that side (rule 603.2c).
    fn watched(trigger: &NodeTrigger, watch: DamageWatch) -> Option<Self> {
        if trigger.spec.event != crate::TriggerEventKind::Damage
            || !trigger.spec.additional_events.is_empty()
            || trigger.captures.is_some()
        {
            return None;
        }
        match trigger.damage_subject {
            Some(ir::DamageSubject::Recipient) => {
                watch.stores_damaged().then_some(Self::DamagedPermanent)
            }
            Some(ir::DamageSubject::Source) if watch.stores_dealer() => Some(match watch.dealer {
                DamageDealer::Permanent | DamageDealer::AttachedHost if watch.stores_damaged() => {
                    Self::DealingPair
                }
                DamageDealer::Permanent | DamageDealer::AttachedHost => Self::DealingPermanent,
                DamageDealer::Object | DamageDealer::Spell => Self::DealingSource,
            }),
            Some(ir::DamageSubject::Source) | None => None,
        }
    }

    pub(super) fn captures(self) -> Vec<crate::TriggerCapture> {
        match self {
            Self::StepHost => vec![crate::TriggerCapture::StepAttachedObject],
            Self::Arrival => vec![crate::TriggerCapture::ZoneChangeSuccessor],
            Self::Departure => vec![crate::TriggerCapture::ZoneChangePredecessor],
            // The observer keeps the player who tapped before it.
            Self::ManaSource => vec![crate::TriggerCapture::ActivatedObject],
            // These object roles and any damage amount are implicit event inputs.
            Self::Host
            | Self::Tapped
            | Self::Other
            | Self::DamagedHost
            | Self::DealingHost
            | Self::CombatDealer
            | Self::DamagedPermanent
            | Self::DealingPermanent
            | Self::DealingSource
            | Self::DealingPair
            | Self::DamagedCounterpart
            | Self::Inherited => Vec::new(),
        }
    }
}

/// Whether each event of `spec` leaves its permanent on the battlefield. A
/// permanent that leaves becomes a new object (rule 400.7), which "it" then
/// names in place of the source.
fn keeps_permanent(spec: &crate::TriggerSpec) -> bool {
    use crate::TriggerEventKind as E;
    std::iter::once(&spec.event)
        .chain(&spec.additional_events)
        .all(|event| match event {
            E::ZoneChange => {
                spec.to_zone == Some(crate::AbilityZone::Battlefield)
                    && spec.from_zone != Some(crate::AbilityZone::Battlefield)
            }
            E::AttackersDeclared
            | E::AttackerUnblocked
            | E::BecomesBlocking
            | E::BecomesBlocked
            | E::CombatBlock
            | E::CreatureBlocks
            | E::BecomesTarget
            | E::PermanentTapped
            | E::BecomesUntapped
            | E::TurnsFaceUp
            | E::Transforms
            | E::BecomesMonstrous
            | E::EnlistedAsAttacker
            | E::ExertedAsAttacker
            | E::Mutates
            | E::PhasesIn => true,
            E::DayNightChanged
            | E::FinishVoting
            | E::EvidenceCollected
            | E::Reflexive
            | E::LastCounterRemoved(_)
            | E::CountersPlaced(_)
            | E::CounterPlaced(_)
            | E::CounterRemoved(_)
            | E::CountersRemoved(_)
            | E::AnyCountersPlaced
            | E::AnyCountersRemoved
            | E::MiracleRevealed
            | E::RoomFullyUnlocked
            | E::RoomDoorUnlocked
            | E::SpellCast
            | E::AbilityActivated
            | E::Damage
            | E::StepOrPhase
            | E::StateTrigger
            | E::LandPlayed
            | E::ControllerChanged
            | E::LifeChange
            | E::BecomesPlotted
            | E::ClassLevel(_)
            | E::DrawCard
            | E::SpellCopied
            | E::LifeGain
            | E::SagaChapter(_)
            | E::FinalChapterTriggered
            | E::DungeonRoomEntered(_)
            | E::PlayerAction(_)
            | E::PhasesOut
            | E::ObjectAct(_)
            | E::Specializes
            | E::AttractionVisited => false,
        })
}

/// Whether each alternative of a trigger is a departure from the battlefield
/// of the host or of a permanent of a filter, so that the event names one
/// permanent as it last existed there (rule 603.10a).
fn shared_departure(trigger: &NodeTrigger) -> bool {
    use crate::AbilityZone;
    !trigger.alternatives.is_empty()
        && trigger.captures.is_none()
        && std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .all(|spec| {
                spec.event == TriggerEventKind::ZoneChange
                    && spec.from_zone == Some(AbilityZone::Battlefield)
                    && spec.to_zone != Some(AbilityZone::Battlefield)
                    && spec.additional_events.is_empty()
                    && spec.observation_condition.is_none()
                    && spec.intervening_condition.is_none()
                    && matches!(
                        spec.subject,
                        TriggerSubject::Any | TriggerSubject::AttachedObject
                    )
            })
}

/// Whether each event of the ability keeps the permanent that did it, and one
/// of them is not the source, which a body names as itself. An observer of the
/// source alone keeps nothing, so it becomes an observer of the permanent that
/// is the source ([`describe_source`]).
fn shared_subject(trigger: &NodeTrigger) -> bool {
    use crate::{TriggerEventKind, TriggerSubject};
    let mut specs = std::iter::once(&trigger.spec).chain(&trigger.alternatives);
    trigger.captures.is_none()
        && specs
            .clone()
            .any(|spec| spec.subject != TriggerSubject::Source)
        && specs.all(|spec| {
            let declaration = matches!(
                spec.event,
                TriggerEventKind::AttackersDeclared
                    | TriggerEventKind::BecomesBlocking
                    | TriggerEventKind::BecomesBlocked
            );
            spec.additional_events.is_empty()
                && spec.observation_condition.is_none()
                && spec.intervening_condition.is_none()
                && (super::group_trigger::is_described(spec)
                    || spec.object_filter.is_none()
                        && (declaration && spec.subject == TriggerSubject::AttachedObject
                            || (declaration || spec.event == TriggerEventKind::TurnsFaceUp)
                                && spec.subject == TriggerSubject::Source))
        })
}

/// An entry beside a face-up or attack event of described permanents names
/// one observed permanent for each. The entry must capture its successor; the
/// other observer keeps its object directly. They are separate occurrences and
/// need separate subscriptions.
pub(super) fn entry_and_face_up(trigger: &NodeTrigger) -> bool {
    use crate::AbilityZone;
    if trigger.alternatives.len() != 1 {
        return false;
    }
    let valid = |spec: &crate::TriggerSpec| {
        spec.subject == TriggerSubject::Any
            && spec.additional_events.is_empty()
            && spec.observation_condition.is_none()
            && spec.intervening_condition.is_none()
    };
    let entry = |spec: &crate::TriggerSpec| {
        valid(spec)
            && spec.event == TriggerEventKind::ZoneChange
            && spec.from_zone != Some(AbilityZone::Battlefield)
            && spec.to_zone == Some(AbilityZone::Battlefield)
            && spec.object_filter.is_some()
    };
    let face_up = |spec: &crate::TriggerSpec| {
        valid(spec)
            && matches!(
                spec.event,
                TriggerEventKind::TurnsFaceUp | TriggerEventKind::AttackersDeclared
            )
            && super::group_trigger::is_described(spec)
    };
    let other = &trigger.alternatives[0];
    (entry(&trigger.spec) && face_up(other)) || (face_up(&trigger.spec) && entry(other))
}

/// Capture for one member of a validated `entry_and_face_up` pair.
pub(super) fn entry_and_face_up_capture(
    spec: &crate::TriggerSpec,
) -> &'static [crate::TriggerCapture] {
    if spec.event == crate::TriggerEventKind::ZoneChange {
        &[crate::TriggerCapture::ZoneChangeSuccessor]
    } else {
        &[]
    }
}

/// A group of fights and a group of blocked creatures are two changes, so no
/// group sees both (rule 603.2c).
pub(super) fn fight_beside_block<'a>(specs: impl Iterator<Item = &'a TriggerSpec>) -> bool {
    let (mut fights, mut blocks) = (0, 0);
    for spec in specs {
        if spec.subject != TriggerSubject::SimultaneousMatching {
            return false;
        }
        if spec.event == TriggerEventKind::ObjectAct(vizier_content_magic::ObjectAct::Fights) {
            fights += 1;
        } else if spec.event == TriggerEventKind::BecomesBlocked {
            blocks += 1;
        } else {
            return false;
        }
    }
    fights == 1 && blocks == 1
}

/// A group of attackers is no draw and no cast, so one occurrence reaches
/// one of these events only.
pub(super) fn attack_group_beside_player_acts<'a>(
    specs: impl Iterator<Item = &'a TriggerSpec>,
) -> bool {
    let mut groups = 0;
    for spec in specs {
        if spec.event == TriggerEventKind::AttackersDeclared
            && spec.subject == TriggerSubject::SimultaneousMatching
        {
            groups += 1;
        } else if !(spec.subject == TriggerSubject::Any
            && (spec.event == TriggerEventKind::DrawCard
                || spec.event == TriggerEventKind::SpellCast))
        {
            return false;
        }
    }
    groups == 1
}

/// Observe the source as a described permanent, for a body that reads the
/// permanent of the event beside an event of another permanent.
pub(super) fn describe_source(lowering: &mut Lowering, trigger: &mut NodeTrigger) -> Lowered<()> {
    use crate::TriggerSubject;
    if trigger.alternatives.is_empty() {
        return Ok(());
    }
    for spec in std::iter::once(&mut trigger.spec).chain(&mut trigger.alternatives) {
        if spec.subject != TriggerSubject::Source {
            continue;
        }
        let described = super::group_trigger::lower(
            lowering,
            &ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            spec.event,
            TriggerSubject::Any,
        )?;
        spec.subject = described.spec.subject;
        spec.object_filter = described.spec.object_filter;
        spec.controller_scope = described.spec.controller_scope;
    }
    Ok(())
}

/// Beside announced targets, the damaged host is the one object of the body.
/// The body takes the total of the damage only when it names it.
pub(super) fn host_beside_targets(body: &super::NodeBody) -> bool {
    let count = |kind| {
        body.program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == kind)
            .count()
    };
    body.observed_permanent == Some(ObservedPermanent::DamagedHost)
        && !body.targets.is_empty()
        && count(ValueType::Object) == 1
        && count(ValueType::Int) <= 1
        && body.program.parameters.iter().all(|parameter| {
            matches!(
                parameter.value_type,
                ValueType::Object | ValueType::Int | ValueType::Target
            )
        })
}

/// Keep the object parameter as a reference. Converting it to an announced
/// target would lose last known information (rules 603.10a and 608.2h).
/// `None` if the body holds no parameter for the event's subject here.
pub(super) fn observed_object(scope: &mut Scope) -> Option<vizier_rules::Register> {
    use super::bindings::Extent;
    settle(scope, &ObjectRef::EventSubject);
    let observed = scope.observed_permanent?;
    // Each instruction, also one in a branch, reads the same immutable
    // reference. The other observations keep the limits of their own
    // owners, and the other object of an event is not its subject.
    if observed == ObservedPermanent::Other
        || observed == ObservedPermanent::DamagedCounterpart
        || !observed.on_battlefield()
            && observed != ObservedPermanent::DealingSource
            && observed != ObservedPermanent::Departure
            && scope.extent != Extent::Whole
    {
        return None;
    }
    Some(observed_parameter(scope, observed))
}

/// The second object of the event, where the body holds it as a reference
/// that keeps last known information (rule 608.2h).
pub(super) fn second_object(scope: &mut Scope) -> Option<vizier_rules::Register> {
    let observed = scope.observed_permanent?;
    (observed == ObservedPermanent::Other).then(|| observed_parameter(scope, observed))
}

/// Whether a reflexive trigger that this body creates can read the object of
/// its event: the body holds it as a permanent that is not its source.
pub(super) fn inheritable(scope: &Scope) -> bool {
    scope.observed_permanent.is_some_and(|observed| {
        // A watch of a pair has no one object until a reference settles it.
        observed.on_battlefield()
            && !matches!(
                observed,
                ObservedPermanent::DealingPair | ObservedPermanent::DamagedCounterpart
            )
    }) && !super::objects::is_source(scope, &ObjectRef::EventSubject)
}

/// The spell that a cast trigger observed. Each operand that reads it shares
/// this one parameter, which keeps last known information (rule 608.2h).
pub(super) fn cast_spell(scope: &mut Scope) -> vizier_rules::Register {
    *scope
        .cast_spell
        .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object))
}

/// Settle a watch that stores both sides on the side that `object` names.
fn settle(scope: &mut Scope, object: &ir::ObjectRef) {
    if scope.observed_permanent == Some(ObservedPermanent::DealingPair) {
        scope.observed_permanent = Some(
            if matches!(object, ObjectRef::Damage(ir::DamageSubject::Recipient)) {
                ObservedPermanent::DamagedCounterpart
            } else {
                ObservedPermanent::DealingPermanent
            },
        );
    }
}

/// The object on `side` of a damage event, as the watch stores it: `None` if
/// this body holds no parameter for that side.
pub(super) fn damage_object(
    scope: &mut Scope,
    object: &ir::ObjectRef,
    side: ir::DamageSubject,
) -> Option<vizier_rules::Register> {
    if !names_damage_side(scope.observed_permanent?, side) {
        return None;
    }
    settle(scope, object);
    Some(observed_parameter(scope, scope.observed_permanent?))
}

fn observed_parameter(scope: &mut Scope, observed: ObservedPermanent) -> vizier_rules::Register {
    if let Some(subject) = scope.observed_object {
        return subject;
    }
    let subject = scope.emitter.parameter(ValueType::Object);
    // The zone capture contract binds the controller beside the object.
    if matches!(
        observed,
        ObservedPermanent::Arrival | ObservedPermanent::Departure
    ) {
        scope.controller();
    }
    scope.observed_object = Some(subject);
    subject
}

/// Whether `object` names a permanent that the event left on the
/// battlefield and that the body holds as a parameter.
pub(super) fn names_permanent(scope: &Scope, object: &ir::ObjectRef) -> bool {
    scope.observed_permanent.is_some_and(|observed| {
        (matches!(object, ObjectRef::EventSubject)
            && observed != ObservedPermanent::DamagedCounterpart
            || matches!(object, ObjectRef::Damage(side) if names_damage_side(observed, *side)))
            && observed.on_battlefield()
            && scope.event_subject.is_none()
            || matches!(object, ObjectRef::EventOther) && observed == ObservedPermanent::Other
    })
}

/// Whether `side` of a damage event is the object that the watch stores.
pub(super) fn names_damage_side(observed: ObservedPermanent, side: ir::DamageSubject) -> bool {
    match side {
        ir::DamageSubject::Recipient => matches!(
            observed,
            ObservedPermanent::DamagedPermanent
                | ObservedPermanent::DealingPair
                | ObservedPermanent::DamagedCounterpart
        ),
        ir::DamageSubject::Source => observed.names_dealer(),
    }
}

/// The permanent of the event as the operand of one instruction. Each read
/// takes a fresh target value of the parameter, at the place of the
/// instruction that acts on it. A permanent that has left or phased out is
/// only last known information, which gives no target value, so the engine
/// skips the operations that take it (rules 400.7 and 608.2b). Other
/// operations of the same instruction still run. One operation per read.
pub(super) fn permanent_operand(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<vizier_rules::Register> {
    settle(scope, object);
    let Some(observed) = scope.observed_permanent else {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("the object of this event at its observer"),
        ));
    };
    let subject = observed_parameter(scope, observed);
    scope.event_subject_read = true;
    Ok(super::objects::as_target(scope, subject))
}

/// The object register of the permanent of the event, which a query reads
/// also after the permanent left (rule 608.2h). `None` where the event names
/// no such permanent.
pub(super) fn retained_permanent(
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Option<vizier_rules::Register> {
    if !names_permanent(scope, object) {
        return None;
    }
    settle(scope, object);
    let subject = observed_parameter(scope, scope.observed_permanent?);
    scope.event_subject_read = true;
    Some(subject)
}

/// The permanent of the event as the creature that explores or connives, and
/// its object. A permanent that has left still does (rules 701.44c and
/// 701.50b), so its target value is made from the object, not from the zone
/// that holds it. `None` where the event names no such permanent.
pub(super) fn acting_permanent(
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Option<(vizier_rules::Register, vizier_rules::Register)> {
    if !names_permanent(scope, object) {
        return None;
    }
    settle(scope, object);
    let subject = observed_parameter(scope, scope.observed_permanent?);
    scope.event_subject_read = true;
    let actor = scope.emitter.register(ValueType::Target);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: actor,
        kind: QueryKind::ObjectAsTarget,
        inputs: vec![subject],
    });
    Some((actor, subject))
}

pub(super) fn bind_observed_permanent(
    lowering: &mut Lowering,
    program: &ir::Program,
    body: &mut super::NodeBody,
    observed: Option<ObservedPermanent>,
) -> Lowered<()> {
    // Trigger observations precede announced targets in the runtime input
    // list, even though the emitter allocates targets first.
    if observed.is_some_and(ObservedPermanent::on_battlefield)
        && body
            .program
            .parameters
            .iter()
            .filter(|p| p.value_type == ValueType::Object)
            .count()
            == 1
    {
        let index = body
            .program
            .parameters
            .iter()
            .position(|p| p.value_type == ValueType::Object)
            .unwrap();
        let subject = body.program.parameters.remove(index);
        body.program.parameters.insert(0, subject);
    }
    // The predecessor collector serves one announced target of the
    // controller beside the departed permanent.
    let one_target = matches!(body.targets.as_slice(), [target]
        if target.count_binding == crate::TargetCountBinding::Fixed
            && target.minimum == 1 && target.maximum == 1
            && target.chooser == crate::TargetChooser::AbilityController);
    if let Some(limit) = unbound_input(body, observed, one_target) {
        return Err(lowering.refuse("Program", program, NodeCapability::Engine(limit)));
    }
    body.observed_permanent = observed;
    if observed == Some(ObservedPermanent::Host) {
        body.uses_attached_object = true;
    }
    Ok(())
}

/// The input of a body that the engine cannot fill beside the permanent of the
/// event, with the limit that stops it. A capture that the program writes is
/// no input: an instruction result or a locked value sits beside the permanent
/// (rule 608.2c).
fn unbound_input(
    body: &super::NodeBody,
    observed: Option<ObservedPermanent>,
    one_target: bool,
) -> Option<&'static str> {
    // The step observation passes its object another way.
    if matches!(observed, Some(ObservedPermanent::StepHost) | None) {
        Some("step observation passes its permanent to one instruction")
    } else if observed == Some(ObservedPermanent::Departure)
        && !body.targets.is_empty()
        && !one_target
    {
        Some("departed permanent beside these targets")
    } else if body.object_choice.is_some() {
        Some("resolution object choice beside the permanent of the event")
    } else if body.payment_preparation.is_some()
        // A payment or a sacrifice offer resumes this one program with the
        // same event inputs. A payment with programs of its own has inputs
        // that nothing binds here.
        || body.payment_alternate.is_some()
        || body.payment_branches.is_some()
    {
        Some("payment programs beside the permanent of the event")
    } else if body
        .scheduled
        .as_ref()
        .is_some_and(|part| !reads_only_captures(part.role))
    {
        // A later program of the card reads only what its creator captured
        // for it, and no input of the event (rule 603.7c).
        Some("schedule beside the permanent of the event")
    } else {
        None
    }
}

/// Whether the part takes each of its inputs from the captures of its creator
/// or from an event of its own.
fn reads_only_captures(role: super::group::PartRole) -> bool {
    use super::group::PartRole as R;
    match role {
        R::Scheduled | R::CreatedWatch(_) => true,
        R::Printed
        | R::Linked(_)
        | R::Solved
        | R::ClassLevel(_)
        | R::LevelBand { .. }
        | R::ScheduledFollowup
        | R::RandomOutcome
        | R::Internal
        | R::ArrivalGrantCompanion
        | R::AttachedFight
        | R::Named(_)
        | R::SourceGrant
        | R::EntryGrant
        | R::SourceCompanion
        | R::ContinuousGrantCompanion
        | R::RampageGrant
        | R::TargetGrant { .. }
        | R::EquivalentTargetGrant
        | R::EquivalentGrantCompanion
        | R::IndependentGrant(_)
        | R::RampageCompanion => false,
    }
}

/// A creature that this permanent dealt damage to this turn. The history
/// is keyed to the departing incarnation, not the card in its next zone.
pub(crate) fn damaged_creature(objects: &ObjectFilter) -> bool {
    let ObjectFilter::AllOf(filters) = objects else {
        return false;
    };
    matches!(damage_history(filters), Some(ObjectRef::Source))
}

/// "A creature with flying dealt damage by this creature this turn": the
/// history of `damaged_creature` beside further tests of the creature. The
/// result is the filter of the creature without the history.
pub(super) fn narrowed_damaged_creature(objects: &ObjectFilter) -> Option<ObjectFilter> {
    let ObjectFilter::AllOf(parts) = objects else {
        return None;
    };
    let creature = ObjectFilter::CardType(CardType::Creature);
    let (history, rest): (Vec<_>, Vec<_>) = parts.iter().cloned().partition(|part| {
        matches!(part, ObjectFilter::Condition(_))
            && damage_history(&[creature.clone(), part.clone()]).is_some()
    });
    let [history] = history.as_slice() else {
        return None;
    };
    let dealer = [creature.clone(), history.clone()];
    (matches!(damage_history(&dealer), Some(ObjectRef::Source))
        && rest
            .iter()
            .any(|part| matches!(part, ObjectFilter::CardType(CardType::Creature)))
        && rest.len() > 1)
        .then_some(ObjectFilter::AllOf(rest))
}

/// Return the dealer in an observation of damage to the candidate.
/// The dealer is independent of the permanent that died.
pub(crate) fn damage_history(filters: &[ObjectFilter]) -> Option<&ObjectRef> {
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::Condition(history),
    ]
    | [
        ObjectFilter::Condition(history),
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters
    else {
        return None;
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisTurn,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = history.as_ref()
    else {
        return None;
    };
    let EventSpec::Damage(ir::DamageEvent {
        grouping: ir::DamageGrouping::SourceRecipient,
        kind: ir::DamageKind::Any,
        recipients: ir::DamageRecipients::Objects(ObjectFilter::SameObject(ObjectRef::Candidate)),
        source_kind: ir::ObjectKind::Permanent,
        sources: ObjectFilter::SameObject(source),
        subject: ir::DamageSubject::Recipient,
    }) = event.as_ref()
    else {
        return None;
    };
    Some(source)
}

/// A creature damaged while it was a creature, by one fixed source.
pub(super) fn creature_damage_history(filters: &[ObjectFilter]) -> Option<&ObjectRef> {
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::Condition(history),
    ]
    | [
        ObjectFilter::Condition(history),
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters
    else {
        return None;
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisTurn,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = history.as_ref()
    else {
        return None;
    };
    let EventSpec::Damage(ir::DamageEvent {
        grouping: ir::DamageGrouping::SourceRecipient,
        kind: ir::DamageKind::Any,
        recipients: ir::DamageRecipients::Objects(ObjectFilter::AllOf(recipients)),
        source_kind: ir::ObjectKind::Permanent,
        sources: ObjectFilter::SameObject(source),
        subject: ir::DamageSubject::Recipient,
    }) = event.as_ref()
    else {
        return None;
    };
    if matches!(
        recipients.as_slice(),
        [
            ObjectFilter::CardType(CardType::Creature),
            ObjectFilter::SameObject(ObjectRef::Candidate)
        ] | [
            ObjectFilter::SameObject(ObjectRef::Candidate),
            ObjectFilter::CardType(CardType::Creature)
        ]
    ) {
        Some(source)
    } else {
        None
    }
}

pub(super) fn damaged_by_host(event: &EventSpec, other: &ObjectRef) -> bool {
    let EventSpec::ZoneChange {
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
        objects: ObjectFilter::AllOf(filters),
    } = event
    else {
        return false;
    };
    let host = |object: &ObjectRef| {
        matches!(object, ObjectRef::AttachedTo(attachment)
        if matches!(attachment.as_ref(),ObjectRef::Source))
    };
    host(other) && damage_history(filters).is_some_and(host)
}

/// The runtime's color predicate joins a spell and a creature of that
/// same color, grouping the damage by source across all recipients.
pub(super) fn colored_damage(events: &[EventSpec]) -> Option<NodeTrigger> {
    use ir::{ObjectFilter as F, ObjectKind as K};
    fn source(event: &EventSpec) -> Option<(&K, &F)> {
        let EventSpec::Damage(ir::DamageEvent {
            source_kind,
            sources,
            grouping: ir::DamageGrouping::Source,
            recipients: ir::DamageRecipients::Any,
            kind: ir::DamageKind::Any,
            subject: ir::DamageSubject::Source,
        }) = event
        else {
            return None;
        };
        Some((source_kind, sources))
    }
    let [left, right] = events else {
        return None;
    };
    let (((K::Permanent, F::AllOf(terms)), (K::Spell, F::Color(spell)))
    | ((K::Spell, F::Color(spell)), (K::Permanent, F::AllOf(terms)))) =
        (source(left)?, source(right)?)
    else {
        return None;
    };
    let ([F::Color(color), F::CardType(CardType::Creature)]
    | [F::CardType(CardType::Creature), F::Color(color)]) = terms.as_slice()
    else {
        return None;
    };
    let color = super::vocabulary::fixed_color(color)?;
    if color == crate::ManaColor::Colorless || color != super::vocabulary::fixed_color(spell)? {
        return None;
    }
    let mut spec =
        super::trigger::spec(crate::TriggerEventKind::Damage, crate::TriggerSubject::Any);
    spec.object_filter = Some(crate::TargetSpecPredicate::SpellOrCreatureColor(color));
    Some(NodeTrigger::single(spec, true))
}

#[cfg(test)]
mod blocking_source_tests {
    use super::*;
    use crate::{TriggerEventKind as Event, TriggerSubject as Subject};

    #[test]
    fn only_a_single_source_block_event_identifies_the_source() {
        let mut trigger = NodeTrigger::single(
            super::super::trigger::spec(Event::BecomesBlocking, Subject::Source),
            true,
        );
        assert_eq!(Role::of(&trigger), Role::BlockingSource);
        assert!(Role::of(&trigger).identifies_source());

        trigger.spec.subject = Subject::Any;
        assert!(!Role::of(&trigger).identifies_source());
        trigger.spec.subject = Subject::Source;
        trigger.spec.additional_events.push(Event::BecomesBlocked);
        assert!(!Role::of(&trigger).identifies_source());
        trigger.spec.additional_events.clear();
        trigger.captures = Some(vec![]);
        assert!(!Role::of(&trigger).identifies_source());
    }

    #[test]
    fn same_object_prevention_retains_action_and_target_metadata() {
        use super::super::CompilePath;
        use vizier_rules::{ActionKind, Operation};

        let text = "{T}: Untap target attacking creature. Prevent all combat damage that would be dealt to and dealt by that creature this turn.";
        let source = super::super::tests::probe_source("Land", text);
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        assert!(ability.spec.effects.is_empty());
        assert!(ability.program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::CreateObjectCombatDamagePrevention, inputs, .. }
                if inputs.len() == 1)));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[cfg(test)]
mod creature_damage_history_tests {
    use super::*;

    #[test]
    fn creature_damage_history_requires_creature_at_damage_and_current_turn() {
        let mut value = serde_json::json!({"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"},
            {"kind":"Condition","args":{"kind":"Compare","args":{
                "left":{"kind":"EventHistory","args":{
                    "event":{"Damage":{"kind":"Any","source_kind":"Permanent",
                        "grouping":"SourceRecipient","subject":"Recipient",
                        "sources":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":0,"index":0}}},
                        "recipients":{"Objects":{"kind":"AllOf","args":[
                            {"kind":"CardType","args":"Creature"},
                            {"kind":"SameObject","args":{"kind":"Candidate"}}
                        ]}}}},
                    "measure":"Occurrences","window":"ThisTurn"}},
                "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}
            }}}
        ]});
        let parse = |value| serde_json::from_value::<ObjectFilter>(value).unwrap();
        let filter = parse(value.clone());
        if let ObjectFilter::AllOf(filters) = filter {
            assert!(matches!(
                creature_damage_history(&filters),
                Some(ObjectRef::Target { .. })
            ));
        } else {
            panic!("conjunction");
        }
        value["args"][1]["args"]["args"]["left"]["args"]["event"]["Damage"]["recipients"]["Objects"]
            ["args"][0]["args"] = "Artifact".into();
        let filter = parse(value);
        if let ObjectFilter::AllOf(filters) = filter {
            assert!(creature_damage_history(&filters).is_none());
        } else {
            panic!("conjunction");
        }
    }
}

/// The registered cleanup procedure observes its controller's upkeep.
pub(super) fn controller_upkeep(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        }
    )
}
