//! Owner of `ir::EventSpec`: the event a triggered ability waits for.

#[cfg(test)]
#[path = "trigger_damage_optional_tokens_tests.rs"]
mod damage_optional_tokens_tests;

#[path = "event_state.rs"]
mod event_state;
pub(super) use event_state::counter_operand;
#[path = "intervening_if.rs"]
mod intervening_if;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;

use super::context::{Host, Lowered, Lowering, NodeCapability};
use super::vocabulary;
use crate::{
    AbilityZone, PermanentType, SourceTapCondition, TargetSpecControllerRelation,
    TargetSpecPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerConditionSpec, TriggerControllerScope, TriggerEventKind, TriggerObservationCondition,
    TriggerSpec, TriggerStep, TriggerSubject, ZoneChangeReasonFilter,
};

const TYPE: &str = "EventSpec";

/// The event of a triggered ability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeTrigger {
    pub spec: TriggerSpec,
    /// The triggers of the other events of an ability that waits for one
    /// of several events, in printed order. Each is a trigger of its own
    /// that puts the same ability on the stack (rule 603.2).
    pub alternatives: Vec<TriggerSpec>,
    /// Event facts explicitly bound to this ability's resolution parameters.
    /// None keeps inference for a producer that has not migrated.
    pub captures: Option<Vec<crate::TriggerCapture>>,
    /// The controller may decline the triggered effect (rule 603.5).
    pub optional_resolution: bool,
    /// The body may bind the original source. Effects on that permanent
    /// check its identity at resolution (rule 400.7). Reading a card in
    /// its new zone needs the separate successor binding.
    pub reads_source: bool,
    /// The side of watched damage that the text calls "it": the source of
    /// the damage or the damaged permanent.
    pub(super) damage_subject: Option<ir::DamageSubject>,
    /// The kept player of an attack group is the attacked one, and "that
    /// player" is the active player.
    pub(super) attacker_is_active: bool,
}

/// A modal trigger announces a mode before it chooses that mode's
/// targets (rule 603.3c). The event of such a trigger can hold no payment and
/// no captured value of its own.
pub(super) fn check_modes(
    lowering: &mut Lowering,
    trigger: Option<&NodeTrigger>,
    announcement: &ir::Announcement,
) -> Lowered<()> {
    if announcement.modes.is_none() || trigger.is_none_or(NodeTrigger::admits_modes) {
        Ok(())
    } else {
        Err(lowering.field("announcement", |lowering| {
            lowering.refuse(
                "Announcement",
                announcement,
                NodeCapability::Engine("modal trigger with a payment or a captured event value"),
            )
        }))
    }
}

/// Whether a schedule captured the source and reads no other value of the
/// event. The engine gives the marked object parameter the source.
/// A body that names nothing of the hit. Its player is "you", a number is the
/// damage dealt, and it reads its targets and its source; the observer
/// supplies each of those. One pass over the parameters.
fn names_no_hit(body: &super::NodeBody) -> bool {
    use vizier_rules::ValueType;
    let count = |kind| {
        body.program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == kind)
            .count()
    };
    body.event_player.is_none()
        && body.observed_permanent.is_none()
        && !body.event_successor_read
        && count(ValueType::Player) <= 1
        && count(ValueType::Int) <= 1
        && count(ValueType::Player) + count(ValueType::Int) + count(ValueType::Target)
            == body.program.parameters.len()
}

/// A single optional creation uses one token definition, the controller,
/// and the amount of damage recorded by the recipient observer.
fn optional_damage_tokens(body: &super::NodeBody) -> bool {
    use vizier_rules::{Operation, ProposalKind, ValueType};
    if !body.optional_resolution
        || !body.event_amount_read
        || body.event_player.is_some()
        || !body.targets.is_empty()
        || body.modes.is_some()
        || body.tokens.len() != 1
        || body.payment.is_some()
        || body.object_choice.is_some()
        || body.scheduled.is_some()
        || !body.program.captures.is_empty()
    {
        return false;
    }
    let [definition, controller, amount] = body.program.parameters.as_slice() else {
        return false;
    };
    definition.value_type == ValueType::Definition
        && controller.value_type == ValueType::Player
        && amount.value_type == ValueType::Int
        && matches!(body.program.operations.as_slice(), [
            Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs },
            Operation::Return,
        ] if inputs.as_slice() == [*definition, *controller, *amount])
}

fn schedules_on_source(body: &super::NodeBody) -> bool {
    use vizier_rules::{CaptureKind, Operation, ValueType};
    let marked = crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE;
    let source = body.program.operations.iter().find_map(|operation| {
        let Operation::Capture { capture_tag, value } = operation else {
            return None;
        };
        (*capture_tag == marked
            && body.program.captures.iter().any(|capture| {
                capture.tag == marked && capture.kind == CaptureKind::SourceAtCreation
            }))
        .then_some(*value)
    });
    let players = body
        .program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Player)
        .count();
    body.scheduled.is_some()
        && source.is_some()
        && players <= 1
        && body.program.parameters.iter().all(|parameter| {
            source == Some(*parameter)
                || matches!(parameter.value_type, ValueType::Player | ValueType::Ability)
        })
}

impl NodeTrigger {
    pub(super) fn source_cast(&self) -> bool {
        self.spec.event == TriggerEventKind::SpellCast
            && self.spec.subject == TriggerSubject::Source
            && self.alternatives.is_empty()
            && self.captures.is_none()
    }

    pub(super) fn single(spec: TriggerSpec, reads_source: bool) -> Self {
        Self {
            spec,
            alternatives: Vec::new(),
            captures: None,
            optional_resolution: false,
            reads_source,
            damage_subject: None,
            attacker_is_active: false,
        }
    }

    fn admits_modes(&self) -> bool {
        // The defending player of an attacker is stored beside the permanent
        // of the event, and a mode that does not name it reads neither.
        self.captures.as_ref().is_none_or(|captures| {
            matches!(
                captures.as_slice(),
                [] | [crate::TriggerCapture::DefendingPlayer]
            )
        }) && self.spec.resolution_payment.is_none()
            && self.spec.resolution_sacrifice.is_none()
    }

    /// These events supply the same inputs to every mode. The modes of
    /// another event bind their own inputs.
    pub(super) fn supports_modes(&self) -> bool {
        let mut entry = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
        entry.to_zone = Some(AbilityZone::Battlefield);
        let attack = spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source);
        let source_entry_and_attack = self.spec == entry && self.alternatives == [attack];
        // "Whenever you attack" and "becomes blocked" give a mode nothing but
        // the source and the controller of the ability.
        let your_attack = self.spec.event == TriggerEventKind::AttackersDeclared
            && self.spec.subject == TriggerSubject::Any
            && self.spec.controller_scope == TriggerControllerScope::SourceController
            && self.spec.object_filter.is_none()
            && self.spec.observation_condition.is_none()
            && self.captures.as_ref().is_some_and(Vec::is_empty);
        (self.alternatives.is_empty() || source_entry_and_attack)
            && (self.captures.is_none() || your_attack)
            && self.spec.additional_events.is_empty()
            && self.spec.resolution_payment.is_none()
            && self.spec.resolution_sacrifice.is_none()
            && (your_attack
                || (self.spec.event == TriggerEventKind::BecomesBlocked
                    && self.spec.subject == TriggerSubject::Source)
                || (self.spec.event == TriggerEventKind::ZoneChange
                    && self.spec.subject == TriggerSubject::Source
                    && self.spec.to_zone == Some(AbilityZone::Battlefield))
                || (self.spec.event == TriggerEventKind::StepOrPhase
                    && self.spec.controller_scope == TriggerControllerScope::SourceController)
                || (self.spec.event == TriggerEventKind::PermanentTapped
                    && self.spec.subject == TriggerSubject::AttachedObject))
    }

    /// The attached observer of combat damage that supplies the damaging
    /// object. The deployed recipient and rules-text contracts accept the
    /// canonical life change program for it.
    fn check_attached_combat_dealer(
        &mut self,
        lowering: &mut Lowering,
        ability: &ir::Ability,
        body: &super::NodeBody,
    ) -> Lowered<()> {
        use vizier_rules::{Operation, ProposalKind, QueryKind, ValueType};
        let [subject] = body.program.parameters.as_slice() else {
            return Ok(());
        };
        if super::event_subject::Role::of(self) != super::event_subject::Role::AttachedCombatDealer
            || subject.value_type != ValueType::Object
        {
            return Ok(());
        }
        if !body.targets.is_empty()
            || !matches!(body.program.operations.as_slice(), [
                Operation::Query { out: player, kind: QueryKind::Controller, inputs: a },
                Operation::Query { out: life, kind: QueryKind::PlayerLifeTotal, inputs: b },
                Operation::ProposeEvent { kind: ProposalKind::LifeChange, inputs: c },
                Operation::Return,
            ] if a.as_slice() == [*subject] && b.as_slice() == [*player]
                && c.as_slice() == [*player, *life])
        {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("attached combat subject program"),
            ));
        }
        self.spec.subject = TriggerSubject::EnchantedCreatureCombatDamage;
        self.spec.controller_scope = TriggerControllerScope::Any;
        Ok(())
    }

    /// Damage grouped by source captures the controller followed by the
    /// total. The attached-object collector uses a different first input
    /// when the body asks for an object.
    /// The observer of all damage by the source captures the controller and
    /// the total. A body that reads only its controller takes the total too.
    pub(super) fn take_unread_total(&self, body: &mut super::NodeBody) {
        use vizier_rules::{Register, ValueType};
        if self.spec.event != TriggerEventKind::Damage
            || self.spec.subject != TriggerSubject::Source
            || self.spec.object_filter.is_some()
            || body.event_player.is_some()
            || !body.targets.is_empty()
            || body.modes.is_some()
            || body.payment.is_some()
            || body.payment_alternate.is_some()
            || body.payment_branches.is_some()
            || body.scheduled.is_some()
            || !matches!(body.program.parameters.as_slice(), [player]
                if player.value_type == ValueType::Player)
        {
            return;
        }
        if let Some(next) = crate::compiler::spell_cantrip::next_register_index(&body.program) {
            body.program
                .parameters
                .push(Register::new(next, ValueType::Int));
        }
    }

    /// Store the number of earlier casts as the spell is cast. The body
    /// takes it as its one number.
    fn store_prior_casts(
        &mut self,
        lowering: &mut Lowering,
        ability: &ir::Ability,
        body: &super::NodeBody,
        casts: crate::PriorCasts,
    ) -> Lowered<()> {
        let numbers = body
            .program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == vizier_rules::ValueType::Int)
            .count();
        let own_casts = self.spec.controller_scope == TriggerControllerScope::SourceController;
        if self.spec.event != TriggerEventKind::SpellCast
            || !self.alternatives.is_empty()
            || self.captures.is_some()
            || numbers != 1
            || casts.by_you && !own_casts
        {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("number of earlier casts at this trigger"),
            ));
        }
        self.captures = Some(vec![crate::TriggerCapture::PriorQualifiedCasts(casts)]);
        Ok(())
    }

    fn accepts_optional_damage_tokens(&self, body: &super::NodeBody) -> bool {
        self.spec.event == TriggerEventKind::Damage
            && self.alternatives.is_empty()
            && self.captures.is_none()
            && self.spec.additional_events.is_empty()
            && self.spec.object_filter.is_none()
            && self.spec.observation_condition.is_none()
            && optional_damage_tokens(body)
    }

    pub(super) fn check_damage_inputs(
        &mut self,
        lowering: &mut Lowering,
        ability: &ir::Ability,
        body: &super::NodeBody,
    ) -> Lowered<()> {
        use vizier_rules::ValueType;
        if let Some(casts) = body.prior_casts {
            return self.store_prior_casts(lowering, ability, body, casts);
        }
        if self.spec.subject == TriggerSubject::DamageRecipientAttachedObject
            && self.alternatives.is_empty()
            && self.captures.is_none()
            && body.targets.is_empty()
            && body.modes.is_none()
            && !body.optional_resolution
            && body.program
                == crate::compiler_effects::source_sacrifice_program(
                    vizier_rules::ProgramKind::TriggerResolution,
                )
        {
            // This collector retains the Aura as the source and does not
            // supply the damaged host to a source-only payload.
            self.spec.subject = TriggerSubject::DamagedAttachedObject;
            return Ok(());
        }
        // These observations have fixed implicit input lists. In particular
        // the dealer's controller and the amount must refer to the same hit.
        let parameters = body.program.parameters.as_slice();
        // The deployed attached-damage discard continuation accepts one
        // captured recipient and a fixed count of two. It does not bind the
        // announced targets used by other attached-damage procedures.
        if super::event_subject::Role::of(self) == super::event_subject::Role::AttachedDamagePlayer
            && body.targets.is_empty()
            && body.modes.is_none()
            && !body.optional_resolution
            && body.program.captures.is_empty()
            && matches!(parameters, [player] if body.event_player == Some(*player)
                && player.value_type == ValueType::Player)
            && matches!(body.program.operations.as_slice(), [
                vizier_rules::Operation::ConstInt { out: count, value: 2 },
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::TargetHandDiscardByChooser,
                    inputs, continuation_slot: Some(0),
                    item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                },
                vizier_rules::Operation::Return,
            ] if inputs.as_slice() == [parameters[0], parameters[0], *count])
        {
            self.spec.subject = TriggerSubject::AttachedObject;
            self.spec.controller_scope = TriggerControllerScope::Any;
            self.captures = Some(vec![crate::TriggerCapture::DefendingPlayer]);
            return Ok(());
        }
        let supported = if super::event_subject::Role::of(self)
            == super::event_subject::Role::AttachedDamagePlayer
        {
            // This observer retains recipient and amount for target selection.
            // The deployed target resolver supplies the announced target,
            // controller and resolving ability to the program.
            matches!(body.targets.as_slice(), [target]
                if target.minimum == 1 && target.maximum == 1
                    && target.predicate == TargetSpecPredicate::CapturedDamageRecipientCreature)
                && matches!(parameters, [target, controller, ability]
                    if target.value_type == ValueType::Target
                        && controller.value_type == ValueType::Player
                        && ability.value_type == ValueType::Ability)
                && body.program.captures.is_empty()
                && body.modes.is_none()
                && !body.optional_resolution
                && matches!(body.program.operations.as_slice(), [
                    vizier_rules::Operation::ValidateTarget { target, target_spec: 1 },
                    vizier_rules::Operation::Query { out: owner, kind: vizier_rules::QueryKind::Owner, inputs: owner_inputs },
                    vizier_rules::Operation::ResolveRegion { out: hand, kind: vizier_rules::RegionKind::Hand, owner: Some(hand_owner) },
                    vizier_rules::Operation::ConstInt { out: ordinal, value: 0 },
                    vizier_rules::Operation::ConstBool { out: grant, value: false },
                    vizier_rules::Operation::ConstBool { out: exile, value: false },
                    vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::RelocateObject, inputs, continuation_slot: None, item_bound: 1 },
                    vizier_rules::Operation::Return,
                ] if parameters.first() == Some(target) && owner_inputs.as_slice() == [*target]
                    && owner == hand_owner && inputs.as_slice() == [*target, *hand, parameters[1], parameters[2], *ordinal, *grant, *exile])
        } else if super::event_subject::Role::of(self) == super::event_subject::Role::DamageDealer {
            matches!(parameters,[player,amount] if body.event_player==Some(*player)
                && player.value_type==ValueType::Player && amount.value_type==ValueType::Int)
        } else if self.spec.subject == TriggerSubject::AttachedDamageRecipientObject {
            body.targets.is_empty()
                && body.modes.is_none()
                && parameters
                    .iter()
                    .filter(|p| p.value_type == ValueType::Object)
                    .count()
                    == 1 + usize::from(
                        body.program
                            .captures
                            .contains(&super::emit::EXPLICIT_SOURCE),
                    )
                && parameters.iter().all(|p| {
                    matches!(
                        p.value_type,
                        ValueType::Object | ValueType::Player | ValueType::Ability
                    )
                })
        } else if self.spec.subject == TriggerSubject::DamageRecipientController {
            matches!(parameters,[source, amount] if source.value_type == ValueType::Target && amount.value_type==ValueType::Int)
                || self.accepts_optional_damage_tokens(body)
                || (body.targets.is_empty()
                    && body.modes.is_none()
                    && !body.optional_resolution
                    && {
                        let mut expected =
                            crate::compiler_effects::sacrifice_objects_or_lose_program();
                        // The trigger frame assigns the final program kind after
                        // validating its event inputs.
                        expected.kind = body.program.kind;
                        body.program == expected
                    })
        } else if super::event_subject::Role::of(self)
            == super::event_subject::Role::TappedOrActivated
        {
            // Both events capture the same player. With opponent scope
            // that player is the ability controller, as in a life gain.
            matches!(parameters,[player] if player.value_type == ValueType::Player
            && match self.spec.controller_scope {
                TriggerControllerScope::Any => body.event_player == Some(*player),
                TriggerControllerScope::OpponentOfSourceController => body.event_player.is_none(),
                TriggerControllerScope::SourceController | TriggerControllerScope::AttachedController | TriggerControllerScope::ChosenPlayer => false,
            })
        } else if super::event_subject::Role::of(self) == super::event_subject::Role::Attacker {
            // The implicit object and the ability controller are distinct,
            // and a source beside the attacker is marked. A definition
            // parameter belongs to token creation. Without an announced
            // target, a target parameter is the source of the ability.
            body.event_player.is_none()
                && body.targets.is_empty()
                && parameters
                    .iter()
                    .filter(|p| p.value_type == ValueType::Object)
                    .count()
                    <= 1 + usize::from(
                        body.program
                            .captures
                            .contains(&super::emit::EXPLICIT_SOURCE),
                    )
                && parameters.iter().all(|p| {
                    matches!(
                        p.value_type,
                        ValueType::Object
                            | ValueType::Player
                            | ValueType::Definition
                            | ValueType::Target
                            | ValueType::Ability
                    )
                })
        } else {
            true
        };
        if !supported {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("no producer of this event supplies these inputs"),
            ));
        }
        self.check_attached_combat_dealer(lowering, ability, body)?;
        if body.counts_damaged_players
            && let TriggerSubject::MatchingDamage(watch) = &mut self.spec.subject
        {
            watch.grouping = vizier_content_magic::DamageWatchGrouping::BatchPlayers;
        }
        if self.spec.event != TriggerEventKind::Damage {
            // Only the recipient is common to damage and tap. The tap
            // cannot supply a damage amount or the damage source.
            if self.spec.subject == TriggerSubject::DamageRecipientAttachedObject
                && !(body.targets.is_empty()
                    && matches!(body.program.parameters.as_slice(), [host] if host.value_type == ValueType::Object))
            {
                return Err(lowering.refuse(
                    "Ability",
                    ability,
                    NodeCapability::Binding("shared host"),
                ));
            }
            return Ok(());
        }
        let count = |kind| parameters.iter().filter(|p| p.value_type == kind).count();
        if self.spec.subject == TriggerSubject::AttachedCreatureCombatDamage
            && self.spec.object_filter == Some(TargetSpecPredicate::Player)
            && vizier_content_magic::optional_basic_land_search::tapped(&body.program).is_some()
        {
            self.spec.subject = TriggerSubject::AttachedCombatDamageRecipient;
            self.spec.controller_scope = TriggerControllerScope::Any;
        }
        let amount_inputs = |actor| {
            count(actor) == 1
                && count(ValueType::Int) == 1
                && count(ValueType::Definition) == body.tokens.len()
                && parameters.len() == 2 + body.tokens.len()
        };
        // The combat observer that supplies the amount captures the
        // controller, whereas the ordinary one supplies the damaged player.
        if matches!(
            self.spec.subject,
            TriggerSubject::AttachedCreatureCombatDamage
                | TriggerSubject::AttachedCombatDamageRecipient
        ) && count(ValueType::Int) > 0
        {
            if !body.event_amount_read
                || self.spec.object_filter != Some(TargetSpecPredicate::Player)
                || body.event_player.is_some()
                || !amount_inputs(ValueType::Player)
            {
                return Err(lowering.refuse(
                    "Ability",
                    ability,
                    NodeCapability::Binding("attached combat damage"),
                ));
            }
            self.spec.subject = TriggerSubject::AttachedObjectCombatDamage;
            self.spec.controller_scope = TriggerControllerScope::Any;
        }
        let host_only = body.targets.is_empty()
            && matches!(parameters, [host] if host.value_type == ValueType::Target);
        let host_and_amount = body.observed_permanent
            == Some(super::event_subject::ObservedPermanent::DamagedHost)
            && amount_inputs(ValueType::Object);
        if self.spec.subject == TriggerSubject::DamageRecipientAttachedObject
            && !(host_only
                || host_and_amount
                || super::event_subject::host_beside_targets(body)
                || amount_inputs(ValueType::Player))
        {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("a damage trigger on the attached object"),
            ));
        }
        if matches!(
            self.spec.subject,
            TriggerSubject::Source | TriggerSubject::AttachedObject
        ) && self.spec.object_filter.is_none()
            && !schedules_on_source(body)
            && !(body.observed_permanent
                == Some(super::event_subject::ObservedPermanent::DealingHost)
                && matches!(parameters, [host, amount]
                    if host.value_type == ValueType::Object && amount.value_type == ValueType::Int))
            && !amount_inputs(ValueType::Player)
            && !(self.spec.subject == TriggerSubject::Source && names_no_hit(body))
        {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("damage trigger inputs beyond controller and total"),
            ));
        }
        Ok(())
    }

    /// An opponent caused the source's controller to discard this card.
    pub(super) fn observes_discard_cause(&self) -> bool {
        let spec = &self.spec;
        self.alternatives.is_empty()
            && spec.additional_events.is_empty()
            && spec.event == TriggerEventKind::ZoneChange
            && spec.subject == TriggerSubject::Source
            && spec.controller_scope == TriggerControllerScope::SourceController
            && spec.from_zone == Some(AbilityZone::Hand)
            && spec.to_zone.is_none()
            && spec.zone_change_reason == ZoneChangeReasonFilter::Discard
            && spec.observation_condition == Some(TriggerObservationCondition::CausedByOpponent)
            && spec.object_filter.is_none()
            && !spec.exclude_source
            && self.captures.is_none()
    }

    /// A discard is identified by the hand it left even if its
    /// destination changes under a replacement effect (CR 701.9c).
    fn observes_one_discard(&self) -> bool {
        let observed = &self.spec;
        self.alternatives.is_empty()
            && observed.event == TriggerEventKind::ZoneChange
            && observed.subject == TriggerSubject::Any
            && observed.from_zone == Some(AbilityZone::Hand)
            && observed.to_zone.is_none()
            && observed.zone_change_reason == ZoneChangeReasonFilter::Discard
            && matches!(
                observed.controller_scope,
                TriggerControllerScope::Any
                    | TriggerControllerScope::SourceController
                    | TriggerControllerScope::OpponentOfSourceController
            )
            && observed.observation_condition.is_none()
            && observed.additional_events.is_empty()
            && self.captures.is_none()
    }

    /// The discarding-player capture has its own unfiltered contract.
    pub(super) fn observes_discard(&self) -> bool {
        self.observes_one_discard() && self.spec.object_filter.is_none()
    }

    /// Each matching discard supplies its own card after the event filter
    /// has run. Only the controller's discard can supply the graveyard input.
    pub(super) fn controller_discard(&self) -> Option<super::objects::DiscardedCard> {
        use super::objects::DiscardedCard;
        if self.spec.controller_scope != TriggerControllerScope::SourceController {
            None
        } else if self.observes_discard() {
            Some(DiscardedCard::Unfiltered)
        } else if self.observes_one_discard() || self.observes_discard_cause() {
            Some(DiscardedCard::Qualified)
        } else {
            None
        }
    }

    /// A single object's chooser is fixed by the event. Death uses the
    /// last controller and combat uses the actual damage recipient, even
    /// if the Aura and its host have different controllers.
    pub(super) fn bind_sacrifice_actor(&mut self, actor: crate::TriggerPlayer) -> bool {
        match actor {
            crate::TriggerPlayer::SubjectController => {
                self.spec.event == TriggerEventKind::ZoneChange
                    && self.spec.from_zone == Some(AbilityZone::Battlefield)
                    && (self.spec.subject == TriggerSubject::AttachedObject
                        || self.spec.subject == TriggerSubject::Any
                            && self.spec.to_zone == Some(AbilityZone::Graveyard))
                    && self.spec.additional_events.is_empty()
                    && self.captures.is_none()
            }
            crate::TriggerPlayer::DefendingPlayer => {
                if self.spec.event != TriggerEventKind::Damage
                    || !matches!(
                        self.spec.subject,
                        TriggerSubject::AttachedCreatureCombatDamage
                            | TriggerSubject::AttachedCombatDamageRecipient
                    )
                    || self.spec.object_filter != Some(TargetSpecPredicate::Player)
                    || !self.spec.additional_events.is_empty()
                    || self.captures.is_some()
                {
                    return false;
                }
                self.spec.subject = TriggerSubject::AttachedCombatDamageRecipient;
                self.spec.controller_scope = TriggerControllerScope::Any;
                true
            }
            crate::TriggerPlayer::AbilityController | crate::TriggerPlayer::ActivePlayer => true,
            crate::TriggerPlayer::TargetPlayer { target_group: 1 } => {
                self.spec.event == TriggerEventKind::ZoneChange
                    && self.spec.subject == TriggerSubject::Source
                    && self.spec.from_zone.is_none()
                    && self.spec.to_zone == Some(AbilityZone::Battlefield)
                    && self.spec.additional_events.is_empty()
                    && self.captures.is_none()
            }
            crate::TriggerPlayer::OpponentOfAbilityController
            | crate::TriggerPlayer::FirstWillingOpponent
            | crate::TriggerPlayer::EventActor
            | crate::TriggerPlayer::AnyPlayer
            | crate::TriggerPlayer::TargetOwner { .. }
            | crate::TriggerPlayer::TargetPlayer { .. } => false,
        }
    }

    /// This choice belongs to the controller's resolution decision. The
    /// command names one object, including when the source sacrifices itself.
    pub(super) fn bind_controller_sacrifice(&mut self, sacrifice: crate::ResolutionSacrificeSpec) {
        if self.spec.event == TriggerEventKind::ZoneChange
            && self.spec.subject == TriggerSubject::Source
            && self.spec.to_zone == Some(AbilityZone::Battlefield)
        {
            self.spec.controller_scope = TriggerControllerScope::SourceController;
        }
        self.spec.resolution_sacrifice = Some(sacrifice);
    }

    /// Every trigger of the ability, the first event's first.
    pub fn specs_mut(&mut self) -> impl Iterator<Item = &mut TriggerSpec> {
        std::iter::once(&mut self.spec).chain(self.alternatives.iter_mut())
    }
}

/// The ability controller loses control of the source incarnation.
pub(super) fn created_control_loss_source(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::Player {
            event: ir::PlayerEvent::LosesControl,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: Some(ir::ObjectFilter::SameObject(ir::ObjectRef::Source)),
        }
    )
}

/// The controller and exact announced permanent of a loss-of-control watcher.
pub(super) fn created_control_loss_target(event: &ir::EventSpec) -> Option<(u16, u16)> {
    if let ir::EventSpec::Player {
        event: ir::PlayerEvent::LosesControl,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects: Some(ir::ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index })),
    } = event
    {
        Some((slot.0, *index))
    } else {
        None
    }
}

/// A created combat watcher fixes the watched target at registration.
pub(super) fn created_unblocked_target(event: &ir::EventSpec) -> Option<(u16, u16)> {
    if let ir::EventSpec::Object {
        event: ir::ObjectEvent::AttacksAndIsNotBlocked,
        objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index }),
    } = event
    {
        Some((slot.0, *index))
    } else {
        None
    }
}

/// The deployed unblocked observer binds a creature controlled by the
/// registering player at the time the event occurs.
pub(super) fn created_controlled_unblocked(event: &ir::EventSpec) -> bool {
    matches!(event, ir::EventSpec::Object {
        event: ir::ObjectEvent::AttacksAndIsNotBlocked,
        objects,
    } if super::vocabulary::controlled_creatures(objects))
}

/// A group of fights and a group of blocked creatures are two changes, so no
/// group sees both (rule 603.2c).
fn fight_beside_block<'a>(specs: impl Iterator<Item = &'a TriggerSpec>) -> bool {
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
fn attack_group_beside_player_acts<'a>(specs: impl Iterator<Item = &'a TriggerSpec>) -> bool {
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

/// Lower the event a triggered ability waits for.
pub(super) fn lower_event(lowering: &mut Lowering, event: &ir::EventSpec) -> Lowered<NodeTrigger> {
    let trigger = event_part(lowering, event)?;
    // A group of one event and a second trigger could both see it (603.2c).
    // The engine counts the groups of moves of one line together. A discard
    // and a mill leave different zones, so no move is seen twice.
    let specs = || std::iter::once(&trigger.spec).chain(&trigger.alternatives);
    if !trigger.alternatives.is_empty()
        && specs().any(|spec| spec.subject == TriggerSubject::SimultaneousMatching)
        && !(specs().all(|spec| spec.event == TriggerEventKind::ZoneChange)
            && (specs().all(|spec| spec.subject == TriggerSubject::SimultaneousMatching)
                || leave_different_zones(specs())))
        && !fight_beside_block(specs())
        && !attack_group_beside_player_acts(specs())
        && !matches!(trigger.alternatives.as_slice(), [other]
            if trigger.captures.as_deref() == Some(&[])
                && declaration_and_departure(&trigger.spec, other))
    {
        return Err(lowering.refuse(TYPE, event, NodeCapability::Slot("shared event group")));
    }
    Ok(trigger)
}

#[path = "trigger/while_activating.rs"]
mod while_activating;

fn chosen_mana(operand: &ir::Operand) -> bool {
    matches!(operand, ir::Operand::Term { family, form, operands }
        if family == "ManaProduce" && form == "ManaOfTheChosenColor" && operands.is_empty())
}

/// The trigger of an event between two objects.
fn pair_event(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    relation: ir::PairEvent,
    objects: &ir::ObjectFilter,
    others: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    if matches!(relation, ir::PairEvent::Exploits) {
        if !is_source(objects) {
            return moves::controlled_exploit(lowering, event, objects, others);
        }
        // Exploit records the actual sacrifice and its source incarnation.
        let mut exploited = spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
        exploited.from_zone = Some(AbilityZone::Battlefield);
        exploited.zone_change_reason = ZoneChangeReasonFilter::ExploitedBySource;
        if !matches!(others, ir::ObjectFilter::CardType(CardType::Creature)) {
            // The trigger tests the sacrificed creature as it last was.
            let subject = lowering.field("others", |lowering| {
                zone_subject(lowering, others, SubjectView::Departure)
            })?;
            exploited.object_filter = subject.predicate;
            exploited.controller_scope = subject.scope;
            exploited.exclude_source = subject.exclude_source;
        }
        return Ok(NodeTrigger::single(exploited, false));
    }
    if let Some(act) = object_act::act(relation) {
        return object_act::lower(lowering, event, (relation, act), objects, others);
    }
    let role = match relation {
        ir::PairEvent::Blocks => TriggerSubject::CombatBlocker,
        ir::PairEvent::BecomesBlockedBy => TriggerSubject::CombatAttacker,
        // The permanent is read as it is after it transforms (rule
        // 701.27): it is one that both filters describe.
        ir::PairEvent::TransformsInto => {
            return transforms_into(lowering, event, objects, others);
        }
        ir::PairEvent::Crews
        | ir::PairEvent::Saddles
        | ir::PairEvent::BecomesAttachedTo
        | ir::PairEvent::Exploits
        | ir::PairEvent::Enlists
        | ir::PairEvent::Mentors
        | ir::PairEvent::BecomesUnattachedFrom
        | ir::PairEvent::ChampionedWith
        | ir::PairEvent::Stations
        | ir::PairEvent::EntersAttachedTo => {
            return Err(lowering.refuse(
                TYPE,
                event,
                NodeCapability::Engine(object_gap::pair_event_gap(relation)),
            ));
        }
    };
    if let Some(pair) = super::event_pair::battlefield_observation(role, objects, others) {
        return Ok(NodeTrigger::single(pair, false));
    }
    if !is_source(objects) {
        return Err(lowering.field("objects", |lowering| refuse_subject(lowering, objects)));
    }
    let other = lowering.field("others", |lowering| {
        subject(lowering, others, SubjectView::Live)
    })?;
    // The collector evaluates the predicate on the opposite
    // creature once per declared pair (rules 509.3a and 509.3d).
    if other.includes_source || other.exclude_source || other.scope != TriggerControllerScope::Any {
        return Err(lowering.field("others", |lowering| refuse_subject(lowering, others)));
    }
    let mut pair = spec(TriggerEventKind::CombatBlock, role);
    pair.object_filter = other.predicate;
    Ok(NodeTrigger::single(pair, true))
}

fn event_part(lowering: &mut Lowering, event: &ir::EventSpec) -> Lowered<NodeTrigger> {
    let host = lowering.host_type() == Some(PermanentType::Creature);
    if let Some((kind, subject, predicate)) =
        super::event_pair::observation(event, host, &mut |others| {
            super::event_pair::described_counterpart(lowering, others)
        })
    {
        let mut pair = spec(kind, subject);
        pair.object_filter = Some(predicate);
        let attached = matches!(
            subject,
            TriggerSubject::AttachedObject | TriggerSubject::AttachedAttacker
        );
        return Ok(NodeTrigger::single(pair, !attached));
    }
    match event {
        ir::EventSpec::WithOtherObject {
            event: observed,
            object,
        } if lowering.host_type() == Some(PermanentType::Creature)
            && super::event_subject::damaged_by_host(observed, object) =>
        {
            let mut death = spec(
                TriggerEventKind::ZoneChange,
                TriggerSubject::DamagedByAttachedSourceThisTurn,
            );
            death.from_zone = Some(AbilityZone::Battlefield);
            death.to_zone = Some(AbilityZone::Graveyard);
            death.object_filter = Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]));
            Ok(NodeTrigger::single(death, false))
        }
        ir::EventSpec::WhileActivating {
            event: observed,
            players,
            abilities,
        } => while_activating::lower(lowering, event, observed, players, abilities),
        ir::EventSpec::ZoneChange { objects, from, to } => {
            lowering.field("ZoneChange", |lowering| {
                if source_from_controller_graveyard(objects, from.as_ref(), to) {
                    let mut trigger = zone_change(lowering, event, from.as_ref(), to)?;
                    trigger.spec.observation_condition =
                        Some(TriggerObservationCondition::FromSourceControllersZone);
                    Ok(trigger)
                } else if source_to_controller_graveyard(objects, from.as_ref(), to) {
                    let mut trigger = zone_change(lowering, event, from.as_ref(), to)?;
                    trigger.spec.observation_condition =
                        Some(TriggerObservationCondition::ToSourceControllersZone);
                    Ok(trigger)
                } else if is_source(objects) || source_to_own_graveyard(objects, from.as_ref(), to)
                {
                    zone_change(lowering, event, from.as_ref(), to)
                } else {
                    other_zone_change(lowering, event, objects, from.as_ref(), to)
                }
            })
        }
        ir::EventSpec::ManaAdded {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            abilities: ir::ObjectFilter::AbilityOf(objects),
            mana,
        } if lowering.battlefield_only()
            && chosen_mana(mana)
            && matches!(objects.as_ref(), ir::ObjectFilter::CardType(CardType::Land)) =>
        {
            let mut observed = spec(TriggerEventKind::AbilityActivated, TriggerSubject::Any);
            observed.from_zone = Some(AbilityZone::Battlefield);
            observed.controller_scope = TriggerControllerScope::SourceController;
            observed.activation_kind_filter = TriggerActivationKindFilter::ManaOfChosenColor;
            observed.object_filter = Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Land,
            ]));
            Ok(NodeTrigger::single(observed, true))
        }
        ir::EventSpec::TappedForManaOf {
            objects,
            by: None,
            mana,
        } if lowering.battlefield_only() && chosen_mana(mana) => {
            let predicate = lowering.field("objects", |lowering| {
                object_act::described(lowering, objects)
            })?;
            let mut observed = super::event_activated::mana_tap(TriggerSubject::Any, predicate);
            observed.spec.from_zone = Some(AbilityZone::Battlefield);
            observed.spec.activation_kind_filter = TriggerActivationKindFilter::ManaOfChosenColor;
            Ok(observed)
        }
        ir::EventSpec::Object {
            event: ir::ObjectEvent::TappedForMana,
            objects,
        } => lowering.field("objects", |lowering| {
            super::event_activated::land_tap(lowering, objects)
        }),
        ir::EventSpec::Player {
            event: ir::PlayerEvent::TapsForMana,
            players: ir::PlayerSet::All,
            objects: Some(ir::ObjectFilter::CardType(CardType::Land)),
        } if lowering.battlefield_only() => Ok(super::event_activated::mana_tap(
            TriggerSubject::Any,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
        )),
        ir::EventSpec::Object {
            event: object_event,
            objects,
        } => lowering.field("Object", |lowering| {
            object_act::object_event(lowering, event, *object_event, objects)
        }),
        ir::EventSpec::Turn { point, players } => {
            lowering.field("Turn", |lowering| turn(lowering, point, players))
        }
        ir::EventSpec::Spell {
            event: spell_event,
            players,
            spells,
        } => cast(lowering, event, spell_event, players, spells),
        ir::EventSpec::Damage(damage) => damage_event(lowering, event, damage),
        ir::EventSpec::Player {
            event: ir::PlayerEvent::LosesControl,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: Some(objects),
        } if is_source(objects) => control_lost(lowering),
        ir::EventSpec::Player {
            event: player_event,
            players,
            objects,
        } => player_event_trigger(lowering, event, *player_event, players, objects.as_ref()),
        ir::EventSpec::NthEachTurn {
            event: nth,
            test,
            count,
        } => ordinal(lowering, event, nth, test, *count),
        ir::EventSpec::FirstForObjectEachTurn(inner) => {
            ordinal::first_for_object(lowering, event, inner)
        }
        ir::EventSpec::FirstEachTurn(inner) => ordinal::first_each_turn(lowering, event, inner),
        ir::EventSpec::BecomesTarget { .. } => super::event_becomes_target::lower(lowering, event),
        ir::EventSpec::AnyOf(events) => alternatives(lowering, event, events),
        ir::EventSpec::Counters { .. } | ir::EventSpec::ClassLevel { .. } => {
            event_state::source_change(lowering, event)
        }
        ir::EventSpec::SagaChapter(number) => {
            if lowering.saga != super::saga::Scope::Chapter || !(1..=10).contains(number) {
                return Err(lowering.refuse(TYPE, event, NodeCapability::Slot("Saga chapter")));
            }
            Ok(NodeTrigger::single(
                spec(
                    TriggerEventKind::SagaChapter(*number),
                    TriggerSubject::Source,
                ),
                true,
            ))
        }
        ir::EventSpec::Discard {
            players,
            cards: ir::ObjectFilter::Any,
            source_only,
            kind: ir::DiscardKind::Cycling,
            grouping: ir::DiscardGrouping::Card,
        } => {
            // CR 702.29. The activation's source discard identifies the
            // card cycled even if a replacement redirects its destination.
            let subject = if *source_only {
                if !matches!(
                    players,
                    ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                ) || !lowering
                    .zones
                    .as_ref()
                    .is_none_or(|zones| zones.contains(&AbilityZone::Hand))
                {
                    return Err(lowering.refuse(
                        TYPE,
                        event,
                        NodeCapability::Engine("cycling trigger of a source outside the hand"),
                    ));
                }
                TriggerSubject::Source
            } else {
                if !lowering.battlefield_only() {
                    return Err(lowering.refuse(
                        TYPE,
                        event,
                        NodeCapability::Slot("cycling observer zone"),
                    ));
                }
                TriggerSubject::Any
            };
            let mut trigger = spec(TriggerEventKind::ZoneChange, subject);
            trigger.from_zone = Some(AbilityZone::Hand);
            trigger.zone_change_reason = ZoneChangeReasonFilter::Cycling;
            trigger.controller_scope = scope_of(players).ok_or_else(|| {
                lowering.field("players", |l| {
                    l.refuse("PlayerSet", players, NodeCapability::Slot("cycling player"))
                })
            })?;
            Ok(NodeTrigger::single(trigger, true))
        }
        ir::EventSpec::Discard {
            players,
            cards,
            source_only,
            kind,
            grouping,
        } => discard::lower(
            lowering,
            event,
            (players, cards),
            *source_only,
            kind,
            grouping,
        ),
        ir::EventSpec::Pair {
            event: relation,
            objects,
            others,
        } => pair_event(lowering, event, *relation, objects, others),
        ir::EventSpec::Activated { .. } => super::event_activated::lower(lowering, event),
        ir::EventSpec::Batch {
            event: inner,
            per: ir::BatchPer::Subject,
            count: None,
            including: None,
        } if matches!(inner.as_ref(), ir::EventSpec::Pair { .. }) => {
            grouped_combat_pair(lowering, event, inner)
        }
        ir::EventSpec::Attack { .. }
        | ir::EventSpec::Batch { .. }
        | ir::EventSpec::AttacksWith { .. } => batch::lower(lowering, event),
        ir::EventSpec::ObjectBecomes(filter) => event_state::object_state(lowering, event, filter),
        ir::EventSpec::State { condition } => {
            if lowering.battlefield_only()
                && let Some(guard) = event_state::state_condition(lowering, condition)?
            {
                let mut trigger = spec(TriggerEventKind::StateTrigger, TriggerSubject::Any);
                trigger.observation_condition =
                    Some(TriggerObservationCondition::PermanentSet(guard));
                trigger.controller_scope = TriggerControllerScope::SourceController;
                Ok(NodeTrigger::single(trigger, true))
            } else if lowering.battlefield_only() {
                super::event_condition::state(lowering, condition)
            } else {
                Err(lowering.refuse(
                    TYPE,
                    event,
                    NodeCapability::Engine("state trigger outside the battlefield"),
                ))
            }
        }
        ir::EventSpec::NthCounter { kind, objects, nth } => {
            event_state::counter_threshold(lowering, event, kind, objects, nth)
        }
        ir::EventSpec::Filtered {
            event: inner,
            condition,
        } => match super::event_attack::poorer_defender(lowering, inner, condition)
            .or_else(|| event_state::filtered_attack(inner, condition).map(Ok))
        {
            Some(trigger) => trigger,
            None => match own_turn(inner, condition) {
                // "At end of combat on your turn" is that step of the turns
                // whose active player is the controller.
                Some(point) => turn(
                    lowering,
                    point,
                    &ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                ),
                None => super::event_condition::filtered(lowering, event, inner, condition),
            },
        },
        ir::EventSpec::ZoneChangeFromElsewhere {
            objects,
            except,
            to: ir::EventZone::Graveyard,
        } if except.as_slice() == [ir::EventZone::Battlefield] && lowering.battlefield_only() => {
            moves::from_elsewhere(lowering, objects)
        }
        ir::EventSpec::Caused {
            cause,
            event: inner,
        } => {
            if let Some(trigger) = caused_counter_spell(cause, inner) {
                Ok(trigger)
            } else {
                Err(lowering.refuse(
                    "EventSpec",
                    event,
                    NodeCapability::Engine(object_gap::unobserved_event(event)),
                ))
            }
        }
        ir::EventSpec::SpellTargeting {
            players,
            spells,
            targets: Some(targets),
            count: None,
        } => spell::spell_that_targets(lowering, players, spells, targets),
        ir::EventSpec::AllAttack(attackers) => {
            super::event_condition::all_attack(lowering, event, attackers)
        }
        ir::EventSpec::ExploresCard { objects, cards } => {
            object_act::explored_card(lowering, event, objects, cards)
        }
        ir::EventSpec::Primitive { .. }
        | ir::EventSpec::FirstEachGame(..)
        | ir::EventSpec::ZoneChangeFromElsewhere { .. }
        | ir::EventSpec::AttackUnblocked { .. }
        | ir::EventSpec::OntoStack(..)
        | ir::EventSpec::Resolves(..)
        | ir::EventSpec::CausesTrigger { .. }
        | ir::EventSpec::TappedForManaOf { .. }
        | ir::EventSpec::ManaAdded { .. }
        | ir::EventSpec::TargetsChosen { .. }
        | ir::EventSpec::ControlChanges { .. }
        | ir::EventSpec::CountersOnPlayer { .. }
        | ir::EventSpec::AttacksAsGroup { .. }
        | ir::EventSpec::SpellTargeting { .. }
        | ir::EventSpec::SpellOrActivation { .. }
        | ir::EventSpec::PaysToActivate { .. }
        | ir::EventSpec::StateWithPlayer { .. }
        | ir::EventSpec::WithOtherObject { .. }
        | ir::EventSpec::OptionalCostUnpaid { .. } => {
            Err(lowering.refuse(TYPE, event, NodeCapability::Engine(unobserved_event(event))))
        }
    }
}

/// "When you lose control of this artifact": another player gains control of
/// it, or it leaves the battlefield (rule 603.10a).
fn control_lost(lowering: &mut Lowering) -> Lowered<NodeTrigger> {
    let mut trigger = event_part(
        lowering,
        &ir::EventSpec::Object {
            event: ir::ObjectEvent::LeavesBattlefield,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        },
    )?;
    let mut changed = spec(TriggerEventKind::ControllerChanged, TriggerSubject::Source);
    changed.from_zone = Some(AbilityZone::Battlefield);
    trigger.alternatives.push(changed);
    // Neither event makes the source a departed one: the body reads the
    // object of its source, last known or not (rule 608.2h).
    trigger.reads_source = true;
    Ok(trigger)
}

/// One trigger for a declaration that pairs the source with several creatures
/// (rules 509.3c and 509.3d).
fn grouped_combat_pair(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    inner: &ir::EventSpec,
) -> Lowered<NodeTrigger> {
    let ir::EventSpec::Pair {
        event: relation,
        objects,
        others,
    } = inner
    else {
        return Err(lowering.refuse(TYPE, event, NodeCapability::Slot("grouped combat pair")));
    };
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(TYPE, event, NodeCapability::Slot("combat observer zone")));
    }
    // "Equipped creature becomes blocked by one or more colorless creatures".
    let attached = matches!(relation, ir::PairEvent::BecomesBlockedBy)
        && lowering.host_type() == Some(PermanentType::Creature)
        && is_attached_host(objects);
    if !attached && !is_source(objects) {
        return Err(lowering.field("objects", |lowering| refuse_subject(lowering, objects)));
    }
    let kind = match relation {
        ir::PairEvent::Blocks => TriggerEventKind::BecomesBlocking,
        ir::PairEvent::BecomesBlockedBy => TriggerEventKind::BecomesBlocked,
        ir::PairEvent::Crews
        | ir::PairEvent::Saddles
        | ir::PairEvent::BecomesAttachedTo
        | ir::PairEvent::Exploits
        | ir::PairEvent::Enlists
        | ir::PairEvent::Mentors
        | ir::PairEvent::BecomesUnattachedFrom
        | ir::PairEvent::ChampionedWith
        | ir::PairEvent::Stations
        | ir::PairEvent::EntersAttachedTo
        | ir::PairEvent::TransformsInto => {
            return Err(lowering.refuse(TYPE, event, NodeCapability::Slot("grouped combat pair")));
        }
    };
    let predicate = super::event_pair::described_counterpart(lowering, others);
    let mut predicate = predicate
        .ok_or_else(|| lowering.field("others", |lowering| refuse_subject(lowering, others)))?;
    if let TargetSpecPredicate::PermanentColors(colors) = &mut predicate {
        colors.sort_unstable();
        if colors.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(lowering.field("others", |lowering| refuse_subject(lowering, others)));
        }
    }
    let subject = if attached {
        TriggerSubject::AttachedObject
    } else {
        TriggerSubject::Source
    };
    let mut grouped = spec(kind, subject);
    grouped.object_filter = Some(predicate);
    Ok(NodeTrigger::single(grouped, !attached))
}

/// "A permanent you control transforms into a creature". The source would need
/// a filter on its own transition, which its observer does not test.
fn transforms_into(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    objects: &ir::ObjectFilter,
    others: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    if is_source(objects) {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("a filter on the source's own transformation"),
        ));
    }
    super::group_trigger::lower(
        lowering,
        &ir::ObjectFilter::AllOf(vec![objects.clone(), others.clone()]),
        TriggerEventKind::Transforms,
        TriggerSubject::Any,
    )
}

/// An ability that waits for any of several events is one trigger for each
/// event: each event that happens puts the ability on the stack once
/// (rule 603.2). The body may read the source only when it can after every
/// one of the events.
fn alternatives(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    events: &[ir::EventSpec],
) -> Lowered<NodeTrigger> {
    if let Some(damage) = damage_event::recipient_alternatives(events) {
        return damage_event(lowering, event, &damage);
    }
    if let Some(trigger) = cast_or_copy(lowering, events)? {
        return Ok(trigger);
    }
    if lowering.battlefield_only()
        && let Some(trigger) = entry_or_haunted_death(events)
    {
        return Ok(trigger);
    }
    if lowering.battlefield_only()
        && let Some(trigger) = super::event_activated::tap_or_activation(lowering, events)
            .or_else(|| super::event_subject::colored_damage(events))
    {
        return Ok(trigger);
    }
    // Each arm supplies one direction; only the complementary pair can
    // use the runtime's symmetric player-Aura attack observer.
    if lowering.battlefield_only() && lowering.enchanted_controller.is_some() {
        let directions: Option<Vec<_>> = events
            .iter()
            .map(super::event_attack::attached_player_attack)
            .collect();
        if let Some(directions) = directions
            && matches!(
                directions.as_slice(),
                [
                    super::event_attack::AttachedPlayerAttack::ControllerAttacksHost,
                    super::event_attack::AttachedPlayerAttack::HostAttacksController
                ] | [
                    super::event_attack::AttachedPlayerAttack::HostAttacksController,
                    super::event_attack::AttachedPlayerAttack::ControllerAttacksHost
                ]
            )
        {
            return Ok(NodeTrigger::single(
                spec(
                    TriggerEventKind::AttackersDeclared,
                    TriggerSubject::AttacksAttachedOrSourcePlayer,
                ),
                true,
            ));
        }
    }
    if let Some(one) = super::event_attack::player_or_planeswalker(events) {
        return event_part(lowering, &one);
    }
    let lowered = lowering.each("events", events, |lowering, event| {
        event_part(lowering, event)
    })?;
    // Activation and other events can record different player roles. The
    // multi-event frame does not yet bind a separate controller for all
    // alternatives, so a body reading "you" could otherwise use an event player.
    // "Whenever you activate" records the controller, who is that player.
    if lowered.iter().any(|trigger| {
        std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .any(|spec| {
                spec.event == TriggerEventKind::AbilityActivated
                    && spec.controller_scope != TriggerControllerScope::SourceController
            })
    }) {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("the activating player beside other events"),
        ));
    }
    let damage_subject = shared_damage_side(&lowered);
    let mut reads_source = true;
    let mut specs: Vec<TriggerSpec> = Vec::new();
    // A declaration that keeps no member can stand beside a departure.
    // Check the flattened subscriptions again in lower_event.
    let separate_declaration = matches!(lowered.as_slice(), [a, b]
        if a.alternatives.is_empty() && b.alternatives.is_empty()
            && declaration_and_departure(&a.spec, &b.spec));
    let mut unbound_members = false;
    for next in lowered {
        let unbound_mill = next.spec.zone_change_reason == ZoneChangeReasonFilter::MillByEachPlayer
            && next.captures.as_ref().is_some_and(Vec::is_empty);
        let unbound_declaration = separate_declaration
            && next.spec.event == TriggerEventKind::AttackersDeclared
            && next.captures.as_ref().is_some_and(Vec::is_empty);
        unbound_members |= unbound_mill || unbound_declaration;
        // "Fight or become blocked": two groups of different changes, and
        // neither keeps a member.
        let unbound_combat = next.spec.subject == TriggerSubject::SimultaneousMatching
            && matches!(
                next.spec.event,
                TriggerEventKind::BecomesBlocked
                    | TriggerEventKind::ObjectAct(vizier_content_magic::ObjectAct::Fights)
            )
            && next.captures.as_ref().is_some_and(Vec::is_empty);
        // A program that names nothing of its event needs no stored value,
        // and no player of an attack group.
        let unread = lowering.event_unread
            && next.captures.as_deref().is_some_and(|captures| {
                use crate::TriggerCapture::{AttackingPlayer, DefendingPlayer};
                matches!(captures, [] | [AttackingPlayer | DefendingPlayer])
            });
        unbound_members |= unread;
        let unbound = unbound_mill || unbound_declaration || unbound_combat || unread;
        if next.captures.is_some() && !unbound {
            return Err(lowering.refuse(
                TYPE,
                event,
                NodeCapability::Engine("one capture shared by several events"),
            ));
        }
        // An attached tap, attack or block supplies a host object. A shared
        // body may bind its source separately; the frame checks that binding
        // at emission.
        reads_source &= next.reads_source
            || (matches!(
                next.spec.event,
                TriggerEventKind::PermanentTapped
                    | TriggerEventKind::AttackersDeclared
                    | TriggerEventKind::BecomesBlocking
            ) && next.spec.subject == TriggerSubject::AttachedObject);
        specs.push(next.spec);
        specs.extend(next.alternatives);
    }
    // The later-play observer needs its own condition.
    if specs.iter().any(|spec| {
        spec.event == TriggerEventKind::LandPlayed
            && !spec
                .observation_condition
                .as_ref()
                .is_some_and(TriggerObservationCondition::marks_card_play)
    }) {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("a land play observation beside other events"),
        ));
    }
    // A discard or sacrifice may also satisfy a general move from that
    // zone. Two observers would fire twice for one occurrence (603.2c).
    // Distinct origins, such as hand and battlefield, are disjoint.
    for (i, observed) in specs.iter().enumerate() {
        if matches!(
            observed.zone_change_reason,
            ZoneChangeReasonFilter::Discard
                | ZoneChangeReasonFilter::Cycling
                | ZoneChangeReasonFilter::Sacrifice
        ) && specs.iter().enumerate().any(|(j, other)| {
            i != j
                && other.event == TriggerEventKind::ZoneChange
                && (other.from_zone.is_none() || observed.from_zone == other.from_zone)
                && !disjoint_from_sacrifice(observed, other)
        }) {
            return Err(lowering.refuse(
                TYPE,
                event,
                NodeCapability::Slot("overlapping zone change events"),
            ));
        }
    }
    let mut merged = super::event_pair::sides(join_source_and_others(lowering, event, specs)?);
    // The same creature can be identified as the recipient of damage
    // and as the object tapped. Both collectors bind the original host.
    if let [first, second] = merged.as_slice() {
        let damage = spec(
            TriggerEventKind::Damage,
            TriggerSubject::DamageRecipientAttachedObject,
        );
        let mut tapped = spec(
            TriggerEventKind::PermanentTapped,
            TriggerSubject::AttachedObject,
        );
        tapped.object_filter = Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ]));
        if (*first == damage && *second == tapped) || (*second == damage && *first == tapped) {
            let mut shared = spec(TriggerEventKind::PermanentTapped, damage.subject);
            shared.additional_events.push(TriggerEventKind::Damage);
            return Ok(NodeTrigger::single(shared, false));
        }
    }
    // Grouped blocking and being blocked use the same counterpart test and
    // one source binding. The collector checks whether any opponent matches.
    if let [first, second] = merged.as_mut_slice()
        && first.subject == TriggerSubject::Source
        && second.subject == TriggerSubject::Source
        && first.object_filter.is_some()
        && first.object_filter == second.object_filter
    {
        let mut first_plain = first.clone();
        let mut second_plain = second.clone();
        first_plain.object_filter = None;
        second_plain.object_filter = None;
        if first_plain == spec(first.event, TriggerSubject::Source)
            && second_plain == spec(second.event, TriggerSubject::Source)
            && matches!(
                (first.event, second.event),
                (
                    TriggerEventKind::BecomesBlocking,
                    TriggerEventKind::BecomesBlocked
                ) | (
                    TriggerEventKind::BecomesBlocked,
                    TriggerEventKind::BecomesBlocking
                )
            )
        {
            if first.event == TriggerEventKind::BecomesBlocked {
                std::mem::swap(first, second);
            }
            first.additional_events.push(second.event);
            merged.truncate(1);
        }
    }
    // The catalog represents these combat roles as two events of
    // one source ability. Neither arm can supply a separate capture.
    if let [first, second] = merged.as_mut_slice()
        && matches!(
            first.subject,
            TriggerSubject::Source | TriggerSubject::AttachedObject
        )
        && *first == spec(first.event, first.subject)
        && *second == spec(second.event, first.subject)
    {
        use TriggerEventKind::{AttackersDeclared, BecomesBlocked, BecomesBlocking};
        // AnyOf can present the alternatives in either order. Put the
        // observer's primary event first in the shared catalog trigger.
        if matches!(
            (first.event, second.event),
            (BecomesBlocked, BecomesBlocking) | (BecomesBlocking, AttackersDeclared)
        ) {
            std::mem::swap(first, second);
        }
        if matches!(
            (first.event, second.event),
            (BecomesBlocking, BecomesBlocked) | (AttackersDeclared, BecomesBlocking)
        ) {
            first.additional_events.push(second.event);
            merged.truncate(1);
        }
    }
    // Emit the entry of the source before its other events.
    merged.sort_by_key(|spec| {
        !(spec.event == TriggerEventKind::ZoneChange
            && spec.from_zone.is_none()
            && spec.to_zone == Some(AbilityZone::Battlefield))
    });
    join_full_unlock(&mut merged);
    let mut merged = merged.into_iter();
    let Some(spec) = merged.next() else {
        return Err(lowering.refuse(TYPE, event, NodeCapability::Slot("alternative events")));
    };
    let trigger = NodeTrigger::single(spec, reads_source);
    Ok(NodeTrigger {
        alternatives: merged.collect(),
        damage_subject,
        captures: unbound_members.then(Vec::new).or(trigger.captures.clone()),
        ..trigger
    })
}

/// The source enters the battlefield (rule 603.6a) or dies (rule 700.4).
fn zone_change(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    from: Option<&ir::EventZone>,
    to: &ir::EventZone,
) -> Lowered<NodeTrigger> {
    let enters = matches!(from, None | Some(ir::EventZone::Graveyard))
        && matches!(to, ir::EventZone::Battlefield);
    let dies =
        matches!(from, Some(ir::EventZone::Battlefield)) && matches!(to, ir::EventZone::Graveyard);
    let departs = matches!(from, Some(ir::EventZone::Battlefield));
    let mut spec = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    if enters {
        if matches!(from, Some(ir::EventZone::Graveyard)) {
            spec.from_zone = Some(AbilityZone::Graveyard);
        }
        spec.to_zone = Some(AbilityZone::Battlefield);
    } else if lowering.graveyard_only()
        && matches!(from, Some(ir::EventZone::Graveyard))
        && let Some(destination) = moves::card_zone(to)
        && destination != AbilityZone::Graveyard
    {
        // The card sees its own departure as it last existed (603.10a).
        spec.from_zone = Some(AbilityZone::Graveyard);
        spec.to_zone = Some(destination);
    } else if dies {
        spec.from_zone = Some(AbilityZone::Battlefield);
        spec.to_zone = Some(AbilityZone::Graveyard);
    } else if departs && moves::card_zone(to).is_some() {
        // The source leaves the battlefield for that zone (rule 603.6c).
        spec.from_zone = Some(AbilityZone::Battlefield);
        spec.to_zone = moves::card_zone(to);
    } else if matches!(to, ir::EventZone::Graveyard)
        && matches!(
            from,
            None | Some(ir::EventZone::Hand | ir::EventZone::Library)
        )
        && (lowering.battlefield_only() || lowering.graveyard_only())
    {
        // "Is put into a graveyard from anywhere" is not a leaves-the-
        // battlefield ability: the card sees its own arrival from the
        // graveyard (rule 603.6c).
        lowering.zones = Some(vec![AbilityZone::Graveyard]);
        spec.from_zone = from.and_then(moves::card_zone);
        spec.to_zone = Some(AbilityZone::Graveyard);
    } else {
        // A card that moves has to see its own move from where it arrives.
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("a card that observes its own move between those zones"),
        ));
    }
    Ok(NodeTrigger::single(spec, enters))
}

/// An event that happens to the source on the battlefield.
fn source_event(lowering: &mut Lowering, event: ir::ObjectEvent) -> Lowered<NodeTrigger> {
    let kind = match event {
        // Declared as an attacker (rule 508.1), not put onto the
        // battlefield attacking (rule 508.3a).
        ir::ObjectEvent::Attacks => TriggerEventKind::AttackersDeclared,
        // Each combat role changes once even if several opposing
        // creatures form pairs with this one (rules 509.3a and 509.3c).
        // EventSpec::Pair needs a separate observation for each pair.
        ir::ObjectEvent::Blocks => TriggerEventKind::BecomesBlocking,
        ir::ObjectEvent::BecomesBlocked => TriggerEventKind::BecomesBlocked,
        // This status is observed on declaration of blockers. An attacker
        // does not become unblocked when all blockers leave (509.3g).
        ir::ObjectEvent::AttacksAndIsNotBlocked => TriggerEventKind::AttackerUnblocked,
        ir::ObjectEvent::TurnsFaceUp => {
            return Ok(source_transition(TriggerEventKind::TurnsFaceUp));
        }
        // Plot permission is created for the new card in exile. The
        // collector captures that live source for the resolving ability.
        ir::ObjectEvent::Plotted => {
            if !lowering
                .zones
                .as_ref()
                .is_some_and(|zones| zones.contains(&AbilityZone::Exile))
            {
                return Err(lowering.refuse(
                    "ObjectEvent",
                    &event,
                    NodeCapability::Slot("plot trigger scope"),
                ));
            }
            return Ok(NodeTrigger::single(
                spec(TriggerEventKind::BecomesPlotted, TriggerSubject::Source),
                true,
            ));
        }
        ir::ObjectEvent::BecomesTapped => {
            return Ok(source_transition(TriggerEventKind::PermanentTapped));
        }
        ir::ObjectEvent::BecomesUntapped => {
            return Ok(source_transition(TriggerEventKind::BecomesUntapped));
        }
        // The source leaves the battlefield for any zone (rule 603.6c). It
        // is a new object afterwards (rule 400.7), so the body cannot read
        // it.
        ir::ObjectEvent::LeavesBattlefield | ir::ObjectEvent::LeavesWithoutDying => {
            let mut spec = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
            spec.from_zone = Some(AbilityZone::Battlefield);
            if event == ir::ObjectEvent::LeavesWithoutDying {
                spec.observation_condition = Some(TriggerObservationCondition::LeavesWithoutDying);
            }
            return Ok(NodeTrigger::single(spec, false));
        }
        ir::ObjectEvent::BecomesMonstrous if lowering.battlefield_only() => {
            TriggerEventKind::BecomesMonstrous
        }
        // CR 506.5 checks the whole declaration once. A different lone
        // attacker does not trigger this ability, even under the same controller.
        ir::ObjectEvent::AttacksAlone if lowering.battlefield_only() => {
            return Ok(NodeTrigger::single(
                spec(
                    TriggerEventKind::AttackersDeclared,
                    TriggerSubject::SourceAttackingAlone,
                ),
                true,
            ));
        }
        ir::ObjectEvent::Transforms => {
            return Ok(source_transition(TriggerEventKind::Transforms));
        }
        ir::ObjectEvent::PhasesIn => {
            return Ok(source_transition(TriggerEventKind::PhasesIn));
        }
        ir::ObjectEvent::PhasesOut => {
            return Ok(source_transition(TriggerEventKind::PhasesOut));
        }
        ir::ObjectEvent::Mutates => {
            return Ok(source_transition(TriggerEventKind::Mutates));
        }
        ir::ObjectEvent::Specializes => {
            return Ok(source_transition(TriggerEventKind::Specializes));
        }
        ir::ObjectEvent::AttacksAlone
        | ir::ObjectEvent::BecomesMonstrous
        | ir::ObjectEvent::TappedForMana
        | ir::ObjectEvent::LeavesGraveyard
        | ir::ObjectEvent::Crewed
        | ir::ObjectEvent::Explores
        | ir::ObjectEvent::Connives
        | ir::ObjectEvent::Fights
        | ir::ObjectEvent::BecomesRenowned
        | ir::ObjectEvent::BecomesSaddled
        | ir::ObjectEvent::Evolves
        | ir::ObjectEvent::Devoured
        | ir::ObjectEvent::Destroyed
        | ir::ObjectEvent::Sacrificed
        | ir::ObjectEvent::Trains
        | ir::ObjectEvent::CumulativeUpkeepPaid
        | ir::ObjectEvent::EchoPaid
        | ir::ObjectEvent::TappedForTeamwork
        | ir::ObjectEvent::FinalChapterResolves
        | ir::ObjectEvent::FinalChapterTriggers
        | ir::ObjectEvent::Countered => {
            return Err(lowering.refuse(
                "ObjectEvent",
                &event,
                NodeCapability::Engine(object_event_gap(event)),
            ));
        }
    };
    Ok(NodeTrigger::single(
        spec(kind, TriggerSubject::Source),
        true,
    ))
}

/// A change to the source permanent itself, observed by its controller.
fn source_transition(event: TriggerEventKind) -> NodeTrigger {
    let mut trigger = spec(event, TriggerSubject::Source);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    NodeTrigger::single(trigger, true)
}

/// Another object enters the battlefield (rule 603.6a), dies (rule 700.4)
/// or leaves it (rule 603.6c).
fn other_zone_change(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    objects: &ir::ObjectFilter,
    from: Option<&ir::EventZone>,
    to: &ir::EventZone,
) -> Lowered<NodeTrigger> {
    let (from_zone, to_zone) = if from.is_none() && matches!(to, ir::EventZone::Battlefield) {
        (None, AbilityZone::Battlefield)
    } else if matches!(from, Some(ir::EventZone::Battlefield))
        && matches!(to, ir::EventZone::Graveyard)
    {
        (Some(AbilityZone::Battlefield), AbilityZone::Graveyard)
    } else if matches!(from, Some(ir::EventZone::Battlefield))
        && matches!(to, ir::EventZone::Exile)
        && is_attached_host(objects)
    {
        (Some(AbilityZone::Battlefield), AbilityZone::Exile)
    } else {
        return moves::lower(lowering, event, objects, from, to);
    };
    // Rule 702.55. The card in exile observes the death of just the
    // permanent linked to it. It does not observe its own departure.
    if to_zone == AbilityZone::Graveyard
        && lowering.zones.as_deref() == Some(&[AbilityZone::Exile])
        && matches!(objects,ir::ObjectFilter::SameObject(ir::ObjectRef::HauntedBy(source)) if matches!(source.as_ref(),ir::ObjectRef::Source))
    {
        return Ok(NodeTrigger::single(haunted_death(), false));
    }
    if to_zone == AbilityZone::Graveyard && super::event_subject::damaged_creature(objects) {
        let mut trigger = spec(
            TriggerEventKind::ZoneChange,
            TriggerSubject::DamagedBySourceThisTurn,
        );
        trigger.from_zone = from_zone;
        trigger.to_zone = Some(to_zone);
        trigger.object_filter = Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ]));
        return Ok(NodeTrigger::single(trigger, true));
    }
    if to_zone == AbilityZone::Graveyard
        && let Some(rest) = super::event_subject::narrowed_damaged_creature(objects)
    {
        return damaged::narrowed(lowering, &rest);
    }
    // Observe the host before it leaves play (rule 603.10a). The frame
    // chooses the captured incarnation from the body's use of the event.
    if from_zone == Some(AbilityZone::Battlefield)
        && is_attached_host(objects)
        && (lowering.host_type().is_some() || lowering.host.is_some_and(Host::admits_noncreature))
    {
        let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::AttachedObject);
        trigger.from_zone = from_zone;
        trigger.to_zone = Some(to_zone);
        trigger.object_filter = lowering
            .host_type()
            .map(|host| TargetSpecPredicate::PermanentTypes(vec![host]));
        // The dying host and the Aura are distinct. Source queries read
        // the latter by reference, even after state-based actions (608.2h).
        return Ok(NodeTrigger::single(trigger, true));
    }
    let view = if to_zone == AbilityZone::Graveyard {
        SubjectView::Death
    } else {
        SubjectView::Live
    };
    let subject = lowering.field("objects", |lowering| zone_subject(lowering, objects, view))?;
    let mut trigger = spec(
        TriggerEventKind::ZoneChange,
        if subject.includes_source {
            TriggerSubject::SourceOrMatching
        } else {
            TriggerSubject::Any
        },
    );
    trigger.from_zone = from_zone;
    trigger.to_zone = Some(to_zone);
    if subject.to_controllers_graveyard {
        trigger.observation_condition = Some(TriggerObservationCondition::ToSourceControllersZone);
    }
    trigger.object_filter = subject.predicate;
    trigger.controller_scope = subject.scope;
    trigger.exclude_source = subject.exclude_source;
    // A filter can include the observer itself. It still triggers using
    // the pre-event state (rule 603.10a). A live-source effect cannot
    // act on the new object if the observer also left the battlefield.
    Ok(NodeTrigger::single(trigger, true))
}

/// Another object leaves the battlefield (rule 603.6c).
fn other_object_event(
    lowering: &mut Lowering,
    event: ir::ObjectEvent,
    objects: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    if event == ir::ObjectEvent::LeavesBattlefield
        && lowering.battlefield_only()
        && super::filter::tokens_created_with_source(objects)
    {
        let mut departure = spec(
            TriggerEventKind::ZoneChange,
            TriggerSubject::TokenCreatedBySource,
        );
        departure.from_zone = Some(AbilityZone::Battlefield);
        return Ok(NodeTrigger::single(departure, true));
    }
    if is_attached_host(objects)
        && lowering.host_type() == Some(PermanentType::Creature)
        && matches!(
            event,
            ir::ObjectEvent::BecomesBlocked | ir::ObjectEvent::AttacksAndIsNotBlocked
        )
        && lowering.battlefield_only()
    {
        let kind = if event == ir::ObjectEvent::BecomesBlocked {
            TriggerEventKind::BecomesBlocked
        } else {
            TriggerEventKind::AttackerUnblocked
        };
        return Ok(NodeTrigger::single(
            spec(kind, TriggerSubject::AttachedObject),
            false,
        ));
    }
    if is_attached_host(objects)
        && lowering.host_type() == Some(PermanentType::Creature)
        && matches!(event, ir::ObjectEvent::Attacks | ir::ObjectEvent::Blocks)
    {
        let event = if event == ir::ObjectEvent::Attacks {
            TriggerEventKind::AttackersDeclared
        } else {
            TriggerEventKind::BecomesBlocking
        };
        return Ok(NodeTrigger::single(
            spec(event, TriggerSubject::AttachedObject),
            false,
        ));
    }
    if is_attached_host(objects)
        && lowering
            .host
            .is_some_and(super::context::Host::admits_noncreature)
        && event == ir::ObjectEvent::LeavesBattlefield
        && lowering.battlefield_only()
    {
        let mut departure = spec(TriggerEventKind::ZoneChange, TriggerSubject::AttachedObject);
        departure.from_zone = Some(AbilityZone::Battlefield);
        departure.object_filter = Some(TargetSpecPredicate::PermanentTypes(
            PermanentType::ALL.to_vec(),
        ));
        return Ok(NodeTrigger::single(departure, false));
    }
    if is_attached_host(objects)
        && let Some(host) = lowering.host_type()
        && (host == PermanentType::Creature && event == ir::ObjectEvent::LeavesBattlefield
            || matches!(
                host,
                PermanentType::Land | PermanentType::Creature | PermanentType::Artifact
            ) && event == ir::ObjectEvent::BecomesTapped)
    {
        let mut trigger = if event == ir::ObjectEvent::BecomesTapped {
            spec(
                TriggerEventKind::PermanentTapped,
                TriggerSubject::AttachedObject,
            )
        } else {
            let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::AttachedObject);
            trigger.from_zone = Some(AbilityZone::Battlefield);
            trigger
        };
        trigger.object_filter = Some(TargetSpecPredicate::PermanentTypes(vec![host]));
        return Ok(NodeTrigger::single(trigger, false));
    }
    match event {
        // Each departing card is one event for both permanent and graveyard
        // observers (rules 603.2 and 603.10a).
        ir::ObjectEvent::LeavesGraveyard
            if lowering.battlefield_only() || lowering.graveyard_only() =>
        {
            batch::graveyard_cards(lowering, objects)
        }
        ir::ObjectEvent::BecomesTapped => {
            if matches!(objects, ir::ObjectFilter::Any) && lowering.battlefield_only() {
                return Ok(NodeTrigger::single(
                    spec(TriggerEventKind::PermanentTapped, TriggerSubject::Any),
                    true,
                ));
            }
            super::group_trigger::lower(
                lowering,
                objects,
                TriggerEventKind::PermanentTapped,
                TriggerSubject::Any,
            )
        }
        ir::ObjectEvent::LeavesBattlefield | ir::ObjectEvent::LeavesWithoutDying => {
            let subject = lowering.field("objects", |lowering| {
                zone_subject(lowering, objects, SubjectView::Departure)
            })?;
            let mut trigger = spec(
                TriggerEventKind::ZoneChange,
                if subject.includes_source {
                    TriggerSubject::SourceOrMatching
                } else {
                    TriggerSubject::Any
                },
            );
            trigger.from_zone = Some(AbilityZone::Battlefield);
            trigger.object_filter = subject.predicate;
            trigger.controller_scope = subject.scope;
            trigger.exclude_source = subject.exclude_source;
            if event == ir::ObjectEvent::LeavesWithoutDying {
                trigger.observation_condition =
                    Some(TriggerObservationCondition::LeavesWithoutDying);
            }
            Ok(NodeTrigger::single(trigger, true))
        }
        ir::ObjectEvent::Attacks => super::group_trigger::lower(
            lowering,
            objects,
            TriggerEventKind::AttackersDeclared,
            TriggerSubject::Any,
        ),
        ir::ObjectEvent::AttacksAlone => super::group_trigger::lower(
            lowering,
            objects,
            TriggerEventKind::AttackersDeclared,
            TriggerSubject::LoneAttacker,
        ),
        ir::ObjectEvent::Blocks => super::group_trigger::lower(
            lowering,
            objects,
            TriggerEventKind::BecomesBlocking,
            TriggerSubject::Any,
        ),
        ir::ObjectEvent::BecomesBlocked => super::group_trigger::lower(
            lowering,
            objects,
            TriggerEventKind::BecomesBlocked,
            TriggerSubject::Any,
        ),
        ir::ObjectEvent::BecomesUntapped => {
            if matches!(objects, ir::ObjectFilter::Any) && lowering.battlefield_only() {
                return Ok(NodeTrigger::single(
                    spec(TriggerEventKind::BecomesUntapped, TriggerSubject::Any),
                    true,
                ));
            }
            super::group_trigger::lower(
                lowering,
                objects,
                TriggerEventKind::BecomesUntapped,
                TriggerSubject::Any,
            )
        }
        ir::ObjectEvent::TurnsFaceUp => super::group_trigger::lower(
            lowering,
            &super::group_trigger::before_turning(objects),
            TriggerEventKind::TurnsFaceUp,
            TriggerSubject::Any,
        ),
        ir::ObjectEvent::Transforms => super::group_trigger::lower(
            lowering,
            objects,
            TriggerEventKind::Transforms,
            TriggerSubject::Any,
        ),
        ir::ObjectEvent::Mutates => super::group_trigger::lower(
            lowering,
            objects,
            TriggerEventKind::Mutates,
            TriggerSubject::Any,
        ),
        // No collector of these events tests the filter.
        ir::ObjectEvent::AttacksAndIsNotBlocked
        | ir::ObjectEvent::BecomesMonstrous
        | ir::ObjectEvent::Specializes
        | ir::ObjectEvent::TappedForMana
        | ir::ObjectEvent::LeavesGraveyard
        | ir::ObjectEvent::Crewed
        | ir::ObjectEvent::Explores
        | ir::ObjectEvent::PhasesIn
        | ir::ObjectEvent::PhasesOut
        | ir::ObjectEvent::Connives
        | ir::ObjectEvent::Fights
        | ir::ObjectEvent::BecomesRenowned
        | ir::ObjectEvent::BecomesSaddled
        | ir::ObjectEvent::Evolves
        | ir::ObjectEvent::Devoured
        | ir::ObjectEvent::Destroyed
        | ir::ObjectEvent::Sacrificed
        | ir::ObjectEvent::Trains
        | ir::ObjectEvent::CumulativeUpkeepPaid
        | ir::ObjectEvent::EchoPaid
        | ir::ObjectEvent::TappedForTeamwork
        | ir::ObjectEvent::FinalChapterResolves
        | ir::ObjectEvent::FinalChapterTriggers
        | ir::ObjectEvent::Countered
        | ir::ObjectEvent::Plotted => Err(lowering.field("objects", |lowering| {
            lowering.refuse(
                "ObjectFilter",
                objects,
                NodeCapability::Engine(object_event_gap(event)),
            )
        })),
    }
}

/// The controller sacrifices a permanent (701.21a). Observe its controller
/// and characteristics immediately before the move (603.10a), even when
/// a replacement sends it somewhere other than the graveyard.
fn sacrifice(
    lowering: &mut Lowering,
    controller: TriggerControllerScope,
    objects: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    let source = is_source(objects);
    let mut trigger = spec(
        TriggerEventKind::ZoneChange,
        if source {
            TriggerSubject::Source
        } else {
            TriggerSubject::Any
        },
    );
    trigger.from_zone = Some(AbilityZone::Battlefield);
    trigger.zone_change_reason = ZoneChangeReasonFilter::Sacrifice;
    trigger.controller_scope = controller;
    if !source && !matches!(objects, ir::ObjectFilter::Any) {
        let subject = zone_subject(lowering, objects, SubjectView::Departure)?;
        if subject.includes_source
            || (subject.scope != TriggerControllerScope::Any && subject.scope != controller)
        {
            return Err(refuse_subject(lowering, objects));
        }
        trigger.object_filter = subject.predicate;
        trigger.exclude_source = subject.exclude_source;
    }
    Ok(NodeTrigger::single(trigger, !source))
}

/// Events observed for a player (rules 119.9, 121.2 and 603.6a).
fn player_event_trigger(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    player_event: ir::PlayerEvent,
    players: &ir::PlayerSet,
    objects: Option<&ir::ObjectFilter>,
) -> Lowered<NodeTrigger> {
    if matches!(
        player_event,
        ir::PlayerEvent::MillsCard | ir::PlayerEvent::Mills
    ) {
        let trigger = moves::milled(lowering, player_event, players, objects)?;
        // "Mills one or more cards" is one occurrence for each player.
        return if player_event == ir::PlayerEvent::Mills {
            batch::grouped(lowering, event, trigger)
        } else {
            Ok(trigger)
        };
    }
    if let Some(trigger) =
        super::player_action::lower(lowering, event, player_event, players, objects)?
    {
        return Ok(trigger);
    }
    if matches!(player_event, ir::PlayerEvent::BecomesTarget) && lowering.battlefield_only() {
        return super::event_becomes_target::players(lowering, event, players, objects);
    }
    // A trigger of another zone would compile but never be collected (113.6
    // and 603.2). Day and night also reach graveyards, and so does the
    // sacrifice of a permanent, which is a departure (603.10a).
    if !lowering.battlefield_only()
        && !lowering.graveyard_only()
        && matches!(
            player_event,
            ir::PlayerEvent::Sacrifices | ir::PlayerEvent::DayNightChanges
        )
    {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("player event observer zone"),
        ));
    }
    match (player_event, objects) {
        (ir::PlayerEvent::PutsOntoBattlefield, Some(filter @ ir::ObjectFilter::Subtype(_)))
            if matches!(players, ir::PlayerSet::All) && lowering.battlefield_only() =>
        {
            let subject = lowering.field("objects", |lowering| {
                subject(lowering, filter, SubjectView::Live)
            })?;
            let mut entry = spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
            entry.object_filter = subject.predicate;
            entry.to_zone = Some(AbilityZone::Battlefield);
            let mut trigger = NodeTrigger::single(entry, true);
            trigger.captures = Some(vec![crate::TriggerCapture::BattlefieldEntryActor]);
            Ok(trigger)
        }
        (ir::PlayerEvent::PutsOntoBattlefield, Some(ir::ObjectFilter::AllOf(parts)))
            if matches!(players, ir::PlayerSet::All)
                && lowering.battlefield_only()
                && matches!(parts.as_slice(), [ir::ObjectFilter::CardType(CardType::Creature),ir::ObjectFilter::Not(no)]
                | [ir::ObjectFilter::Not(no),ir::ObjectFilter::CardType(CardType::Creature)]
                if matches!(no.as_ref(),ir::ObjectFilter::Token)) =>
        {
            let mut entry = spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
            let mut filter = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                TargetSpecControllerRelation::Any,
            );
            let TargetSpecPredicate::PermanentCharacteristics { nontoken, .. } = &mut filter else {
                unreachable!("creature filter")
            };
            *nontoken = true;
            entry.object_filter = Some(filter);
            entry.to_zone = Some(AbilityZone::Battlefield);
            let mut trigger = NodeTrigger::single(entry, true);
            trigger.captures = Some(vec![crate::TriggerCapture::BattlefieldEntryActor]);
            Ok(trigger)
        }
        // A player attacks once per nonempty declaration, independent
        // of the number of creatures declared as attackers (rule 508.3).
        (ir::PlayerEvent::Attacks, None)
            if matches!(
                players,
                ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            ) =>
        {
            let mut trigger = spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Any);
            trigger.controller_scope = TriggerControllerScope::SourceController;
            let mut event = NodeTrigger::single(trigger, true);
            event.captures = Some(Vec::new());
            Ok(event)
        }
        // "Whenever a player attacks": also once for each declaration. The
        // frame names the attacking player for a body that reads it.
        (ir::PlayerEvent::Attacks, None) if matches!(players, ir::PlayerSet::All) => {
            Ok(NodeTrigger::single(
                spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Any),
                true,
            ))
        }
        // A draw event is observed once per card (rule 121.2).
        (ir::PlayerEvent::Draws | ir::PlayerEvent::DrawsCard, None) => {
            let mut trigger = spec(TriggerEventKind::DrawCard, TriggerSubject::Any);
            trigger.controller_scope = lowering.field("players", |lowering| {
                // The draw observer has the attached player of this source.
                // Other player events do not share that binding.
                if let ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(aura)) = players
                    && matches!(aura.as_ref(), ir::ObjectRef::Source)
                    && lowering.battlefield_only()
                {
                    return Ok(TriggerControllerScope::AttachedController);
                }
                scope_of(players).ok_or_else(|| {
                    lowering.refuse(
                        "PlayerSet",
                        players,
                        NodeCapability::Engine("trigger controller scope for this set of players"),
                    )
                })
            })?;
            Ok(NodeTrigger::single(trigger, true))
        }
        (ir::PlayerEvent::CollectsEvidence, None)
            if lowering.battlefield_only()
                && matches!(
                    players,
                    ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                ) =>
        {
            let mut trigger = spec(TriggerEventKind::EvidenceCollected, TriggerSubject::Any);
            trigger.controller_scope = TriggerControllerScope::SourceController;
            Ok(NodeTrigger::single(trigger, true))
        }
        (ir::PlayerEvent::GainsLife, None)
            if matches!(
                players,
                ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            ) =>
        {
            let mut trigger = spec(TriggerEventKind::LifeGain, TriggerSubject::Any);
            trigger.controller_scope = TriggerControllerScope::SourceController;
            Ok(NodeTrigger::single(trigger, true))
        }
        (ir::PlayerEvent::LosesLife, None)
            if matches!(
                players,
                ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            ) =>
        {
            let mut trigger = spec(TriggerEventKind::LifeChange, TriggerSubject::Any);
            trigger.controller_scope = TriggerControllerScope::SourceController;
            Ok(NodeTrigger::single(trigger, true))
        }
        (
            ir::PlayerEvent::FullyUnlocksRoom,
            Some(ir::ObjectFilter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Room)),
        ) if matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        ) =>
        {
            let mut trigger = spec(TriggerEventKind::RoomFullyUnlocked, TriggerSubject::Any);
            trigger.controller_scope = TriggerControllerScope::SourceController;
            Ok(NodeTrigger::single(trigger, true))
        }
        (
            ir::PlayerEvent::UnlocksDoor,
            Some(ir::ObjectFilter::SameObject(ir::ObjectRef::Source)),
        ) if matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        ) =>
        {
            let mut trigger = spec(TriggerEventKind::RoomDoorUnlocked, TriggerSubject::Source);
            trigger.controller_scope = TriggerControllerScope::SourceController;
            Ok(NodeTrigger::single(trigger, true))
        }
        (ir::PlayerEvent::Sacrifices, Some(objects)) => {
            let controller = lowering.field("players", |lowering| {
                scope_of(players).ok_or_else(|| {
                    lowering.refuse(
                        "PlayerSet",
                        players,
                        NodeCapability::Slot("sacrificing player"),
                    )
                })
            })?;
            lowering.field("objects", |lowering| {
                sacrifice(lowering, controller, objects)
            })
        }
        (ir::PlayerEvent::FinishVoting, None)
            if matches!(players, ir::PlayerSet::All) && lowering.battlefield_only() =>
        {
            Ok(NodeTrigger::single(
                spec(TriggerEventKind::FinishVoting, TriggerSubject::Any),
                true,
            ))
        }
        (ir::PlayerEvent::DayNightChanges, None) if matches!(players, ir::PlayerSet::All) => {
            Ok(NodeTrigger::single(
                spec(TriggerEventKind::DayNightChanged, TriggerSubject::Any),
                true,
            ))
        }
        (ir::PlayerEvent::EntersUnderControl, Some(objects)) => {
            use ir::ObjectFilter::{AllOf, ControlledBy, Tapped};
            if matches!(players, ir::PlayerSet::All)
                && let AllOf(parts) = objects
                && let [ControlledBy(owner), Tapped] | [Tapped, ControlledBy(owner)] =
                    parts.as_slice()
                && matches!(owner, ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            {
                let mut trigger = spec(
                    TriggerEventKind::ZoneChange,
                    TriggerSubject::EnteredTappedPermanent,
                );
                trigger.to_zone = Some(AbilityZone::Battlefield);
                trigger.controller_scope = TriggerControllerScope::SourceController;
                return Ok(NodeTrigger::single(trigger, false));
            }
            let controller = lowering.field("players", |lowering| {
                scope_of(players).ok_or_else(|| {
                    lowering.refuse(
                        "PlayerSet",
                        players,
                        NodeCapability::Engine("trigger controller scope for this set of players"),
                    )
                })
            })?;
            let subject = lowering.field("objects", |lowering| {
                zone_subject(lowering, objects, SubjectView::Live)
            })?;
            // Both name the controller only when they agree.
            let scope = if subject.scope == TriggerControllerScope::Any {
                controller
            } else if controller == TriggerControllerScope::Any || controller == subject.scope {
                subject.scope
            } else {
                return Err(lowering.field("objects", |lowering| refuse_subject(lowering, objects)));
            };
            let mut trigger = spec(
                TriggerEventKind::ZoneChange,
                if subject.includes_source {
                    TriggerSubject::SourceOrMatching
                } else {
                    TriggerSubject::Any
                },
            );
            trigger.to_zone = Some(AbilityZone::Battlefield);
            trigger.object_filter = subject.predicate;
            trigger.controller_scope = scope;
            trigger.exclude_source = subject.exclude_source;
            Ok(NodeTrigger::single(trigger, true))
        }
        (ir::PlayerEvent::EntersUnderControl | ir::PlayerEvent::Sacrifices, None)
        | (
            ir::PlayerEvent::GainsLife
            | ir::PlayerEvent::LosesLife
            | ir::PlayerEvent::Draws
            | ir::PlayerEvent::Attacks
            | ir::PlayerEvent::Scries
            | ir::PlayerEvent::Surveils
            | ir::PlayerEvent::CommitsCrime
            | ir::PlayerEvent::SearchesLibrary
            | ir::PlayerEvent::LosesGame
            | ir::PlayerEvent::RollsDice
            | ir::PlayerEvent::WinsCoinFlip
            | ir::PlayerEvent::PlaysLand
            | ir::PlayerEvent::UnlocksDoor
            | ir::PlayerEvent::TapsForMana
            | ir::PlayerEvent::ChaosEnsues
            | ir::PlayerEvent::SetsSchemeInMotion
            | ir::PlayerEvent::Planeswalks
            | ir::PlayerEvent::EncountersPhenomenon
            | ir::PlayerEvent::FullyUnlocksRoom
            | ir::PlayerEvent::Expends
            | ir::PlayerEvent::EntersUnplayed
            | ir::PlayerEvent::DayNightChanges
            | ir::PlayerEvent::FinishVoting
            | ir::PlayerEvent::GameBegins
            | ir::PlayerEvent::LosesControl
            | ir::PlayerEvent::RingTempts
            | ir::PlayerEvent::CreatesToken
            | ir::PlayerEvent::Exerts
            | ir::PlayerEvent::Proliferates
            | ir::PlayerEvent::RevealsFirstCardDrawn
            | ir::PlayerEvent::PlaysCardFromExile
            | ir::PlayerEvent::PlaysLandFromExile
            | ir::PlayerEvent::PutsOntoBattlefield
            | ir::PlayerEvent::GetsEnergy
            | ir::PlayerEvent::BecomesMonarch
            | ir::PlayerEvent::CompletesDungeon
            | ir::PlayerEvent::TapsPermanent
            | ir::PlayerEvent::PlaysCard
            | ir::PlayerEvent::DrawsRevealedCard
            | ir::PlayerEvent::DrawsCard
            | ir::PlayerEvent::Seeks
            | ir::PlayerEvent::VisitsAttraction
            | ir::PlayerEvent::RollsADie
            | ir::PlayerEvent::RollsPlanarDie
            | ir::PlayerEvent::Shuffles
            | ir::PlayerEvent::Conjures
            | ir::PlayerEvent::ConjuresOther
            | ir::PlayerEvent::Discovers
            | ir::PlayerEvent::Clashes
            | ir::PlayerEvent::WinsClash
            | ir::PlayerEvent::Investigates
            | ir::PlayerEvent::CollectsEvidence
            | ir::PlayerEvent::PutsSticker
            | ir::PlayerEvent::PutsNameSticker
            | ir::PlayerEvent::PutsAbilitySticker
            | ir::PlayerEvent::PutsArtSticker
            | ir::PlayerEvent::PlacesSticker
            | ir::PlayerEvent::RollsToVisit
            | ir::PlayerEvent::Bends
            | ir::PlayerEvent::ChoosesRingBearer
            | ir::PlayerEvent::SolvesCase
            | ir::PlayerEvent::SelectsTargetsAtRandom
            | ir::PlayerEvent::SelectsModeAtRandom
            | ir::PlayerEvent::FlipsCoins
            | ir::PlayerEvent::Forages
            | ir::PlayerEvent::RollsHighestNatural
            | ir::PlayerEvent::RollsPlanarBlank
            | ir::PlayerEvent::Foretells
            | ir::PlayerEvent::PaysLife
            | ir::PlayerEvent::GivesGift
            | ir::PlayerEvent::LosesCoinFlip
            | ir::PlayerEvent::TurnsFaceUp
            | ir::PlayerEvent::SacrificesForEmerge
            | ir::PlayerEvent::PaysCumulativeUpkeep
            | ir::PlayerEvent::DeclinesCumulativeUpkeep
            | ir::PlayerEvent::MillsCard
            | ir::PlayerEvent::Mills
            | ir::PlayerEvent::ManifestsDread
            | ir::PlayerEvent::FacesDilemma
            | ir::PlayerEvent::OpensAttraction
            | ir::PlayerEvent::ClaimsPrize
            | ir::PlayerEvent::DiscardsAtRandom
            | ir::PlayerEvent::PlaysLandNotFromHand
            | ir::PlayerEvent::BottomsWhileScrying
            | ir::PlayerEvent::PlaneswalksAway
            | ir::PlayerEvent::BecomesTarget
            | ir::PlayerEvent::UntapsDuringUntapStep
            | ir::PlayerEvent::Guesses
            | ir::PlayerEvent::GroupsIntoPiles
            | ir::PlayerEvent::UntapsPermanent
            | ir::PlayerEvent::RollsNatural20,
            _,
        ) => Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine(unobserved_act(player_event)),
        )),
    }
}

#[cfg(test)]
#[path = "trigger_subject_identity_tests.rs"]
mod subject_identity_tests;

#[cfg(test)]
#[path = "trigger_subject_tests.rs"]
mod subject_tests;

#[cfg(test)]
#[path = "trigger/declaration_departure_tests.rs"]
mod declaration_departure_tests;

/// The controllers an event's players name: everyone, the ability's
/// controller or its controller's opponents.
pub(super) fn scope_of(players: &ir::PlayerSet) -> Option<TriggerControllerScope> {
    if matches!(players, ir::PlayerSet::All) {
        Some(TriggerControllerScope::Any)
    } else if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        Some(TriggerControllerScope::SourceController)
    } else if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        Some(TriggerControllerScope::OpponentOfSourceController)
    } else {
        None
    }
}

/// The casters that a cast trigger observes. "Enchanted player" and "the
/// chosen player" are read from the source as the spell is cast.
fn caster_scope(lowering: &Lowering, players: &ir::PlayerSet) -> Option<TriggerControllerScope> {
    if let Some(scope) = scope_of(players) {
        return Some(scope);
    }
    let ir::PlayerSet::One(player) = players else {
        return None;
    };
    if !lowering.battlefield_only() {
        return None;
    }
    if matches!(player, ir::PlayerRef::EnchantedBy(aura) if matches!(aura.as_ref(), ir::ObjectRef::Source))
    {
        return Some(TriggerControllerScope::AttachedController);
    }
    (matches!(player, ir::PlayerRef::Chosen)
        && matches!(
            lowering.single_entry_value(),
            Some(crate::EntryValueKind::Opponent | crate::EntryValueKind::Player)
        ))
    .then_some(TriggerControllerScope::ChosenPlayer)
}

/// The beginning of a step or phase of a player's turn.
// Step eligibility uses the attached object's controller. The trigger
// itself remains controlled by the source's controller.
pub(super) fn observes_attached_step(trigger: &NodeTrigger) -> bool {
    trigger.spec.event == crate::TriggerEventKind::StepOrPhase
        && trigger.spec.subject == crate::TriggerSubject::AttachedObject
}

/// The step or phase of every turn that `condition` narrows to the turns of
/// the ability's controller.
fn own_turn<'a>(event: &'a ir::EventSpec, condition: &ir::Condition) -> Option<&'a ir::TurnPoint> {
    if let ir::EventSpec::Turn {
        point,
        players: ir::PlayerSet::All,
    } = event
        && matches!(
            condition,
            ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController)
        )
    {
        return Some(point);
    }
    None
}

fn turn(
    lowering: &mut Lowering,
    point: &ir::TurnPoint,
    players: &ir::PlayerSet,
) -> Lowered<NodeTrigger> {
    let step = lowering.field("point", |lowering| {
        Ok(match point {
            ir::TurnPoint::UpkeepBegins => TriggerStep::Upkeep,
            ir::TurnPoint::DrawStepBegins => TriggerStep::Draw,
            ir::TurnPoint::CombatBegins => TriggerStep::BeginningOfCombat,
            ir::TurnPoint::EndStepBegins => TriggerStep::End,
            ir::TurnPoint::CleanupStepBegins => TriggerStep::Cleanup,
            ir::TurnPoint::FirstMainPhaseBegins => TriggerStep::FirstMainPhase,
            ir::TurnPoint::SecondMainPhaseBegins => TriggerStep::SecondMainPhase,
            // "At end of combat" means the start of its last step (511.2).
            ir::TurnPoint::CombatEnds => TriggerStep::EndOfCombat,
            // This tests the phase kind, including additional postcombat main phases.
            ir::TurnPoint::PostcombatMainPhaseBegins => TriggerStep::PostcombatMainPhase,
            ir::TurnPoint::MainPhaseBegins => TriggerStep::MainPhase,
            ir::TurnPoint::DeclareAttackersStepBegins | ir::TurnPoint::ExtraTurnBegins => {
                return Err(lowering.refuse(
                    "TurnPoint",
                    point,
                    NodeCapability::Engine("trigger step for this turn point"),
                ));
            }
        })
    });
    // Capture the actual attachment at the start of the step. Its controller
    // supplies the turn player even when the Aura has another controller.
    if matches!(
        step,
        Ok(TriggerStep::Upkeep | TriggerStep::Draw | TriggerStep::End)
    ) && lowering.host.is_some()
        && let ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)) = players
        && matches!(object.as_ref(), ir::ObjectRef::AttachedTo(source)
            if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        let mut spec = spec(
            TriggerEventKind::StepOrPhase,
            TriggerSubject::AttachedObject,
        );
        spec.step = Some(step?);
        return Ok(NodeTrigger::single(spec, true));
    }
    if lowering.battlefield_only()
        && lowering.enchanted_controller.is_some()
        && matches!(players, ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(source)) if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        let mut observer = spec(
            TriggerEventKind::StepOrPhase,
            TriggerSubject::AttachedObject,
        );
        observer.step = Some(step?);
        return Ok(NodeTrigger::single(observer, true));
    }
    if matches!(players, ir::PlayerSet::One(ir::PlayerRef::Chosen)) {
        if lowering.single_entry_value() != Some(crate::EntryValueKind::Opponent)
            || !lowering.battlefield_only()
        {
            return Err(lowering.refuse(
                "PlayerRef",
                &ir::PlayerRef::Chosen,
                NodeCapability::Engine("opponent chosen as the source entered, in an event"),
            ));
        }
        let mut spec = spec(TriggerEventKind::StepOrPhase, TriggerSubject::Any);
        spec.step = Some(step?);
        spec.controller_scope = TriggerControllerScope::ChosenPlayer;
        return Ok(NodeTrigger::single(spec, true));
    }
    // Other players include teammates. Keep this separate from the opponent
    // scope and let the step frame bind EventSubject to the boundary player.
    if matches!(
        players,
        ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
    ) {
        let mut observer = spec(
            TriggerEventKind::StepOrPhase,
            TriggerSubject::OtherPlayerStep,
        );
        observer.step = Some(step?);
        return Ok(NodeTrigger::single(observer, true));
    }
    // "Your upkeep" is the controller's turn, "each upkeep" every turn and
    // "each opponent's upkeep" a turn of one of the controller's opponents.
    let scope = lowering.field("players", |lowering| {
        scope_of(players).ok_or_else(|| {
            lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Engine("step trigger on the turns of this set of players"),
            )
        })
    });
    let (step, scope) = (step?, scope?);
    let mut spec = spec(TriggerEventKind::StepOrPhase, TriggerSubject::Any);
    spec.step = Some(step);
    spec.controller_scope = scope;
    Ok(NodeTrigger::single(spec, true))
}

/// A player casts a spell (rule 601.2i): the spell is on the stack as the
/// ability triggers (rule 603.2).
fn cast(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    spell_event: &ir::SpellEvent,
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    // A copy is not cast (rule 707.10).
    if matches!(spell_event, ir::SpellEvent::Copy) {
        return copy_alone(lowering, event, players, spells);
    }
    // A trigger on the spell being cast functions on the stack
    // (rules 113.6 and 601.2i). A copy is a different event.
    if lowering.zones.as_deref() == Some(&[AbilityZone::Stack])
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && matches!(spells, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
    {
        let mut cast = spec(TriggerEventKind::SpellCast, TriggerSubject::Source);
        cast.controller_scope = TriggerControllerScope::SourceController;
        return Ok(NodeTrigger::single(cast, false));
    }
    // "When you cast this spell from your hand" (rule 601.2a): the trigger of
    // the spell itself also tests where that cast began.
    if lowering.zones.as_deref() == Some(&[AbilityZone::Stack])
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && spell::own_spell_cast_from_hand(spells)
    {
        let mut cast = spec(TriggerEventKind::SpellCast, TriggerSubject::Source);
        cast.controller_scope = TriggerControllerScope::SourceController;
        cast.observation_condition = Some(TriggerObservationCondition::SpellCastFromHand);
        return Ok(NodeTrigger::single(cast, false));
    }
    if outside_controller_hand(event) {
        let mut spec = spec(TriggerEventKind::SpellCast, TriggerSubject::Any);
        spec.controller_scope = TriggerControllerScope::SourceController;
        spec.object_filter = Some(TargetSpecPredicate::Spell);
        spec.observation_condition = Some(TriggerObservationCondition::SpellCastOutsideHand);
        return Ok(NodeTrigger::single(spec, true));
    }
    let scope = lowering.field("players", |lowering| {
        caster_scope(lowering, players).ok_or_else(|| {
            lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Engine("trigger controller scope for this set of players"),
            )
        })
    });
    let (quality, mut target) = if let ir::ObjectFilter::AllOf(filters) = spells
        && let Some((quality, target)) = vocabulary::spell_and_target(filters)
        && lowering.battlefield_only()
    {
        (quality, Some(target))
    } else {
        (spells, None)
    };
    // A cast origin names the spell's predecessor, not its current stack
    // zone. The runtime observation carries this zone independently of
    // the spell predicate and the caster capture.
    let graveyard_origin = matches!(
        quality,
        ir::ObjectFilter::Cast {
            by: None,
            from: Some(ir::ZoneScope::Players {
                players: ir::PlayerSet::All,
                zone: ir::EventZone::Graveyard,
            }),
        }
    );
    let filter = lowering.field("spells", |lowering| {
        if graveyard_origin {
            Ok((TargetSpecPredicate::Spell, None))
        } else if target.is_none()
            && matches!(
                players,
                ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            )
        {
            spell::controller_cast_observation(lowering, quality)
        } else {
            spell_observation(lowering, quality)
        }
    });
    let (scope, (mut filter, observation)) = (scope?, filter?);
    // The trigger holds one observation. Beside another one, the predicate
    // of the spell tests its target.
    if target.is_some()
        && observation.is_some()
        && let ir::ObjectFilter::AllOf(parts) = spells
    {
        for part in parts {
            if matches!(part, ir::ObjectFilter::TargetsAny(..)) {
                filter = lowering.field("spells", |lowering| spell_filter(lowering, part))?;
                target = None;
            }
        }
    }
    let mut spec = spec(TriggerEventKind::SpellCast, TriggerSubject::Any);
    spec.object_filter = Some(filter);
    spec.controller_scope = scope;
    if graveyard_origin {
        spec.from_zone = Some(AbilityZone::Graveyard);
    }
    // One cast is observed once even if several targets qualify.
    spec.observation_condition = observation.or_else(|| {
        target.map(|kind| TriggerObservationCondition::SpellTargetsPermanentTypes(vec![kind]))
    });
    // The source reads as it does after any other event of its controller.
    Ok(NodeTrigger::single(spec, true))
}

mod spell;

/// A death of a creature that the source damaged this turn.
mod damaged;
pub(crate) use spell::outside_controller_hand;
use spell::{spell_alternatives, spell_filter, spell_observation};

mod object_condition;
pub(super) use object_condition::{departed_subject, hits_a_player, supplies_event_object};

mod source_filter;
use source_filter::{
    any_owner, source_from_controller_graveyard, source_to_controller_graveyard,
    source_to_own_graveyard,
};
pub(super) use source_filter::{is_attached_host, is_source};
mod subject;
use subject::{SubjectView, refuse_subject, subject, zone_subject};
pub(super) use subject::{last_known, retention_gap};

pub(in crate::oracle_node) mod batch;
pub(super) fn once_each_turn_group(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
) -> Option<NodeTrigger> {
    batch::once_each_turn_group(lowering, event)
}

mod copied_spell;
use copied_spell::{cast_or_copy, copy_alone};

mod counter_spell;
use counter_spell::caused_counter_spell;

mod joined;
use joined::{
    declaration_and_departure, disjoint_from_sacrifice, entry_or_haunted_death, haunted_death,
    join_full_unlock, join_source_and_others, leave_different_zones, shared_damage_side,
};

mod moves;

mod object_act;
mod object_gap;
use object_gap::{object_event_gap, unobserved_act, unobserved_event};

#[path = "trigger_discard.rs"]
mod discard;

#[path = "trigger_damage_event.rs"]
mod damage_event;
use damage_event::damage_event;

mod ordinal;
use ordinal::ordinal;

/// An intervening "if" clause (rule 603.4): the trigger checks it as the
/// event happens, and the ability does nothing when it is false again as
/// the ability would resolve. The catalog keeps the clause on the trigger
/// and the engine checks it at both moments. A dynamic comparison has
/// its own read-only frame, independent of the resolution parameters.
pub(super) fn intervening(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    mut trigger: Option<&mut NodeTrigger>,
) -> Lowered<Option<vizier_rules::Program>> {
    if event_state::bind_damage_history(condition, trigger.as_deref_mut()) {
        return Ok(None);
    }
    // "If you cast it and ...": the observer keeps how it was cast, and the
    // other condition is a program beside it (rule 603.4).
    if let ir::Condition::AllOf(parts) = condition
        && let [first, second] = parts.as_slice()
        && super::cast_facts::names_cast(first) != super::cast_facts::names_cast(second)
        && let Some(trigger) = trigger.as_deref_mut()
        && trigger.alternatives.is_empty()
    {
        let (cast, other) = if super::cast_facts::names_cast(first) {
            (first, second)
        } else {
            (second, first)
        };
        let beside = intervening(lowering, cast, Some(trigger))?;
        if beside.is_some() || trigger.spec.intervening_condition.is_none() {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("no record of the cast beside another condition"),
            ));
        }
        let program = object_condition::lower(lowering, other, Some(trigger))?;
        return Ok(Some(program));
    }
    if let Some(trigger) = trigger.as_deref_mut()
        && std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .any(|spec| spec.event == TriggerEventKind::LandPlayed)
        // A test of the played land can name the order of the play. A test
        // of another object reads it as for any event.
        && matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::EventSubject,
                ..
            }
        )
    {
        return super::player_action::later_land_play(lowering, condition, trigger);
    }
    // For a departing host, historic is a last-known characteristic.
    // The same fixed snapshot answers both checks of an intervening if.
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::EventSubject,
        filter: ir::ObjectFilter::AnyOf(types),
    } = condition
        && spell_alternatives(types) == Some(TargetSpecPredicate::Historic)
        && let Some(departure) = trigger.as_deref_mut()
        && departure.spec.event == TriggerEventKind::ZoneChange
        && departure.spec.subject == TriggerSubject::AttachedObject
        && departure.spec.from_zone == Some(AbilityZone::Battlefield)
        && departure.spec.to_zone.is_none()
        && departure.alternatives.is_empty()
        && departure.captures.is_none()
    {
        departure.spec.subject = TriggerSubject::AttachedObjectMatching;
        departure.spec.object_filter = Some(TargetSpecPredicate::Historic);
        return Ok(None);
    }
    // Each alternative must observe a true condition before the trigger
    // can be queued (rule 603.4). A combat role can be a secondary event.
    if trigger.as_ref().is_some_and(|trigger| {
        std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .flat_map(|spec| std::iter::once(&spec.event).chain(&spec.additional_events))
            // Phasing out looks back (rule 603.10b), and no read of a phased
            // out permanent has that moment.
            .any(|event| matches!(event, TriggerEventKind::PhasesOut))
    }) {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("observer cannot test an intervening condition"),
        ));
    }
    if let Some(trigger) = trigger.as_deref_mut() {
        intervening_if::name_declaring_player(condition, trigger);
    }
    if let Some(trigger) = trigger.as_deref_mut()
        && (super::meld::observe(lowering, condition, trigger)
            || intervening_if::lower(lowering, condition, trigger)
            || spell::kicked_spell(condition, trigger))
    {
        return Ok(None);
    }
    if let Some(program) = super::command_zone::intervening(condition)
        && trigger.is_some()
    {
        return Ok(Some(program));
    }
    if intervening_if::unique_greatest_life_exists(condition)
        && trigger.as_ref().is_some_and(|trigger| {
            trigger.spec.event == TriggerEventKind::StepOrPhase
                && trigger.alternatives.is_empty()
                && trigger.captures.is_none()
                && trigger.spec.additional_events.is_empty()
        })
    {
        return Ok(Some(
            crate::compiler_trigger_condition::unique_greatest_life_player_exists(),
        ));
    }
    // Source payment belongs to the predecessor that entered (400.7d).
    if let Some((color, minimum)) = super::spent_mana::mana_spent_at_least(condition)
        && let Some(trigger) = trigger.as_deref_mut()
        && trigger.spec.event == TriggerEventKind::ZoneChange
        && trigger.spec.subject == TriggerSubject::Source
        && trigger.spec.from_zone.is_none()
        && trigger.spec.to_zone == Some(crate::AbilityZone::Battlefield)
        && trigger.alternatives.is_empty()
    {
        trigger.spec.intervening_condition =
            Some(TriggerConditionSpec::SourceManaSpentAtLeast { color, minimum });
        return Ok(None);
    }
    // A permanent checks its own casting promise at entry and resolution.
    if let ir::Condition::GiftPromised(true) = condition
        && let Some(trigger) = trigger.as_deref_mut()
        && trigger.spec.event == TriggerEventKind::ZoneChange
        && trigger.spec.subject == TriggerSubject::Source
        && trigger.spec.from_zone.is_none()
        && trigger.spec.to_zone == Some(crate::AbilityZone::Battlefield)
        && trigger.alternatives.is_empty()
    {
        trigger.spec.intervening_condition = Some(TriggerConditionSpec::SourceGiftPromised);
        return Ok(None);
    }
    // Attack power is a fact of the declaration (rule 508.1). A later
    // change in power or a departing attacker cannot change that history.
    if let ir::Condition::PlayerDid {
        event:
            ir::PlayerHistory::AttackedWithTotalPower(
                ir::Comparison::GreaterOrEqual,
                ir::Expr::Constant(threshold),
            ),
        player: ir::PlayerRef::AbilityController,
        window: ir::ObjectWindow::ThisCombat,
    } = condition
        && *threshold >= 0
        && trigger.as_ref().is_some_and(|trigger| {
            trigger.spec.event == TriggerEventKind::AttackersDeclared
                && trigger.spec.subject == TriggerSubject::Source
                && trigger.spec.observation_condition.is_none()
                && trigger.spec.additional_events.is_empty()
                && trigger.alternatives.is_empty()
        })
        && let Some(trigger) = trigger
    {
        trigger.spec.observation_condition =
            Some(TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(*threshold));
        return Ok(None);
    }
    // Combat participation is retained by the engine through the end-of-combat
    // step and rechecked when the ability resolves (603.4).
    if source_attacked_or_blocked(condition)
        && let Some(trigger) = trigger.as_deref_mut()
        && trigger.spec.event == TriggerEventKind::StepOrPhase
        && trigger.spec.step == Some(TriggerStep::EndOfCombat)
        && trigger.alternatives.is_empty()
        && trigger.spec.additional_events.is_empty()
    {
        trigger.spec.intervening_condition =
            Some(TriggerConditionSpec::SourceAttackedOrBlockedThisCombat);
        return Ok(None);
    }
    // "If this creature is tapped" is the tap condition of a step trigger,
    // which the engine checks as the step begins and as the ability resolves.
    // Any other event reads it through the shared condition program.
    let tap = source_tap(condition).filter(|_| {
        trigger
            .as_deref()
            .is_none_or(|trigger| trigger.spec.event == TriggerEventKind::StepOrPhase)
    });
    let named = if tap.is_none() {
        intervening_condition(condition)
    } else {
        None
    };
    if tap.is_none() && named.is_none() {
        return object_condition::lower(lowering, condition, trigger.as_deref()).map(Some);
    }
    if let Some(trigger) = trigger {
        for spec in trigger.specs_mut() {
            if let Some(tap) = tap {
                spec.source_tap_condition = tap;
            }
            spec.intervening_condition.clone_from(&named);
            // The werewolf clauses are about the source's own transform.
            if matches!(
                named,
                Some(
                    TriggerConditionSpec::NoSpellsCastLastTurn
                        | TriggerConditionSpec::PlayerCastTwoOrMoreSpellsLastTurn
                )
            ) {
                spec.subject = TriggerSubject::Source;
            }
        }
    }
    Ok(None)
}

use super::turn_history::source_attacked_or_blocked;
mod condition_operands;
use condition_operands::source_tap;

/// The trigger condition an Oracle condition names.
fn intervening_condition(condition: &ir::Condition) -> Option<TriggerConditionSpec> {
    if super::turn_history::void_history(condition) {
        return Some(TriggerConditionSpec::All(vec![
            crate::EffectCondition::VoidCondition,
        ]));
    }
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
    {
        if let ir::ObjectFilter::State(state) = filter {
            return if matches!(state, ir::ObjectState::Kicked) {
                Some(TriggerConditionSpec::SourceWasKicked)
            } else if matches!(state, ir::ObjectState::Bargained) {
                Some(TriggerConditionSpec::SourceWasBargained)
            } else if matches!(state, ir::ObjectState::TributeNotPaid) {
                Some(TriggerConditionSpec::SourceTributeNotPaid)
            } else {
                None
            };
        }
        if matches!(
            filter,
            ir::ObjectFilter::Cast {
                by: Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
                from: None,
            }
        ) {
            return Some(TriggerConditionSpec::SourceWasCast);
        }
        return None;
    }
    // Rule 702.145: a werewolf transforms when no spells were cast last
    // turn, or when a player cast two or more.
    if let Some(named) = intervening_if::last_turn_spells(condition) {
        return Some(named);
    }
    if let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
        && let ir::ObjectSet::Zone {
            scope:
                ir::ZoneScope::Players {
                    zone: ir::EventZone::Battlefield,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
            kind: ir::ObjectKind::Permanent,
            filter,
        } = objects.as_ref()
        && vocabulary::own_commander(filter)
    {
        return Some(TriggerConditionSpec::All(vec![
            crate::EffectCondition::SourceControllerControlsOwnCommander,
        ]));
    }
    // "At least once this turn": the history of the turn, which only
    // grows, so the clause is true on resolution once it is true.
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(minimum),
            },
    } = condition
    else {
        return None;
    };
    let event = event.as_ref();
    if *minimum == 2 && super::scoped::nonland_permanents_entered(event) {
        return Some(TriggerConditionSpec::SourceControllerCelebration);
    }
    if *minimum != 1 {
        return None;
    }
    if matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::LeavesBattlefield,
            objects: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                ir::PlayerRef::AbilityController
            )),
        }
    ) {
        Some(TriggerConditionSpec::SourceControllerPermanentLeftBattlefieldThisTurn)
    } else if matches!(
        event,
        ir::EventSpec::ZoneChange {
            objects: ir::ObjectFilter::CardType(CardType::Creature),
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
        }
    ) {
        Some(TriggerConditionSpec::All(vec![
            crate::EffectCondition::CreaturesDiedThisTurn,
        ]))
    } else if matches!(
        event,
        ir::EventSpec::Player {
            event: ir::PlayerEvent::Attacks,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: None,
        }
    ) {
        Some(TriggerConditionSpec::SourceControllerAttackedThisTurn)
    } else {
        None
    }
}

/// An ability with a use limit (rule 603.2h) records each use on itself, and
/// the catalog keeps the limit for the events it observes: some uses each
/// turn, or one use for as long as its source is the same object.
pub(super) fn limit(
    lowering: &mut Lowering,
    limits: &ir::TriggerLimits,
    trigger: Option<&mut NodeTrigger>,
) -> Lowered<()> {
    let limit = match (limits.per_turn, limits.total) {
        (None, None) => return Ok(()),
        (Some(uses), None) if uses >= 1 => vizier_content_magic::TriggerUseLimit {
            uses,
            each_turn: true,
        },
        (None, Some(1)) => vizier_content_magic::TriggerUseLimit {
            uses: 1,
            each_turn: false,
        },
        (Some(_), None) | (_, Some(_)) => {
            return Err(lowering.refuse(
                "TriggerLimits",
                limits,
                NodeCapability::Engine("a use limit of this count and span"),
            ));
        }
    };
    let Some(trigger) = trigger else {
        return Ok(());
    };
    // One mark of an ability covers all of its events where one collector, or
    // the queue, admits each of them. An alternative is an ability of its own,
    // and the engine counts the alternatives of one line together.
    join_player_actions(trigger);
    if !std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .all(|spec| spec.event.shares_once_each_turn(&spec.additional_events))
    {
        return Err(lowering.refuse(
            "TriggerLimits",
            limits,
            NodeCapability::Engine("shared trigger limit"),
        ));
    }
    for spec in trigger.specs_mut() {
        // Untap observations use the catalog's dedicated per-grant tally.
        // Its admission contract is narrower than the general trait: the
        // event must be the source's own transition, with no condition to
        // combine with the limit.
        if spec.event == TriggerEventKind::BecomesUntapped
            && limit.uses == 1
            && limit.each_turn
            && spec.subject == TriggerSubject::Source
            && spec.controller_scope == TriggerControllerScope::SourceController
            && spec.observation_condition.is_none()
            && spec.intervening_condition.is_none()
        {
            spec.observation_condition = Some(TriggerObservationCondition::OnlyOnceEachTurn);
            continue;
        }
        if !spec.event.supports_once_each_turn() {
            return Err(lowering.refuse(
                "TriggerLimits",
                limits,
                NodeCapability::Engine("use limit on this event"),
            ));
        }
        // A departure observer spends the uses of one event together.
        if limit.uses > 1 && spec.from_zone == Some(crate::AbilityZone::Battlefield) {
            return Err(lowering.refuse(
                "TriggerLimits",
                limits,
                NodeCapability::Engine("several uses for a departure observer"),
            ));
        }
        let observation = spec.observation_condition.take().map(Box::new);
        spec.observation_condition = Some(if limit.uses == 1 && limit.each_turn {
            TriggerObservationCondition::OnceEachTurn(observation)
        } else {
            TriggerObservationCondition::UseLimit(limit, observation)
        });
    }
    Ok(())
}

/// Make one ability of alternatives that differ only in the player action.
fn join_player_actions(trigger: &mut NodeTrigger) {
    let action = |event| matches!(event, TriggerEventKind::PlayerAction(_));
    let shared = action(trigger.spec.event)
        && trigger.alternatives.iter().all(|other| {
            let mut same = other.clone();
            same.event = trigger.spec.event;
            action(other.event) && same == trigger.spec
        });
    if !shared {
        return;
    }
    for other in std::mem::take(&mut trigger.alternatives) {
        trigger.spec.additional_events.push(other.event);
    }
    trigger.spec.additional_events.sort();
    trigger.spec.additional_events.dedup();
}

/// A trigger on one event with no further condition.
pub(super) fn spec(event: TriggerEventKind, subject: TriggerSubject) -> TriggerSpec {
    TriggerSpec {
        event,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

/// The spells cast last turn, as the werewolf clauses count them.
#[cfg(test)]
#[path = "trigger_discard_tests.rs"]
mod discard_tests;

#[cfg(test)]
#[path = "trigger_spell_actor_tests.rs"]
mod spell_actor_tests;

#[cfg(test)]
#[path = "trigger_cast_tests.rs"]
mod cast_tests;

#[cfg(test)]
#[path = "trigger_limit_tests.rs"]
mod trigger_limit_tests;

#[cfg(test)]
#[path = "damage_death_tests.rs"]
mod damage_death_tests;

/// Read the granted trigger independently of the effect that grants it.
pub(super) fn noted_upkeep_damage(ability: &ir::Ability) -> Option<i64> {
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: ir::PlayerSet::One(ir::PlayerRef::NotedFor(source)),
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
        resolution_exception: None,
    } = ability
    else {
        return None;
    };
    if !matches!(source.as_ref(), ir::ObjectRef::Source)
        || !announcement.targets.is_empty()
        || announcement.modes.is_some()
    {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    recipients:
                        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::EventSubject)),
                    amount: ir::Expr::Constant(amount),
                    preventable: true,
                    rider: None,
                    additional,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (*amount > 0 && additional.is_empty()).then_some(*amount)
}
