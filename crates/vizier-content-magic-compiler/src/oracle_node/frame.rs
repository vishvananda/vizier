//! Owner of `ir::Ability`: the frame of one printed ability.

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, ActionSuspension, Operation, Program, ProgramAction, ProgramKind, ProposalKind,
};

use super::activation::{self, NodeActivation};
use super::attachment;
use super::bindings::{Bindings, EventBinding, EventPlayer, Resolution, Scope};
use super::casting;
use super::context::{Lowered, Lowering, NodeCapability};
use super::group::NodeGroup;
use super::keyword::{self, NodeKeyword};
use super::mechanic;
use super::mechanic_trigger;
use super::replacement::{self, NodeReplacement};
use super::scoped;
use super::static_ability::{self, NodeStatic};
use super::trigger::{self, NodeTrigger};
use super::trigger_rule;
use super::{body, targets};

mod cost_bindings;
mod counted_name;
#[path = "counter_stages.rs"]
mod counter_stages;
mod depletion;
mod entry;
mod event_frame;
mod mana_frame;
mod modal_trigger;
mod noted_mana;
mod shared_limit;
mod staged;
mod targeted;
mod two_kinds;

use cost_bindings::check_cost_bindings;

const TYPE: &str = "Ability";

#[cfg(test)]
#[path = "modes_tests.rs"]
mod modes_tests;

/// What node lowering produced for one ability.
#[allow(
    clippy::large_enum_variant,
    reason = "one short-lived value for each printed ability"
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeAbility {
    Spell(NodeBody),
    Activated(NodeActivated),
    /// Boxed: a trigger spec is several times the size of the others.
    Triggered(Box<NodeTriggered>),
    /// A keyword the face prints. It compiles to no ability.
    Keyword(NodeKeyword),
    /// The card owns the alternate characteristics of this inset (rule 718).
    Prototype,
    /// A restriction checked while constructing a deck.
    DeckRule(crate::CardDeckRestriction),
    /// An Aura's enchant ability: the Aura spell's target.
    Enchant(NodeBody),
    /// A static ability: its effect applies while its source is on the
    /// battlefield (rule 604.1).
    Static(NodeStatic),
    /// A permanent's replacement of its own entry (rule 614.12).
    Replacement(NodeReplacement),
    /// Abilities and declarations belonging to one printed ability.
    Group(Box<NodeGroup>),
}

/// The keyword actions of an ability that performs none.
static NO_KEYWORD_ACTIONS: BTreeSet<&'static str> = BTreeSet::new();
static DOUBLE_ACTION: std::sync::LazyLock<BTreeSet<&'static str>> =
    std::sync::LazyLock::new(|| BTreeSet::from(["Double"]));

impl NodeAbility {
    /// The keyword actions the ability performs, such as "Mill".
    #[must_use]
    pub fn keyword_actions(&self) -> &BTreeSet<&'static str> {
        match self {
            Self::Spell(body)
            | Self::Enchant(body)
            | Self::Activated(NodeActivated { body, .. }) => &body.keyword_actions,
            Self::Triggered(triggered) => &triggered.body.keyword_actions,
            Self::Group(group)
                if matches!(
                    group.kind,
                    super::group::GroupKind::StationSymbol { .. }
                        | super::group::GroupKind::Conditional
                ) =>
            {
                group
                    .parts
                    .iter()
                    .find(|part| part.role == super::group::PartRole::SourceCompanion)
                    .map_or(&NO_KEYWORD_ACTIONS, |part| part.ability.keyword_actions())
            }
            Self::Group(group)
                if matches!(
                    group.kind,
                    super::group::GroupKind::Class | super::group::GroupKind::Leveler
                ) && group.parts.len() == 1 =>
            {
                group.parts[0].ability.keyword_actions()
            }
            Self::Group(group) if matches!(group.kind, super::group::GroupKind::Mechanic) => group
                .parts
                .iter()
                .find(|part| part.role == super::group::PartRole::Printed)
                .map_or(&NO_KEYWORD_ACTIONS, |part| part.ability.keyword_actions()),
            // A granted ability performs its actions when the host
            // activates it.
            Self::Static(NodeStatic {
                grant: Some(grant), ..
            }) => grant.granted.ability.keyword_actions(),
            Self::Static(node)
                if matches!(
                    crate::decode_static_restriction(&node.program),
                    Ok(crate::StaticRestriction::DoubleDamageFromControlledOddManaSources)
                ) =>
            {
                &DOUBLE_ACTION
            }
            Self::Prototype
            | Self::DeckRule(_)
            | Self::Keyword(_)
            | Self::Static(_)
            | Self::Replacement(_)
            | Self::Group(_) => &NO_KEYWORD_ACTIONS,
        }
    }
}

/// An activated ability: its cost and limits, and the body that resolves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeActivated {
    pub activation: NodeActivation,
    pub body: NodeBody,
    /// A mana ability resolves as it is activated (rule 605.1a, 605.3a).
    pub mana_ability: bool,
    /// The keyword the ability is the declaration of: "Crew" for crew
    /// (rule 702.122a). The face's keyword list holds it.
    pub keyword: Option<&'static str>,
    /// The ability is Equip (rule 702.6a). The face's keyword list does
    /// not hold it: the activation spec carries the mark to the catalog.
    pub equip: bool,
}

/// A triggered ability: the event it waits for and the body that
/// resolves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeTriggered {
    /// A read-only predicate checked both when the event occurs and at resolution.
    pub condition: Option<Program>,
    pub trigger: NodeTrigger,
    pub body: NodeBody,
    /// The zones the ability functions in (rule 113.6), or `None` for the
    /// battlefield.
    pub zones: Option<Vec<crate::AbilityZone>>,
}

/// What a frame binds for its body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    Spell,
    Activated {
        /// The cost announces X (rules 601.2b and 602.2b). The effect may
        /// leave it unread: only the cost or a target's bound uses it then.
        variable_x: bool,
        cost_object: bool,
        payment_input: Option<super::payment_input::PaidObject>,
        /// The cost leaves the source where it is, so "it" or "this" of a
        /// delayed trigger means that permanent (rule 603.7c).
        source_stays: bool,
    },
    /// The host died, and this trigger follows the source Aura.
    AuraSuccessor,
    /// Only the last known characteristics of the source are available.
    SourceDeparture {
        battlefield: bool,
        successor_zone: Option<crate::AbilityZone>,
    },
    /// The trigger retained the observed departing object.
    ObservedDeparture,
    /// A triggered ability can refer to the original source.
    Triggered {
        reads_source: bool,
        /// Only identity comparisons are valid for this joined event.
        identity_source: bool,
        step_event: bool,
        beginning_combat: bool,
        attack_declaration: bool,
        controlled_attack_declaration: bool,
        attached_departure: bool,
        attached_graveyard_event: bool,
        event_successor_zone: Option<crate::AbilityZone>,
        /// The event itself specifies an arrival in a graveyard.
        graveyard_arrival: bool,
        source_entry: bool,
        /// Every event of the trigger happens to the source itself.
        source_subject: bool,
        /// The source is the dealer of the damage that the event is.
        source_dealer: bool,
        event_player: EventPlayer,
        subject_role: super::event_subject::Role,
        observes_object: bool,
        attached_tap_source: bool,
        pair: Option<crate::TriggerSubject>,
        discarded_card: Option<super::objects::DiscardedCard>,
        observed_permanent: Option<super::event_subject::ObservedPermanent>,
        damage_amount: super::bindings::EventAmount,
        clash_outcome: bool,
        finished_vote: bool,
        schedule_parent: super::delayed::general::Parent,
    },
}

impl Frame {
    fn payment_input(
        self,
        lowering: &Lowering,
        modal: bool,
    ) -> Option<super::payment_input::PaidObject> {
        // Every mode of a spell reads the objects of its one casting cost.
        if modal && self != Frame::Spell {
            return None;
        }
        match self {
            Frame::Spell => lowering.casting_input,
            Frame::Activated { payment_input, .. } => payment_input,
            Frame::AuraSuccessor
            | Frame::SourceDeparture { .. }
            | Frame::ObservedDeparture
            | Frame::Triggered { .. } => None,
        }
    }

    /// Each mode of a modal trigger finishes as the body does.
    fn finish_modes(
        self,
        lowering: &mut Lowering,
        ability: &ir::Ability,
        modes: Option<&mut NodeModes>,
    ) -> Lowered<()> {
        for mode in modes.into_iter().flat_map(|modes| &mut modes.modes) {
            self.finish_trigger(lowering, ability, &mut mode.program)?;
        }
        Ok(())
    }

    /// The engine validates the source successor capture against the
    /// complete program, including any effect after the Aura's return.
    fn finish_trigger(
        self,
        lowering: &mut Lowering,
        ability: &ir::Ability,
        program: &mut Program,
    ) -> Lowered<()> {
        // The isolated target-copy resolver uses the announcement on
        // the stack, including for an entry trigger (rule 707.10).
        if !program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                ActionKind::CopyTargetSpell,
            ))
        {
            program.kind = ProgramKind::TriggerResolution;
        }
        if self == Frame::AuraSuccessor
            && !vizier_content_magic::attached_source_return::is_program(program, false)
            && !vizier_content_magic::attached_source_return::is_token_program(program)
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("Aura successor capture"),
            ));
        }
        Ok(())
    }

    fn source_bindings(self) -> Bindings {
        match self {
            Frame::SourceDeparture { .. } => Bindings::with_departed_source(),
            Frame::Triggered {
                reads_source: false,
                identity_source: true,
                ..
            } => Bindings::with_source_identity(),
            Frame::ObservedDeparture
            | Frame::Spell
            | Frame::AuraSuccessor
            | Frame::Triggered {
                reads_source: false,
                ..
            } => Bindings::default(),
            Frame::Activated { .. }
            | Frame::Triggered {
                reads_source: true, ..
            } => Bindings::with_source(),
        }
    }
}

/// A body: its announced targets and its resolution program. A modal
/// body's targets and program are its first mode's, as the catalog reads
/// them.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent frame admission facts"
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeBody {
    pub(crate) subgame: Option<crate::ResolutionSubgameDefinition>,
    pub(super) notes_paid_mana_kind: bool,
    pub(super) linked_payment: bool,
    /// The ability resolves also when all its targets are illegal.
    pub(super) resolves_with_illegal_targets: bool,
    pub(super) reads_noted_mana_kind: bool,
    pub(super) prior_casts: Option<crate::PriorCasts>,
    pub(super) restores_linked_exile_mana: bool,
    pub(super) event_amount_read: bool,
    /// The amount is the number of damaged players.
    pub(super) counts_damaged_players: bool,
    pub(super) event_successor_read: bool,
    /// The resolution reads the opposite member of a combined block pair.
    pub(super) combined_pair_read: bool,
    pub(super) pair_members_read: bool,
    /// The printed definition a named conjure operation must link.
    pub(super) named_conjure: Vec<String>,
    /// The abilities of the emblem that this ability creates, in printed order.
    pub(crate) emblem: Vec<NodeAbility>,
    /// The event body of the ability, which a created effect of its program
    /// runs after it prevents damage (rule 615.5).
    pub(super) effect_body: Option<Box<NodeBody>>,
    /// The target slot of the creating ability that this event body names.
    pub(super) rider_target: Option<u16>,
    /// Mandatory additional costs of casting this spell.
    pub additional_costs: Vec<crate::AdditionalCostSpec>,
    pub target_count_cost_increase: Option<crate::TargetCountCostIncreaseSpec>,
    /// A numeric bound may only attach to a spell that consumes the
    /// announced value, independently of whether it counts targets.
    pub(crate) reads_announced_x: bool,
    pub(crate) variables: crate::compiler_variable_x::VariableConstraints,
    pub(crate) damage_payment: Option<super::damage_payment::Payment>,
    pub targets: Vec<crate::TargetSpec>,
    pub program: Program,
    /// The resolving event consumes this keyword before the program runs.
    pub resolution_keyword: Option<NodeKeyword>,
    pub keyword_actions: BTreeSet<&'static str>,
    pub tokens: Vec<crate::TokenSpec>,
    /// The contribution programs of the continuous effect the spell
    /// creates.
    pub continuous: Vec<Program>,
    /// The keywords the spell or any of its modes names.
    pub keywords: Vec<crate::GrantedKeyword>,
    pub modes: Option<NodeModes>,
    /// The kinds a mana ability's controller chooses between when it is
    /// activated, in printed order. Empty when the body makes no choice.
    pub mana_kinds: Vec<crate::ManaColor>,
    /// Narrows `mana_kinds` to the colors of the permanents it accepts.
    pub mana_colors_among: Option<crate::TargetSpecPredicate>,
    /// The spending rule that accompanies every unit of this ability.
    pub mana_restriction: Option<crate::ManaSpendRestrictionSpec>,
    /// Mana quantity depends on the first distributed counter payment.
    pub(super) distributed_counter_mana: bool,
    pub(super) damage_death_return: bool,
    pub(super) scheduled_successor_return: bool,
    /// A single permanent chosen by the trigger controller on resolution.
    pub controller_sacrifice: Option<Box<crate::ResolutionSacrificeSpec>>,
    pub(super) sacrifice_subtype_used: bool,
    /// What the engine lets a player choose as the ability resolves,
    /// before its program runs: the cards a library search may find.
    pub object_choice: Option<Box<crate::ResolutionObjectChoiceSpec>>,
    /// A selected library set is bound before the body executes.
    pub preselected_library: bool,
    /// A checked single-object search is resumed by the ordinary choice owner.
    pub single_library_search: bool,
    /// A complete private library search binds its choice during resolution.
    pub instruction_library_search: bool,
    /// The selected library card is revealed before entering a hand.
    pub revealed_hand_library: bool,
    /// The payment the engine asks for before the program runs.
    pub payment: Option<Box<crate::ResolutionPaymentSpec>>,
    /// The preparation commits before a cost is locked. The alternate
    /// branch runs only when the controller does not pay.
    pub(super) resolution_objects: Vec<crate::ResolutionObjectSpec>,
    pub(super) payment_preparation: Option<Box<Program>>,
    pub(super) payment_branches: Option<Box<(Program, Program)>>,
    pub(super) payment_alternate: Option<Program>,
    /// The controller may decline this whole trigger at resolution (rule 603.5).
    pub optional_resolution: bool,
    /// Bind the attached object as an implicit target (303.4, 608.2h).
    pub uses_attached_object: bool,
    pub number_choice: Option<Box<crate::ResolutionNumberChoiceDefinition>>,
    pub(crate) payment_capture: Option<crate::compiler::keyword_procedures::PaymentCapture>,
    /// The observed player has a parameter separate from the controller.
    pub event_player: Option<vizier_rules::Register>,
    pub(super) cast_spell: Option<vizier_rules::Register>,
    /// The spell of a cast trigger, however the body reads it.
    pub(super) event_spell: Option<vizier_rules::Register>,
    pub(super) spell_payment: Option<vizier_rules::Register>,
    pub(crate) times_kicked: Option<vizier_rules::Register>,
    pub(super) turn_start_untapped_lands: Option<vizier_rules::Register>,
    pub(super) source_acquisition_history: bool,
    pub(super) exploit_read: bool,
    pub(super) activated_stack_read: bool,
    /// The body reads the spell or ability of a targeting event.
    pub(super) targeting_stack_read: bool,
    pub(super) observed_permanent: Option<super::event_subject::ObservedPermanent>,
    /// The linked step or reflexive trigger, with its own resolution.
    pub scheduled: Option<Box<super::group::NodePart>>,
    pub(super) continuous_grants: Vec<super::group::NodePart>,
    pub(super) land_return: Option<vizier_rules::Register>,
}

impl NodeBody {
    /// A body that runs `program` and announces nothing.
    pub(super) fn from_program(program: Program) -> Self {
        Self {
            subgame: None,
            notes_paid_mana_kind: false,
            linked_payment: false,
            resolves_with_illegal_targets: false,
            reads_noted_mana_kind: false,
            prior_casts: None,
            restores_linked_exile_mana: false,
            event_amount_read: false,
            counts_damaged_players: false,
            event_successor_read: false,
            combined_pair_read: false,
            pair_members_read: false,
            emblem: Vec::new(),
            effect_body: None,
            rider_target: None,
            additional_costs: Vec::new(),
            target_count_cost_increase: None,
            reads_announced_x: false,
            variables: crate::compiler_variable_x::VariableConstraints::default(),
            damage_payment: None,
            payment: None,
            optional_resolution: false,
            uses_attached_object: false,
            number_choice: None,
            payment_capture: None,
            event_player: None,
            cast_spell: None,
            event_spell: None,
            spell_payment: None,
            times_kicked: None,
            turn_start_untapped_lands: None,
            source_acquisition_history: false,
            exploit_read: false,
            activated_stack_read: false,
            targeting_stack_read: false,
            payment_preparation: None,
            payment_branches: None,
            payment_alternate: None,
            observed_permanent: None,
            scheduled: None,
            continuous_grants: Vec::new(),
            named_conjure: Vec::new(),
            land_return: None,
            targets: Vec::new(),
            resolution_objects: Vec::new(),
            program,
            resolution_keyword: None,
            keyword_actions: BTreeSet::new(),
            tokens: Vec::new(),
            continuous: Vec::new(),
            keywords: Vec::new(),
            modes: None,
            mana_kinds: Vec::new(),
            mana_colors_among: None,
            mana_restriction: None,
            distributed_counter_mana: false,
            damage_death_return: false,
            scheduled_successor_return: false,
            controller_sacrifice: None,
            sacrifice_subtype_used: false,
            object_choice: None,
            preselected_library: false,
            single_library_search: false,
            instruction_library_search: false,
            revealed_hand_library: false,
        }
    }
}

/// Who chooses the modes, and when.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeModeDecision {
    pub on_resolution: bool,
    pub chooser: vizier_content_magic::ModeChooser,
}

/// The modes a spell's controller chooses as it is cast (rule 700.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeModes {
    pub decision: NodeModeDecision,
    pub commander_both: bool,
    /// Each chosen mode targets a different player.
    pub distinct_players: bool,
    pub maximum_condition: Option<Box<crate::ModeCountSpec>>,
    pub unchosen: Option<crate::ModeHistory>,
    pub minimum: u16,
    pub maximum: u16,
    /// The same mode may be chosen more than once (rule 700.2d).
    pub allow_repetition: bool,
    /// Optional mana cost to choose all modes (rule 702.42a).
    pub entwine: Option<crate::ability_spec::EntwineCostSpec>,
    /// Additional payment for each chosen mode after the first.
    pub escalate: Option<crate::ability_spec::EntwineCostSpec>,
    /// Alternate cost that selects the second spell program.
    pub casting_form: Option<CastingForm>,
    /// Additional costs in printed order, one per Spree mode (rule 702.172a).
    pub spree_costs: Vec<crate::ManaCostExpr>,
    /// The weight of each mode under a budget; empty otherwise.
    pub weights: Vec<u16>,
    pub modes: Vec<NodeMode>,
}

/// One announcement may have at most one alternate casting form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CastingForm {
    Overload(crate::ManaCostExpr),
    Cleave(crate::ManaCostExpr),
    Awaken(crate::AwakenSpec),
    /// The two modes are the spell without and with one casting fact.
    Branch(crate::CastingBranchSpec),
}

/// One mode: its own targets and its own resolution program. Resolution
/// performs the chosen modes in printed order (rule 700.2c).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeMode {
    pub(super) land_return: Option<vizier_rules::Register>,
    /// Definitions in this branch's parameter order.
    pub tokens: Vec<crate::TokenSpec>,
    pub object_choice: Option<Box<crate::ResolutionObjectChoiceSpec>>,
    pub targets: Vec<crate::TargetSpec>,
    pub program: Program,
    pub continuous: Vec<Program>,
    /// Whether the program takes the permanent of the trigger's event.
    pub(super) reads_event_object: bool,
    /// The parameter that takes the player of the trigger's event.
    pub(super) event_player: Option<vizier_rules::Register>,
}

/// Rule 309.4. The diagram supplies the trigger and zone. Its instructions
/// use the ordinary resolution owners, with no casting or payment frame.
pub(super) fn lower_room(
    lowering: &mut Lowering,
    room: vizier_content_magic::dungeon::DungeonRoomId,
    ability: &ir::Ability,
) -> Lowered<NodeAbility> {
    let body = if let ir::Ability::DungeonRoom { body, .. } = ability {
        lowering.field("body", |lowering| {
            super::attraction::resolution_only(lowering, body)
        })?
    } else {
        super::attraction::resolution_only(lowering, ability)?
    };
    Ok(NodeAbility::Triggered(Box::new(NodeTriggered {
        trigger: NodeTrigger::single(crate::compiler_dungeon::room_trigger(room), false),
        body,
        condition: None,
        zones: Some(vec![crate::AbilityZone::Command]),
    })))
}

/// Lower one ability frame and the nodes beneath it.
pub fn lower_ability(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodeAbility> {
    // A granted, quoted or token ability does not inherit the affected object
    // of the changes that hold it.
    let outer = std::mem::take(&mut lowering.affected_is_source);
    let lowered = ability_frame(lowering, ability);
    lowering.affected_is_source = outer;
    lowered
}

fn ability_frame(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodeAbility> {
    if let Some(held) = super::held_as_cast::holding(lowering, ability) {
        return held;
    }
    match ability {
        // Labels and reminder text are presentation. The ability beneath them
        // has the meaning.
        ir::Ability::WithPresentation {
            ability, reminder, ..
        } => {
            let mut node =
                lowering.field("ability", |lowering| lower_ability(lowering, ability))?;
            if *reminder {
                super::mechanic_scavenge::mark_grant_reminder(&mut node);
            }
            Ok(node)
        }
        ir::Ability::Gift { .. } => super::gift::lower(lowering, ability),
        ir::Ability::Backup { amount, abilities } => {
            super::backup::lower(lowering, ability, *amount, abilities)
        }
        ir::Ability::Spree { modes } => {
            spree::lower(lowering, ability, spree::Choice::Spree, modes)
        }
        ir::Ability::OpeningHand { announcement, body } => {
            super::opening_hand::lower(lowering, announcement, body)
        }
        ir::Ability::Spell { announcement, body } => {
            if let Some(grant) = super::rampage::temporary(lowering, announcement, body) {
                return grant;
            }
            if let Some(held) = super::held_as_cast::modes(lowering, ability, announcement, body) {
                return held;
            }
            let spell = lower_spell(lowering, Frame::Spell, announcement, body)?;
            if spell
                .modes
                .as_ref()
                .is_some_and(|modes| modes.escalate.is_some())
            {
                use super::group::{GroupKind, NodeGroup, NodePart};
                Ok(NodeAbility::Group(Box::new(NodeGroup {
                    kind: GroupKind::Mechanic,
                    keyword: "Escalate",
                    listed: false,
                    declaration: None,
                    parts: vec![NodePart::new(
                        NodeAbility::Spell(spell),
                        "modal.escalate",
                        "modal.escalate",
                    )],
                    catalog: None,
                })))
            } else {
                Ok(NodeAbility::Spell(spell))
            }
        }
        ir::Ability::Activated { .. } => super::cost_alternatives::activated(lowering, ability),
        ir::Ability::Triggered { .. } if super::cast_facts::entry_branches(ability).is_some() => {
            let branches = super::cast_facts::entry_branches(ability);
            let parts = branches
                .iter()
                .flatten()
                .map(|branch| {
                    let node = lower_triggered(lowering, branch, false)?;
                    Ok(super::group::part(node, super::group::PartRole::Printed))
                })
                .collect::<Lowered<Vec<_>>>()?;
            Ok(super::group::printed_parts(parts))
        }
        ir::Ability::Triggered { .. } => {
            let first = super::command_card::first_upkeep(lowering, ability);
            let ability = first.as_ref().unwrap_or(ability);
            lowering.or_by_role(|lowering, by_role| {
                captures::with_spell_measure(lowering, |lowering| {
                    lower_triggered(lowering, ability, by_role)
                })
            })
        }
        ir::Ability::Static { .. } => match super::crew_price::activation(ability) {
            Some(crew) => super::cost_alternatives::activated(lowering, &crew),
            None => match super::permission_types::shares(ability) {
                Some(shares) => lower_shares(lowering, &shares),
                None => lower_static(lowering, ability),
            },
        },
        ir::Ability::PayToIgnore {
            subjects,
            rules,
            payer,
            cost,
            until,
        } => static_ability::pay_to_ignore(lowering, subjects, rules, payer.as_ref(), cost, until)
            .map(NodeAbility::Static),
        ir::Ability::Replacement { .. } => replacement::lower_replacement(lowering, ability),
        ir::Ability::Enchant { hosts } => lowering
            .field("hosts", |lowering| lower_enchant(lowering, hosts))
            .map(NodeAbility::Enchant),
        ir::Ability::Keyword(printed) => {
            lowering.field("Keyword", |lowering| keyword::declared(lowering, printed))
        }
        ir::Ability::Mechanic {
            mechanic,
            cost,
            amount,
            filter,
        } => {
            let parameters = mechanic::Parameters {
                cost: cost.as_ref(),
                amount: amount.as_ref(),
                filter: filter.as_ref(),
            };
            if matches!(mechanic, ir::Mechanic::Rampage) {
                return super::rampage::lower(lowering, ability, parameters);
            }
            if let Some(lowered) = mechanic_trigger::lower(lowering, ability, *mechanic, parameters)
            {
                return lowered;
            }
            mechanic::declared(lowering, ability, *mechanic, parameters)
        }
        ir::Ability::Scoped {
            zones,
            condition,
            ability: inner,
        } => scoped::lower_scoped(lowering, ability, zones, condition.as_ref(), inner),
        ir::Ability::Conditional {
            condition,
            then,
            otherwise,
        } => scoped::lower_conditional(lowering, ability, condition, then, otherwise),
        ir::Ability::Casting(rule) => casting::lower(lowering, ability, rule),
        ir::Ability::Prototype {
            mana,
            power,
            toughness,
        } => {
            if !lowering.source_creature || mana.is_empty() || *power < 0 || *toughness < 0 {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Slot("prototype characteristics"),
                ));
            }
            lowering.each("mana", mana, super::mechanic_cast::mana_symbol)?;
            Ok(NodeAbility::Prototype)
        }
        ir::Ability::Companion(condition) => super::companion::lower(lowering, condition),
        ir::Ability::Craft {
            materials,
            count,
            cost,
        } => super::craft::lower(lowering, materials, count.as_ref(), cost),
        ir::Ability::DeckRule(rule) => super::deck_rule::lower(lowering, rule),
        ir::Ability::CommanderDeckRule(rule) => {
            super::deck_rule::commander(lowering, ability, rule)
        }
        ir::Ability::CostBranch {
            keyword,
            cost,
            paid,
            unpaid,
        } => match keyword.as_str() {
            "Madness" => super::gift::madness_branch(lowering, ability, cost, paid, unpaid),
            "Teamwork" => super::gift::teamwork(lowering, ability, cost, paid, unpaid),
            // A cost that stands alone in one arm may follow other effects
            // in the other. Retry the complete choice if the joined program
            // cannot resume a standalone payment (rules 118.12 and 608.2c).
            "Kicker" => lowering.or_pay_in_program(|lowering| {
                super::kicker::lower(lowering, ability, cost, paid, unpaid)
            }),
            "Bargain" => super::bargain::lower(lowering, ability, cost, paid, unpaid),
            "Entwine" => super::entwine::lower(lowering, ability, keyword, cost, paid, unpaid),
            "Awaken" | "Cleave" | "Overload" => {
                super::alternative::lower(lowering, ability, keyword, cost, paid, unpaid)
            }
            "AdditionalCost" => super::optional_cost::lower(lowering, ability, cost, paid, unpaid),
            _ => Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("optional additional cost paid for this spell"),
            )),
        },
        ir::Ability::CounterStages {
            counter,
            level_up,
            stages,
        } => super::leveler::lower(lowering, ability, counter, level_up.as_ref(), stages),
        ir::Ability::Mystery {
            condition,
            abilities,
        } => super::case::lower(lowering, ability, condition, abilities),
        ir::Ability::Class { levels } => super::class::lower(lowering, ability, levels),
        ir::Ability::Saga { chapters } => super::saga::lower(lowering, ability, chapters),
        ir::Ability::CantEnter { cards, from } => {
            cant_enter(lowering, ability, cards, from.as_ref())
        }
        ir::Ability::TriggerRule { .. } => trigger_rule::lower(lowering, ability),
        ir::Ability::FlashIf(condition) => casting::flash_if(lowering, ability, condition),
        ir::Ability::CostOptions { keyword, options } => {
            super::cost_options::lower(lowering, ability, keyword, options)
        }
        ir::Ability::Named(..) | ir::Ability::Primitive { .. } => {
            gap(lowering, ability, "rule that the grammar has not reduced")
        }
        ir::Ability::Visit { body, prize } => {
            super::attraction::visit(lowering, ability, body, prize.as_deref())
        }
        ir::Ability::DungeonRoom { .. } => {
            gap(lowering, ability, "dungeon room outside its dungeon")
        }
        ir::Ability::DraftRule(..) => gap(lowering, ability, "draft rule"),
        ir::Ability::Offering(filter) => lowering.field("Offering", |lowering| {
            super::offering::lower(lowering, filter)
        }),
        ir::Ability::ProtectionExcept { .. } => {
            gap(lowering, ability, "protection that keeps attachments")
        }
        ir::Ability::DamageCantBePrevented {
            sources,
            combat_only,
        } => super::static_ability::unpreventable::lower(
            lowering,
            ability,
            sources.as_ref(),
            *combat_only,
            lowering.host_type(),
        ),
        ir::Ability::AttackCap { defender, amount } => {
            super::attack_cap::lower(lowering, ability, defender, amount)
        }
        ir::Ability::AsEvent { .. } => super::turned_face_up::lower(lowering, ability),
        ir::Ability::BeforeGame { .. } => gap(lowering, ability, "action before the game"),
        ir::Ability::Modified {
            ability: keyword,
            modifier,
        } => super::mechanic_cast::modified(lowering, ability, keyword, modifier),
        ir::Ability::Tiered { modes } => {
            spree::lower(lowering, ability, spree::Choice::Tiered, modes)
        }
        ir::Ability::CountsAsNamed { name, for_spells } => {
            counted_name::lower(lowering, ability, name, for_spells)
        }
        ir::Ability::WhileOnTopOfLibrary(..) => {
            gap(lowering, ability, "ability on top of a library")
        }
        ir::Ability::KickedHas { .. } => {
            gap(lowering, ability, "ability that a kicked spell gains")
        }
        ir::Ability::StartingHandSize(..)
        | ir::Ability::StartingLife(..)
        | ir::Ability::StartingPlayerChooser(..) => {
            gap(lowering, ability, "value of the game setup")
        }
        ir::Ability::VillainousChoiceTwice(..) => {
            gap(lowering, ability, "villainous choice made twice")
        }
        ir::Ability::ExilesSearchedCards { .. } => gap(
            lowering,
            ability,
            "searched cards exiled for another player",
        ),
        ir::Ability::Unique(..) => gap(lowering, ability, "rule that one or two cards print"),
        ir::Ability::Triggers(..) => gap(
            lowering,
            ability,
            "one ability with an event and effect for each",
        ),
        ir::Ability::LimitedReplacement { .. } => {
            gap(lowering, ability, "use limit on a replacement")
        }
        ir::Ability::DeckOnlyCards { .. } => {
            gap(lowering, ability, "deck restriction with a card list")
        }
        ir::Ability::LandPlayCost { .. } => gap(lowering, ability, "cost of playing a land"),
    }
}

/// "Lands can't enter the battlefield", and "creature cards in graveyards
/// can't enter the battlefield".
fn cant_enter(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cards: &ir::ObjectFilter,
    from: Option<&ir::ZoneScope>,
) -> Lowered<NodeAbility> {
    let land = matches!(
        cards,
        ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land)
    );
    if !land || from.is_some() {
        let Some(zones) = entry_zones(from) else {
            return gap(
                lowering,
                ability,
                "entry prohibition for these cards and zones",
            );
        };
        let program = lowering.field("CantEnter", |lowering| {
            super::rule_change::entry_program(
                lowering,
                cards,
                cards,
                vizier_rules::ProhibitedAct::EnterBattlefieldFrom(zones),
            )
        })?;
        return Ok(super::library_access::restriction(program));
    }
    Ok(super::library_access::restriction(
        crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            vizier_rules::RestrictionKind::LandsCantEnterBattlefield,
        ),
    ))
}

/// The zones of every player that an entry rule names.
fn entry_zones(from: Option<&ir::ZoneScope>) -> Option<u8> {
    use vizier_rules::ProhibitedAct;
    let zone = match from {
        None => return Some(ProhibitedAct::FROM_ANY_ZONE),
        Some(
            ir::ZoneScope::Players {
                zone,
                players: ir::PlayerSet::All,
            }
            | ir::ZoneScope::Shared(zone),
        ) => zone,
        Some(ir::ZoneScope::Players { .. }) => return None,
    };
    match zone {
        ir::EventZone::Graveyard => Some(ProhibitedAct::FROM_GRAVEYARD),
        ir::EventZone::Library => Some(ProhibitedAct::FROM_LIBRARY),
        ir::EventZone::Exile => Some(ProhibitedAct::FROM_EXILE),
        ir::EventZone::Hand => Some(ProhibitedAct::FROM_HAND),
        ir::EventZone::Battlefield
        | ir::EventZone::Stack
        | ir::EventZone::Command
        | ir::EventZone::Ante
        | ir::EventZone::Outside
        | ir::EventZone::PlanarDeck => None,
    }
}

/// The refusal of an ability kind that has no engine part.
fn gap(lowering: &mut Lowering, ability: &ir::Ability, name: &'static str) -> Lowered<NodeAbility> {
    Err(lowering.refuse(TYPE, ability, NodeCapability::Engine(name)))
}

#[cfg(test)]
mod land_prohibition_tests;

/// The shares of one printed permission, which keep its text.
fn lower_shares(lowering: &mut Lowering, shares: &[ir::Ability]) -> Lowered<NodeAbility> {
    let parts = shares
        .iter()
        .map(|share| {
            let node = lower_static(lowering, share)?;
            Ok(super::group::part(node, super::group::PartRole::Printed))
        })
        .collect::<Lowered<Vec<_>>>()?;
    Ok(super::group::printed_parts(parts))
}

fn lower_static(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodeAbility> {
    if let Some((announcement, program)) = exert_on_attack(ability) {
        return exert_trigger(lowering, announcement, program);
    }
    if let Some(keyword) = keyword::characteristic(ability) {
        return Ok(NodeAbility::Keyword(keyword));
    }
    if let Some(node) = super::domain_landwalk::lower(lowering, ability) {
        return node;
    }
    let host = lowering.host_type();
    static_ability::lower_static(lowering, ability, host)
}

/// Whether the capture of the event's card can replace the observed object:
/// only a condition that reads neither allows it.
fn condition_keeps_capture(
    trigger: &Lowered<NodeTrigger>,
    condition: Option<&vizier_rules::Program>,
) -> bool {
    condition.is_none_or(|condition| {
        trigger
            .as_ref()
            .is_ok_and(|trigger| super::event_successor::keeps_capture(trigger, condition))
    })
}

/// The trigger of an event that its condition or its use limit completes.
fn joined_event(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    intervening_if: Option<&ir::Condition>,
    limits: &ir::TriggerLimits,
) -> Option<NodeTrigger> {
    if let Some(trigger) = trigger::departed_subject(lowering, event, intervening_if) {
        return Some(trigger);
    }
    if let Some(event) = super::event_activated::excluding_mana(event, intervening_if)
        && let Some(trigger) = lowering.trial(|lowering| trigger::lower_event(lowering, &event))
    {
        return Some(trigger);
    }
    // A use limit of one makes a group of discards the same as one discard.
    if limits.per_turn != Some(1) || limits.total.is_some() || intervening_if.is_some() {
        return None;
    }
    trigger::once_each_turn_group(lowering, event)
}

/// Whether the event moves an object from a zone that holds only cards.
fn moves_a_card(event: &ir::EventSpec) -> bool {
    if let ir::EventSpec::Player {
        event: ir::PlayerEvent::PlaysCardFromExile,
        ..
    } = event
    {
        return true;
    }
    matches!(
        event,
        ir::EventSpec::ZoneChange {
            from: Some(
                ir::EventZone::Hand
                    | ir::EventZone::Library
                    | ir::EventZone::Graveyard
                    | ir::EventZone::Exile
            ),
            ..
        }
    )
}

fn deals_card_damage(event: &ir::EventSpec) -> bool {
    if let ir::EventSpec::Damage(damage) = event {
        super::zone_groups::admits_only_cards(&damage.sources)
    } else {
        false
    }
}

/// Lower the body of a trigger with the facts that its event gives: whether it
/// is an attack, moves a card, or has only cards as the sources of its damage.
fn lower_event_body(
    lowering: &mut Lowering,
    frame: Frame,
    event: &ir::EventSpec,
    trigger: Option<&NodeTrigger>,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Lowered<NodeBody> {
    let attacks = trigger.is_some_and(|trigger| {
        std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .all(|spec| spec.event == crate::TriggerEventKind::AttackersDeclared)
    });
    let outer_attack = std::mem::replace(&mut lowering.attack_trigger, attacks);
    let outer_cards = std::mem::replace(&mut lowering.card_event, moves_a_card(event));
    let damage = deals_card_damage(event);
    let outer_damage = std::mem::replace(&mut lowering.card_damage_sources, damage);
    let body = lower_spell(lowering, frame, announcement, body);
    lowering.card_damage_sources = outer_damage;
    lowering.attack_trigger = outer_attack;
    lowering.card_event = outer_cards;
    body
}

/// Lower a triggered ability and keep its exception to rule 608.2b, which
/// only a stacked triggered ability can have.
fn lower_triggered(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    by_role: bool,
) -> Lowered<NodeAbility> {
    let mut node = lower_trigger_frame(lowering, ability, by_role)?;
    if let ir::Ability::Triggered {
        resolution_exception: Some(exception @ ir::ResolutionException::ResolveWithIllegalTargets),
        ..
    } = ability
    {
        let NodeAbility::Triggered(triggered) = &mut node else {
            return Err(lowering.refuse(
                "ResolutionException",
                exception,
                NodeCapability::Engine("trigger that resolves although its targets are illegal"),
            ));
        };
        triggered.body.resolves_with_illegal_targets = true;
    }
    Ok(node)
}

fn lower_trigger_frame(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    by_role: bool,
) -> Lowered<NodeAbility> {
    let ir::Ability::Triggered {
        event,
        intervening_if,
        limits,
        announcement,
        body,
        resolution_exception: _,
    } = ability
    else {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Lowering));
    };

    let (event, cause) = super::event_cause::split(event);
    let (event, intervening_if) =
        super::event_condition::of_departed_source(event, intervening_if.as_ref());
    super::event_attack::mark_other_player(lowering, event, intervening_if, body);
    let joined = joined_event(lowering, event, intervening_if, limits);
    let observed_condition = joined.is_some();
    let mut trigger = match joined {
        Some(trigger) => Ok(trigger),
        None => super::held_dealer::lower_event(lowering, event, body),
    };
    // The frame binds an event's inputs alike with or without its condition.
    let held = super::event_condition::detach(trigger.as_mut().ok());
    let unconditional = intervening_if.is_none() && held.is_none();
    let limited = limits.total.is_some() || limits.per_turn.is_some();
    if held.is_none()
        && let Some(grant) = grouped_trigger(lowering, &trigger, ability)
    {
        return grant;
    }
    let arrival = super::arrival::attached_return(
        lowering,
        trigger.as_ref().ok(),
        intervening_if,
        announcement,
        body,
    );
    let condition = intervening_if
        .filter(|_| arrival.is_none() && !observed_condition)
        .map_or(Ok(None), |condition| {
            lowering.field("intervening_if", |lowering| {
                trigger::intervening(lowering, condition, trigger.as_mut().ok())
            })
        });
    let unlimited = lowering.field("limits", |lowering| {
        trigger::limit(lowering, limits, trigger.as_mut().ok())
    });
    if let Some(cause) = cause {
        lowering.field("event", |lowering| {
            super::event_cause::attach(lowering, event, trigger.as_mut().ok(), cause)
        })?;
    }
    let modes = trigger::check_modes(lowering, trigger.as_ref().ok(), announcement);
    if unconditional
        && !limited
        && let Ok(cast) = &trigger
        && cast.source_cast()
        && let Some(grant) = super::cast_grant::lower(lowering, cast, announcement, body)
    {
        return grant;
    }
    // The X of "becomes monstrous" is the number that the event keeps.
    let named = super::monstrosity_x::as_event_amount(trigger.as_ref().ok(), announcement, body);
    let (announcement, body) = named
        .as_ref()
        .map_or((announcement, body), |(announcement, body)| {
            (announcement, body)
        });
    super::emblem::detach_source(lowering.origin, &mut trigger);
    // The capture of the event's card replaces the observed object, so
    // only a condition that reads neither can keep it.
    let card_readable = held.is_none()
        && condition_keeps_capture(&trigger, condition.as_ref().ok().and_then(Option::as_ref));
    // An event condition leaves the amount of some events for the body
    // (rule 603.2).
    let tested_at_event = intervening_if.is_none()
        && held
            .as_ref()
            .is_some_and(super::event_condition::reads_no_value);
    let mut frame = frame_by_role(
        lowering.host,
        trigger.as_mut().ok(),
        TriggerFrameOptions {
            unconditional,
            tested_at_event,
            card_readable,
        },
        announcement,
        body,
        by_role,
    );
    if intervening_if.is_none()
        && held.is_some()
        && let Ok(observed) = &trigger
        && let Frame::Triggered { damage_amount, .. } = &mut frame
    {
        captures::amount_beside_condition(observed, tested_at_event, announcement, damage_amount);
    }
    let group = trigger.as_ref().ok().and_then(super::event_members::kept);
    let outer_group = std::mem::replace(&mut lowering.event_group, group);
    let outer_read = std::mem::take(&mut lowering.event_members_read);
    let body = if let Ok(observed) = &trigger
        && let Some(scheduled) = super::delayed::source_combat(observed, announcement, body)
    {
        Ok(scheduled)
    } else if let Ok(cast) = &mut trigger
        && cast.source_cast()
        && unconditional
        && announcement.targets.is_empty()
        && announcement.modes.is_none()
        && let Some(counter) =
            super::object_payments::counter_unless_sacrificed(lowering, cast, body)
    {
        counter
    } else if let Ok(combat) = &mut trigger
        && unconditional
        && super::event_combat_cost::applies(combat, body)
    {
        super::event_combat_cost::lower(lowering, combat, announcement, body)
    } else if let Ok(subject) = &mut trigger
        && unconditional
        && !limited
        && announcement.targets.is_empty()
        && announcement.modes.is_none()
        && let Some(effect) = super::attachment::reincarnation_trigger(lowering, subject, body)
    {
        Ok(effect)
    } else if let Ok(subject) = &mut trigger
        && unconditional
        && announcement.targets.is_empty()
        && announcement.modes.is_none()
        && let Some(effect) = super::event_becomes_target::optional_airbend(subject, body)
            .or_else(|| super::attachment::trigger_body(lowering, subject, body))
    {
        Ok(effect)
    } else if let Some(transfer) = arrival {
        Ok(transfer)
    } else if let Ok(entry) = &mut trigger
        && matches!(
            frame,
            Frame::Triggered {
                source_entry: true,
                ..
            }
        )
        && let Some(captured) = entry::capture(lowering, entry, ability)
    {
        Ok(captured)
    } else if let Ok(attack) = &mut trigger
        && attack.spec
            == trigger::spec(
                crate::TriggerEventKind::AttackersDeclared,
                crate::TriggerSubject::Source,
            )
        && attack.alternatives.is_empty()
        && attack.captures.is_none()
        && unconditional
        && !limited
        && announcement.targets.is_empty()
        && announcement.modes.is_none()
        && super::craft_vocabulary::after_sacrifices(body)
    {
        // The second choice belongs to the attacking source's
        // controller. Retain that player across the sacrifices.
        attack.spec.controller_scope = crate::TriggerControllerScope::SourceController;
        Ok(NodeBody::from_program(
            vizier_content_magic::crafted_attacker_program::program(),
        ))
    } else if unconditional
        && let Some(payment) = counter_stages::lower(lowering, frame, announcement, body)
    {
        payment
    } else {
        lower_event_body(
            lowering,
            frame,
            event,
            trigger.as_ref().ok(),
            announcement,
            body,
        )
    };
    lowering.event_group = outer_group;
    let reads_members = std::mem::replace(&mut lowering.event_members_read, outer_read);
    let (mut trigger, condition, (), (), mut body) =
        (trigger?, condition?, unlimited?, modes?, body?);
    modal_trigger::bind(lowering, ability, frame, &trigger, &mut body)?;
    mana_frame::check_mana_trigger(lowering, ability, &trigger, &body)?;
    // A condition of the event constrains the bindings as an "if" does.
    let conditional = condition.is_some() || held.is_some();
    staged::check_parity_condition(lowering, ability, &trigger, conditional)?;
    staged::trigger_inputs(
        lowering,
        ability,
        &mut trigger,
        &body,
        conditional || limited,
        tested_at_event && !limited,
    )?;
    // An attack group keeps its player for a body that reads it, and also
    // for a condition that names it (rule 603.4).
    let named = condition
        .as_ref()
        .filter(|program| {
            vizier_content_magic::event_parameter(program, vizier_content_magic::EventRole::Player)
                .is_some()
                && event_frame::attack_group(&trigger)
        })
        .and_then(|_| trigger.captures.clone());
    captures::trigger_inputs(
        lowering,
        ability,
        frame,
        &mut trigger,
        &mut body,
        conditional,
    )?;
    if named.is_some() {
        trigger.captures = named;
    }
    let test = condition.as_ref();
    captures::condition_payment(lowering, ability, &mut trigger, &mut body, test)?;
    captures::check_damage_watch_condition(lowering, ability, &trigger, test)?;
    frame.finish_trigger(lowering, ability, &mut body.program)?;
    captures::entry_damage(lowering, ability, &mut trigger, &body, conditional)?;
    frame.finish_modes(lowering, ability, body.modes.as_mut())?;
    captures::bind_sacrifice(lowering, ability, &mut trigger, &mut body, conditional)?;
    captures::check_grantor(lowering, ability, &trigger, &body)?;
    staged::finish_trigger(lowering, ability, &mut trigger, &mut body)?;
    trigger_player::bind_you(lowering, &trigger, &mut body)?;
    if reads_members {
        let guarded = conditional && !super::event_members::guards_the_event_alone(ability);
        super::event_members::keep(lowering, ability, &mut trigger, &body, guarded, limited)?;
    }
    let announced = !announcement.targets.is_empty();
    super::group_trigger::check(lowering, ability, &trigger, announced, &body)?;
    super::event_condition::restore(lowering, ability, &mut trigger, held)?;
    event_roles::check_event(lowering, ability, &trigger, &body, test, limited)?;
    Ok(NodeAbility::Triggered(Box::new(NodeTriggered {
        zones: super::scoped::unstated_zones(lowering, &trigger),
        condition,
        trigger,
        body,
    })))
}

fn moves_library_cost(activation: &NodeActivation) -> bool {
    activation.additional_costs.iter().any(|cost| {
        matches!(
            cost,
            crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::MoveLibraryTop { .. }
            )
        )
    })
}

/// Rule 605.1a: a loyalty ability, and an ability that moves a card from or
/// to a library, use the stack.
fn uses_stack(activation: Option<&NodeActivation>, body: &ir::Program) -> bool {
    // An ability that can add no mana is no mana ability, so it uses the
    // stack and its player can be asked while it resolves (rule 605.1a). A
    // change to the mana that lands produce stays on the mana path.
    activation.is_some_and(|activation| {
        activation.loyalty_cost.is_some()
            || moves_library_cost(activation)
            || !super::exile_record::handles_mana(body)
    }) || super::mana::moves_library_card(body)
}

/// The cost part whose removed counters or revealed cards the announced X
/// counts (rule 601.2b).
fn counter_x_part(activation: &NodeActivation, cost: &ir::Cost) -> Option<u32> {
    activation.additional_costs.iter().find(|part| {
        matches!(
            part,
            crate::AdditionalCostSpec::RemoveSourceCounters {
                count: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
                ..
            }
        ) || super::counted_cost::reveals_announced(part)
    })?;
    let part = cost.parts.iter().position(|part| {
        matches!(part, ir::CostPart::RemoveCounters { removals }
            if super::cost::announced_removal(removals).is_some())
            || matches!(
                part,
                ir::CostPart::Reveal {
                    count: ir::Count::Exactly(ir::Expr::AnnouncedX),
                    ..
                }
            )
    })?;
    u32::try_from(part).ok()
}

/// Whether the activation cost lets its player announce X (rule 107.3a).
fn announces_x(cost: &NodeActivation) -> bool {
    if cost.loyalty_cost == Some(vizier_content_magic::LoyaltyCost::RemoveChosenX) {
        return true;
    }
    cost.additional_costs.iter().any(|part| {
        matches!(
            part,
            crate::AdditionalCostSpec::RemoveSourceCounters {
                count: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
                ..
            }
        )
    }) || cost.variable_mana_cost_counter.is_none()
        && cost
            .mana_cost
            .as_ref()
            .is_some_and(|mana| mana.symbols.contains(&crate::ManaSymbol::Variable))
        || cost
            .additional_costs
            .iter()
            .any(super::counted_cost::reads_x)
        || cost
            .additional_costs
            .iter()
            .any(super::cost_mana_value::reads_x)
}

pub(super) fn lower_activated(
    lowering: &mut Lowering,
    ability: &ir::Ability,
) -> Lowered<NodeAbility> {
    let announced = super::revealed_mana::announced(ability);
    let ability = announced.as_ref().unwrap_or(ability);
    let ir::Ability::Activated {
        origin,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        unreachable!()
    };
    // Variable removal and its mana consumer share a single immediate
    // payment. A different body must still validate the entire cost.
    if matches!(origin, ir::ActivationOrigin::Ordinary)
        && announcement.modes.is_none()
        && announcement.targets.is_empty()
        && let Some((counter, component)) = super::cost::variable_removal(cost)
        && let Some((color, base)) = super::mana::counter_units(body, component)
    {
        let prefix = ir::Cost {
            parts: vec![ir::CostPart::TapSymbol],
        };
        return Ok(NodeAbility::Activated(NodeActivated {
            activation: activation::lower_activation(lowering, origin, &prefix, limits)?,
            body: super::mana::counter_mana(lowering, counter, color, base)?,
            mana_ability: true,
            keyword: None,
            equip: false,
        }));
    }
    if matches!(origin, ir::ActivationOrigin::Ordinary)
        && let Some((resolution, granted)) = super::spell_union::grant(announcement, body)
    {
        use super::group::{self, PartRole};
        let activation = activation::lower_activation(lowering, origin, cost, limits)?;
        let NodeAbility::Group(mut group) = lowering.field("body", |lowering| match granted {
            super::spell_union::Granted::Ability(ability) => lower_ability(lowering, ability),
            super::spell_union::Granted::Keyword(kw) => keyword::declared(lowering, kw),
        })?
        else {
            return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("granted ability")));
        };
        let [companion] = group.parts.as_mut_slice() else {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Slot("one granted ability"),
            ));
        };
        companion.role = PartRole::Internal;
        group.listed = false;
        let printed = NodeAbility::Activated(NodeActivated {
            activation,
            body: resolution,
            mana_ability: false,
            keyword: None,
            equip: false,
        });
        group.parts.insert(
            0,
            group::part(
                printed,
                PartRole::TargetGrant {
                    only_if_absent: false,
                },
            ),
        );
        return Ok(NodeAbility::Group(group));
    }
    if let Some(animation) = super::land_animation::lower(lowering, ability) {
        return animation;
    }
    let target_limits = super::stack_target::player_change_limits(origin, cost, limits, body);
    let target_defines_x = target_limits.is_some();
    let limits = target_limits.as_ref().unwrap_or(limits);
    let activation = activation::with_variable_mana(lowering, origin, cost, limits, true);
    if matches!(origin, ir::ActivationOrigin::Ordinary)
        && let Ok(cost) = &activation
        && let Some(node) = super::delayed_activation::lower(cost, announcement, body)
    {
        return Ok(node);
    }
    lowering.counted_part = super::counted_cost::CountedPart::activation(cost);
    lowering.random_discard_cost = cost
        .parts
        .iter()
        .any(|part| matches!(part, ir::CostPart::Discard { random: true, .. }));
    lowering.unattaches_grantor = cost
        .parts
        .iter()
        .any(|part| matches!(part, ir::CostPart::Unattach(ir::ObjectRef::GrantingObject)));
    let frame = Frame::Activated {
        variable_x: activation.as_ref().is_ok_and(announces_x),
        cost_object: activation
            .as_ref()
            .is_ok_and(NodeActivation::may_choose_cost_object),
        payment_input: activation
            .as_ref()
            .ok()
            .and_then(|activation| super::payment_input::PaidObject::activated(activation, cost)),
        source_stays: activation
            .as_ref()
            .is_ok_and(NodeActivation::leaves_source_in_place),
    };
    let body = &*depletion::before_cost(cost, body);
    let outer_stack = lowering.stack_activation;
    lowering.stack_activation = uses_stack(activation.as_ref().ok(), body);
    let outer_x_part = std::mem::replace(
        &mut lowering.counter_x_part,
        activation
            .as_ref()
            .ok()
            .and_then(|activation| counter_x_part(activation, cost)),
    );
    let body = if target_defines_x {
        super::stack_target::player_change(lowering, announcement)
    } else {
        lower_spell(lowering, frame, announcement, body)
    };
    lowering.stack_activation = outer_stack;
    lowering.counter_x_part = outer_x_part;
    let (mut activation, mut body) = (activation?, body?);
    staged::spent_x_cost(lowering, ability, &body, &activation, origin)?;
    staged::target_mana_cost(lowering, ability, &body, &activation)?;
    if action_kinds(&body.program).contains(&ActionKind::DealSacrificedPowerDamageAndExile)
        && !matches!(body.targets.as_slice(), [target] if target.minimum == 1 && target.maximum == 1 && target.distinct && target.predicate == crate::TargetSpecPredicate::Any)
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("sacrifice power damage target"),
        ));
    }
    let counter_mana = staged::counter_payment(lowering, ability, cost, &mut activation, &body)?;
    let nonzero_x = matches!(
        limits.modifiers.as_slice(),
        [ir::Change::ActivationRule(ir::ActivationRule::XNotZero)]
    );
    activation.x_not_zero = check_activation_x(lowering, ability, frame, &body, nonzero_x)?;
    staged::check(lowering, ability, &activation, &body)?;
    library::after_object_costs(lowering, ability, &activation, &body)?;
    if matches!(origin, ir::ActivationOrigin::Equip) {
        attachment::equip(lowering, ability, &mut body)?;
    }
    // Rule 605.1a excludes loyalty abilities, and abilities whose cost moves
    // a library card, from mana abilities.
    let mut mana_program =
        if counter_mana || activation.loyalty_cost.is_some() || moves_library_cost(&activation) {
            None
        } else {
            mana_program_kind(lowering, ability, &activation, &body)?
        };
    if mana_program.is_some() {
        staged::announced_mana_counters(
            lowering,
            ability,
            &mut activation,
            &mut body,
            &mut mana_program,
        )?;
    }
    // This deployed program reads the source after payment. Its supported
    // activation is a tap alone, so payment cannot move or replace that source.
    if body.program == vizier_content_magic::craft::colors_mana() {
        let mut expected = super::activation::empty();
        expected.taps_source = true;
        if activation != expected || !body.targets.is_empty() || body.modes.is_some() {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Slot("craft colors mana activation"),
            ));
        }
    }
    let mana_ability = mana_program.is_some();
    mana_frame::admit(
        lowering,
        ability,
        mana_ability,
        counter_mana,
        &activation,
        &mut body,
    )?;
    if let Some(kind) = mana_program {
        body.program.kind = kind;
    }
    let keyword = if matches!(origin, ir::ActivationOrigin::Crew) {
        // Crew makes its source an artifact creature as it resolves
        // (rule 702.122a), and announces no target.
        if !body.targets.is_empty() || body.modes.is_some() || body.continuous.len() != 1 {
            return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("crew body")));
        }
        Some("Crew")
    } else {
        None
    };
    Ok(NodeAbility::Activated(NodeActivated {
        activation,
        body,
        mana_ability,
        keyword,
        equip: matches!(origin, ir::ActivationOrigin::Equip),
    }))
}

/// The body of a spell, for an owner that writes its program itself.
pub(super) fn lower_plain_spell(
    lowering: &mut Lowering,
    announcement: &ir::Announcement,
    program: &ir::Program,
) -> Lowered<NodeBody> {
    lower_spell(lowering, Frame::Spell, announcement, program)
}

/// The frame supplies the controller and the announced targets, and an
/// activated frame its source.
fn lower_spell(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    program: &ir::Program,
) -> Lowered<NodeBody> {
    let entry = matches!(
        frame,
        Frame::Triggered {
            source_entry: true,
            ..
        }
    );
    if (frame == Frame::Spell || entry)
        && let Some(body) = super::power_damage::lower(announcement, program, entry)
    {
        return Ok(body);
    }
    if frame == Frame::Spell
        && announcement.modes.is_none()
        && let Some(body) = super::land_mana::lower(announcement, program)
    {
        return Ok(body);
    }
    if frame == Frame::Spell
        && announcement.modes.is_none()
        && let Some(body) = super::spell_union::either_word(announcement, program)
    {
        return Ok(body);
    }
    if let Some(by_color) = super::color_modes::expand(program) {
        return lower_spell(lowering, frame, announcement, &by_color);
    }
    // Rule 608.2d. A resolution choice shares its announced targets.
    // Only a complete instruction can own the continuation.
    if announcement.modes.is_none()
        && matches!(frame, Frame::Spell | Frame::Activated { .. })
        && let [
            instruction @ ir::Instruction::ChooseOne {
                decider: ir::PlayerRef::AbilityController,
                options,
                offered: None,
            },
        ] = program.instructions.as_slice()
        && options.len() >= 2
        && let Some(body) = resolution_modes(lowering, frame, announcement, instruction, options)?
    {
        return Ok(body);
    }
    if let Some(joined) = two_kinds::lower_union(lowering, frame, announcement, program) {
        return joined;
    }
    if let Some(joined) = shared_limit::lower(lowering, frame, announcement, program) {
        return joined;
    }
    match &announcement.modes {
        None => lower_frame(lowering, frame, false, false, announcement, program),
        Some(selection) if selection.rules.surcharge.is_some() => {
            let (mut body, cost) =
                mode_cost::lower(lowering, frame, announcement, selection, program)?;
            body.modes.as_mut().expect("modal body").escalate = Some(cost);
            Ok(body)
        }
        Some(selection) => {
            if frame == Frame::Spell
                && let Some(union) = super::spell_union::lower(announcement, selection, program)
            {
                return Ok(union);
            }
            if let Some(joined) =
                two_kinds::lower(lowering, frame, announcement, selection, program)
            {
                return joined;
            }
            lower_modal(lowering, frame, announcement, selection, program)
        }
    }
}

#[path = "payment_reflexive.rs"]
pub(super) mod payment_reflexive;

/// An Aura spell announces its host as its one target, and its program
/// only checks that the target is still legal (rule 608.3b): the engine
/// attaches the Aura as it enters.
pub(super) fn lower_enchant(
    lowering: &mut Lowering,
    hosts: &ir::EnchantHosts,
) -> Lowered<NodeBody> {
    let mut scope = Scope::default();
    let target = targets::lower_enchant(lowering, &mut scope, hosts)?;
    scope.emitter.begin_body();
    Ok(NodeBody {
        targets: vec![target],
        ..NodeBody::from_program(scope.emitter.finish(ProgramKind::Resolution))
    })
}

/// Each mode is a spell frame of its own: its targets, its body and its
/// program. The modes' choice is announced as the spell is cast.
fn lower_modal(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    selection: &ir::ModeSelection,
    program: &ir::Program,
) -> Lowered<NodeBody> {
    // A program shared by the modes resolves once after them, and a
    // target shared by the modes is announced outside any mode.
    let shared = if announcement.targets.is_empty() && program.instructions.is_empty() {
        Ok(())
    } else {
        Err(lowering.refuse(
            "Announcement",
            announcement,
            NodeCapability::Engine("a program or target shared by the modes"),
        ))
    };
    let outer_conjured = lowering.mode_conjured.replace(Vec::new());
    let lowered = lowering.field("announcement", |lowering| {
        lowering.field("modes", |lowering| {
            let shape = mode_shape(lowering, frame, selection);
            let weighted = selection.budget.is_some();
            let combined =
                frame == Frame::Spell && !weighted && matches!(&shape, Ok((_, 2.., false, _)));
            let outer = std::mem::replace(&mut lowering.combined_spell_modes, combined);
            let modes = lowering.each("options", &selection.options, |lowering, mode| {
                lower_mode(lowering, frame, mode, weighted)
            });
            lowering.combined_spell_modes = outer;
            Ok((shape?, modes?))
        })
    });
    let conjured = std::mem::replace(&mut lowering.mode_conjured, outer_conjured);
    shared?;
    let ((minimum, maximum, allow_repetition, unchosen), mut modes) = lowered?;
    let maximum_condition = mode_shape::count_condition(lowering, frame, selection)?;
    let chooser = mode_shape::chooser(selection);
    // The flag is for the spell of two modes, which has no count condition.
    let commander_both = maximum_condition.is_none() && commander_both(&selection.count);
    if modes.iter().any(|mode| mode.land_return.is_some())
        && modes
            .iter()
            .any(|mode| mode.keyword_actions.contains("Cloak") || mode.scheduled.is_some())
    {
        return Err(lowering.refuse(
            "ModeSelection",
            selection,
            NodeCapability::Engine("two internal abilities of different modes"),
        ));
    }
    // An ordered inspection keeps its own mode position on the instruction
    // cursor. Only one window can own positional grants from this spell.
    if (minimum, maximum, allow_repetition) != (1, 1, false)
        && !inspection_modes_supported(frame, allow_repetition, &modes)
    {
        return Err(lowering.refuse(
            "ModeSelection",
            selection,
            NodeCapability::Engine("a second mode beside a library inspection"),
        ));
    }
    if modes.iter().any(|mode| mode.object_choice.is_some())
        && ((minimum, maximum, allow_repetition) != (1, 1, false)
            || modes.iter().any(|mode| {
                mode.object_choice.is_some()
                    && vizier_content_magic::inspected_library_hand::decode(&mode.program).is_none()
            }))
    {
        return Err(lowering.refuse(
            "ModeSelection",
            selection,
            NodeCapability::Engine("an object choice in one of several modes"),
        ));
    }
    let groups: Vec<&[crate::TargetSpec]> =
        modes.iter().map(|mode| mode.targets.as_slice()).collect();
    if crate::modal_x_targets::classify(
        &groups,
        (minimum, maximum, allow_repetition) == (1, 1, false),
    ) == crate::modal_x_targets::Shape::Unsupported
    {
        return Err(lowering.refuse(
            "ModeSelection",
            selection,
            NodeCapability::Engine("a chosen X target count in one of several modes"),
        ));
    }
    let mut watcher =
        watched_modes::merge(lowering, selection, (maximum, allow_repetition), &mut modes)?;
    let delayed = shared_schedule(lowering, "ModeSelection", selection, &mut modes)?;
    if watcher.is_some() && delayed.is_some() {
        return Err(lowering.refuse(
            "ModeSelection",
            selection,
            NodeCapability::Engine("modes that schedule different abilities"),
        ));
    }
    watcher = watcher.or(delayed);
    let grants: usize = modes.iter().map(|mode| mode.continuous_grants.len()).sum();
    let room = if lowering.origin == super::context::AbilityOrigin::Printed {
        crate::compiler_ability_grant::MAXIMUM_GRANTS
    } else {
        1
    };
    if grants > room || (grants > 0 && watcher.is_some()) {
        // The companion of a created trigger takes the first ordinal.
        return Err(lowering.refuse(
            "ModeSelection",
            selection,
            NodeCapability::Engine("more granted abilities than one ability holds"),
        ));
    }
    let mana_restriction = mana_frame::shared_restriction(&modes)
        .map_err(|gap| lowering.refuse("ModeSelection", selection, gap))?;
    let mut result = modal_body(minimum, maximum, allow_repetition, modes, Vec::new());
    result.mana_restriction = mana_restriction;
    result.scheduled = watcher;
    result.named_conjure = conjured.unwrap_or_default();
    if let Some(modes) = &mut result.modes {
        modes.commander_both = commander_both;
        modes.distinct_players = selection.rules.targets == ir::ModeTargetPolicy::Distinct;
        modes.weights = mode_shape::weights(selection);
        modes.decision.chooser = chooser;
        modes.maximum_condition = maximum_condition;
        modes.unchosen = unchosen;
    }
    Ok(result)
}

fn inspection_modes_supported(frame: Frame, repeat: bool, modes: &[NodeBody]) -> bool {
    use vizier_rules::Capability;
    let mut inspections = modes.iter().filter(|mode| {
        mode.instruction_library_search
            && mode
                .program
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::InspectLibraryTop))
    });
    let Some(mode) = inspections.next() else {
        return true;
    };
    frame == Frame::Spell
        && !repeat
        && inspections.next().is_none()
        && vizier_content_magic::bound_library_remainder::private_hand_window(&mode.program)
            .is_some()
}

#[path = "mode_watcher.rs"]
mod watched_modes;
pub(super) use watched_modes::creates_only;

/// The delayed trigger of the modes that schedule one. The engine finds the
/// linked child of the whole ability, so all of them must schedule the same
/// ability. A mode without one registers nothing.
fn shared_schedule<T: serde::Serialize>(
    lowering: &mut Lowering,
    ty: &'static str,
    node: &T,
    modes: &mut [NodeBody],
) -> Lowered<Option<Box<super::group::NodePart>>> {
    let mut children = modes.iter_mut().filter_map(|mode| mode.scheduled.take());
    let first = children.next();
    if children.any(|child| Some(&child) != first.as_ref()) {
        return Err(lowering.refuse(
            ty,
            node,
            NodeCapability::Engine("modes that schedule different abilities"),
        ));
    }
    Ok(first)
}

#[path = "mode_cost.rs"]
mod mode_cost;

#[path = "frame_spree.rs"]
mod spree;

pub(super) fn modal_body(
    minimum: u16,
    maximum: u16,
    allow_repetition: bool,
    modes: Vec<NodeBody>,
    spree_costs: Vec<crate::ManaCostExpr>,
) -> NodeBody {
    let mut keyword_actions = BTreeSet::new();
    let mut keywords = Vec::new();
    let mut lowered = Vec::with_capacity(modes.len());
    let uses_attached_object = modes.iter().any(|mode| mode.uses_attached_object);
    let observed_permanent = modes.iter().find_map(|mode| mode.observed_permanent);
    // The printed ability holds the granted abilities of all its modes, in
    // the order of the modes.
    let mut continuous_grants = Vec::new();
    for mut mode in modes {
        let earlier = continuous_grants.len();
        for program in &mut mode.continuous {
            crate::compiler_ability_grant::shift_placeholder(program, earlier);
        }
        super::perpetual::shift_companions(&mut mode.program.operations, earlier);
        continuous_grants.append(&mut mode.continuous_grants);
        keyword_actions.extend(mode.keyword_actions);
        for keyword in mode.keywords {
            if !keywords.contains(&keyword) {
                keywords.push(keyword);
            }
        }
        lowered.push(NodeMode {
            land_return: mode.land_return,
            tokens: mode.tokens,
            object_choice: mode.object_choice,
            targets: mode.targets,
            program: mode.program,
            continuous: mode.continuous,
            // The spell of a cast is read from the event, as the permanent
            // of an entry is.
            reads_event_object: mode.observed_permanent.is_some() || mode.cast_spell.is_some(),
            event_player: mode.event_player,
        });
    }
    let first = lowered.first().expect("a mode selection has options");
    // An optional selection can complete with no modes. No target or
    // decision from the first mode may then survive on the ability.
    // A staged inspection also belongs exclusively to the chosen mode.
    let (targets, program, land_return) =
        if minimum == 0 || lowered.iter().any(|mode| mode.object_choice.is_some()) {
            (
                Vec::new(),
                super::emit::Emitter::default().finish(first.program.kind),
                None,
            )
        } else {
            (
                first.targets.clone(),
                first.program.clone(),
                first.land_return,
            )
        };
    NodeBody {
        land_return,
        targets,
        uses_attached_object,
        observed_permanent,
        keyword_actions,
        keywords,
        modes: Some(NodeModes {
            decision: NodeModeDecision::default(),
            commander_both: false,
            distinct_players: false,
            maximum_condition: None,
            unchosen: None,
            minimum,
            maximum,
            allow_repetition,
            entwine: None,
            escalate: None,
            casting_form: None,
            spree_costs,
            weights: Vec::new(),
            modes: lowered,
        }),
        continuous_grants,
        // The engine finds a mode's contributions by its own program.
        ..NodeBody::from_program(program)
    }
}

#[path = "frame_mode_shape.rs"]
mod mode_shape;
pub(super) use mode_shape::mode_gap;
use mode_shape::{commander_both, mode_shape};

/// A text-changing spell has separate decisions in each cost branch.
/// The selected branch owns the library binding, just as a mode does.
pub(super) fn spell_form(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    implicit_source: bool,
) -> Lowered<NodeBody> {
    if let ir::Ability::Spell { announcement, body } = ability
        && announcement.modes.is_none()
    {
        return lower_frame(
            lowering,
            Frame::Spell,
            true,
            implicit_source,
            announcement,
            body,
        );
    }
    Err(lowering.refuse(
        "Ability",
        ability,
        NodeCapability::Engine("mode choice that depends on a casting branch"),
    ))
}

/// One mode as a spell frame with its own targets and definitions.
fn lower_mode(
    lowering: &mut Lowering,
    frame: Frame,
    mode: &ir::Mode,
    weighted: bool,
) -> Lowered<NodeBody> {
    lower_mode_in_frame(lowering, frame, mode, weighted, true)
}

/// Implied target alternatives share one resolution, rather than creating
/// an announced mode. Their bodies must still pass all mode checks.
fn lower_mode_in_frame(
    lowering: &mut Lowering,
    frame: Frame,
    mode: &ir::Mode,
    weighted: bool,
    modal: bool,
) -> Lowered<NodeBody> {
    if mode.weight != 1 && !weighted {
        return Err(lowering.refuse(
            "Mode",
            mode,
            NodeCapability::Engine("mode weights under a budget"),
        ));
    }
    if mode.requires.is_some() {
        return Err(lowering.refuse(
            "Mode",
            mode,
            NodeCapability::Engine("a condition on one mode"),
        ));
    }
    // A mode can hold one target over several kinds of object.
    let kinds = mode.announcement.modes.as_ref().and_then(|selection| {
        two_kinds::lower(lowering, frame, &mode.announcement, selection, &mode.body)
    });
    let spell = match kinds {
        Some(joined) => joined?,
        None => lower_frame(
            lowering,
            frame,
            modal,
            false,
            &mode.announcement,
            &mode.body,
        )?,
    };
    // The engine copies a target spell for a mode of a spell only. The copy
    // owner of an ability reads no announced mode.
    if frame != Frame::Spell
        && spell
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::CopyTargetSpell,
            ))
    {
        return Err(lowering.refuse(
            "Mode",
            mode,
            NodeCapability::Engine("a copy of a target spell in a mode of an ability"),
        ));
    }
    if matches!(frame, Frame::Triggered { .. })
        && (spell.payment.is_some()
            || spell.controller_sacrifice.is_some()
            || spell.optional_resolution
            || spell.object_choice.is_some()
            || spell.cast_spell.is_some() && !observes_cast(frame)
            || spell.spell_payment.is_some()
            || spell.instruction_library_search
            || spell.event_successor_read
            || spell.exploit_read
            || spell.activated_stack_read
            || spell.targeting_stack_read
            || spell.single_library_search
            || spell.preselected_library
            || !spell.mana_kinds.is_empty()
            || spell.mana_restriction.is_some())
    {
        return Err(lowering.refuse(
            "Mode",
            mode,
            NodeCapability::Engine("mode of a trigger with its own resolution inputs"),
        ));
    }
    Ok(spell)
}

fn observes_cast(frame: Frame) -> bool {
    matches!(frame, Frame::Triggered { subject_role, .. } if subject_role.observes_spell())
}

fn frame_scope(lowering: &Lowering, frame: Frame, modal: bool, whole_spell_form: bool) -> Scope {
    Scope {
        whole_spell_form,
        clash_outcome: event_frame::clash_outcome(frame, modal),
        voter_sets: (!modal
            && matches!(
                frame,
                Frame::Triggered {
                    finished_vote: true,
                    ..
                }
            ))
        .then_some([None; 2]),
        event_members: lowering
            .event_group
            .filter(|_| !modal && matches!(frame, Frame::Triggered { .. })),
        owns_program: !modal,
        attached_departure: !modal && captures::binds_host_departure(frame),
        attached_graveyard_event: !modal
            && matches!(
                frame,
                Frame::Triggered {
                    attached_graveyard_event: true,
                    ..
                }
            ),
        attack_declaration: !modal
            && matches!(
                frame,
                Frame::Triggered {
                    attack_declaration: true,
                    ..
                }
            ),
        controlled_attack_declaration: !modal
            && matches!(
                frame,
                Frame::Triggered {
                    controlled_attack_declaration: true,
                    ..
                }
            ),
        granting_object_available: lowering.origin == super::context::AbilityOrigin::Granted,
        triggered_mode: modal
            && matches!(
                frame,
                Frame::Triggered { .. } | Frame::SourceDeparture { .. }
            ),
        activated_mode: modal && matches!(frame, Frame::Activated { .. }),
        spell_mode: modal && frame == Frame::Spell,
        own_trigger: !modal
            && !lowering.created_ability
            && matches!(
                frame,
                Frame::Triggered { .. }
                    | Frame::AuraSuccessor
                    | Frame::SourceDeparture { .. }
                    | Frame::ObservedDeparture
            ),
        resolution: match (frame, modal) {
            (_, true) => Resolution::Other,
            (Frame::Spell, false) => Resolution::Spell,
            (Frame::Activated { .. }, false) => Resolution::Activated,
            (
                Frame::Triggered { .. }
                | Frame::AuraSuccessor
                | Frame::SourceDeparture { .. }
                | Frame::ObservedDeparture,
                false,
            ) => Resolution::Triggered,
        },
        damage_amount: if let Frame::Triggered { damage_amount, .. } = frame {
            damage_amount
        } else {
            super::bindings::EventAmount::Unavailable
        },
        // A mode can also read the spell of a cast: the engine gives it to
        // the program of a mode as to the program of the ability.
        subject_role: if let Frame::Triggered { subject_role, .. } = frame
            && (!modal || subject_role.observes_spell())
        {
            subject_role
        } else {
            super::event_subject::Role::None
        },
        schedule_parent: if let Frame::Triggered {
            schedule_parent, ..
        } = frame
            && !modal
        {
            schedule_parent
        } else if !modal
            && matches!(
                frame,
                Frame::SourceDeparture {
                    battlefield: true,
                    ..
                }
            )
        {
            super::delayed::general::Parent::SourceMayLeave
        } else {
            super::delayed::general::Parent::Unproved
        },
        // A mode can read the player of the event: the ability stores that
        // player before its controller chooses the modes (rule 603.3c).
        event_player: if let Frame::Triggered { event_player, .. } = frame
            && (!modal || event_player == EventPlayer::Available)
        {
            event_player
        } else {
            EventPlayer::Unavailable
        },
        discarded_card: if let Frame::Triggered { discarded_card, .. } = frame
            && !modal
        {
            discarded_card
        } else {
            None
        },
        observed_permanent: if let Frame::Triggered {
            observed_permanent, ..
        } = frame
        {
            observed_permanent
        } else {
            None
        },
        pair: if let Frame::Triggered { pair, .. } = frame {
            pair
        } else {
            None
        },
        payment_input: frame.payment_input(lowering, modal),
        chooses_cost_object: !modal
            && matches!(
                frame,
                Frame::Activated {
                    cost_object: true,
                    ..
                }
            ),
        created_replacement_frame: if frame == Frame::Spell {
            Some(false)
        } else if matches!(frame, Frame::Activated { .. }) {
            Some(true)
        } else {
            None
        },
        variable_x: frame == Frame::Spell && lowering.spell_x
            || matches!(
                frame,
                Frame::Activated {
                    variable_x: true,
                    ..
                }
            ),
        step_event: matches!(
            frame,
            Frame::Triggered {
                step_event: true,
                ..
            }
        ),
        beginning_combat: matches!(
            frame,
            Frame::Triggered {
                beginning_combat: true,
                ..
            }
        ),
        attached_tap_source: matches!(
            frame,
            Frame::Triggered {
                attached_tap_source: true,
                ..
            }
        ),
        activated_source_stays: matches!(
            frame,
            Frame::Activated {
                source_stays: true,
                ..
            }
        ),
        source_event: matches!(
            frame,
            Frame::Triggered {
                reads_source: true,
                ..
            }
        ),
        source_entry: !modal
            && matches!(
                frame,
                Frame::Triggered {
                    source_entry: true,
                    ..
                }
            ),
        event_is_source: matches!(
            frame,
            Frame::SourceDeparture { .. }
                | Frame::Triggered {
                    source_subject: true,
                    ..
                }
        ),
        source_deals_damage: matches!(
            frame,
            Frame::Triggered {
                source_dealer: true,
                ..
            }
        ),
        attachment_source_entry: matches!(
            frame,
            Frame::Triggered {
                source_entry: true,
                ..
            }
        ),
        graveyard_successor: if frame == Frame::AuraSuccessor {
            EventBinding::Aura
        } else {
            EventBinding::Unavailable
        },
        graveyard_arrival: !modal
            && matches!(
                frame,
                Frame::Triggered {
                    graveyard_arrival: true,
                    ..
                }
            ),
        event_successor_zone: if modal {
            None
        } else if let Frame::Triggered {
            event_successor_zone,
            ..
        } = frame
        {
            event_successor_zone
        } else if let Frame::SourceDeparture { successor_zone, .. } = frame {
            successor_zone
        } else {
            None
        },
        bindings: frame.source_bindings(),
        ..Scope::default()
    }
}

/// Return whether a hand choice owns the whole program, including
/// any continuation. The general sequencer checks its own staging later.
fn lower_frame_body(
    lowering: &mut Lowering,
    scope: &mut Scope,
    targets: Option<&[crate::TargetSpec]>,
    program: &ir::Program,
) -> Lowered<bool> {
    scope.emitter.begin_body();
    if let Some(targets) = targets
        && let Some(result) = super::hand_choice::lower(scope, targets, program)
    {
        result?;
        return Ok(true);
    }
    body::lower_program(lowering, scope, program)?;
    super::aura_combat::finish(lowering, scope, program)?;
    super::event_successor::check_order(lowering, scope, program)?;
    Ok(false)
}

/// Complete programs with their own player or observation bindings.
/// These only apply after an empty, nonmodal announcement was checked.
fn unannounced_body(
    lowering: &mut Lowering,
    frame: Frame,
    scope: &Scope,
    program: &ir::Program,
) -> Option<Lowered<NodeBody>> {
    if matches!(
        frame,
        Frame::Activated {
            variable_x: false,
            ..
        }
    ) && let Some(replacement) = super::mana::controller_land_tap_choice(program)
    {
        return Some(Ok(replacement));
    }
    if matches!(
        frame,
        Frame::Activated {
            variable_x: false,
            ..
        }
    ) && !lowering.stack_activation
        && let Some(production) = super::mana::production_modes(program)
    {
        return Some(Ok(production));
    }
    // A complete program names no player but "you". An event that stores
    // another player would bind its input to that player (rule 109.5), so
    // only a program without a player input, or one that captures its
    // controller, serves such an event.
    let other_player = matches!(
        scope.event_player,
        EventPlayer::Available | EventPlayer::TurnPlayer
    );
    let reads_player = |body: &NodeBody| {
        body.program
            .parameters
            .iter()
            .any(|parameter| parameter.value_type == vizier_rules::ValueType::Player)
    };
    if matches!(frame, Frame::Triggered { .. })
        && let Some(body) =
            super::parity::lower(program).or_else(|| super::distribution::each(program))
        && !(other_player && reads_player(&body))
    {
        return Some(Ok(body));
    }
    if matches!(
        frame,
        Frame::Triggered { .. } | Frame::SourceDeparture { .. } | Frame::ObservedDeparture
    ) && !other_player
        && let Some(body) = super::distribution::lower(
            lowering,
            program,
            matches!(frame, Frame::SourceDeparture { .. }),
        )
    {
        return Some(body);
    }
    if matches!(
        frame,
        Frame::Activated {
            variable_x: false,
            cost_object: false,
            payment_input: None | Some(super::payment_input::PaidObject::AttachedTap(_)),
            ..
        }
    ) && let Some(body) = super::manifest::selected_hand(program)
        .or_else(|| super::mana::source_counter_followup(program))
        .or_else(|| {
            super::mana::controlled_production(program, scope.resolution)
                .filter(|_| !lowering.stack_activation)
        })
        .or_else(|| super::copy_tokens::activated(lowering, program, false))
    {
        return Some(Ok(body));
    }
    // A discarded card is a paid object, not the source to be copied.
    // Mark the source parameter so resolution binds it independently.
    if matches!(
        frame,
        Frame::Activated {
            variable_x: false,
            cost_object: true,
            payment_input: Some(super::payment_input::PaidObject::Discard(_)),
            ..
        }
    ) && let Some(body) = super::copy_tokens::activated(lowering, program, true)
    {
        return Some(Ok(body));
    }
    if matches!(
        frame,
        Frame::Activated {
            variable_x: false,
            cost_object: false,
            payment_input: None | Some(super::payment_input::PaidObject::AttachedTap(_)),
            ..
        }
    ) && let Some(choice) = attachment::chosen_pump(lowering, program)
    {
        return Some(choice);
    }
    if matches!(
        frame,
        Frame::Activated {
            variable_x: false,
            cost_object: false,
            payment_input: None | Some(super::payment_input::PaidObject::AttachedTap(_)),
            ..
        }
    ) && super::public_choice::flip_contact_choice(program).is_some()
    {
        return Some(Ok(NodeBody::from_program(
            crate::compiler_optional_destruction::guarded_destruction(
                vizier_rules::RegionKind::Battlefield,
                true,
                true,
                true,
            ),
        )));
    }
    if matches!(
        frame,
        Frame::Triggered { .. }
            | Frame::Activated {
                variable_x: false,
                cost_object: false,
                payment_input: None | Some(super::payment_input::PaidObject::AttachedTap(_)),
                ..
            }
    ) && matches!(
        scope.event_player,
        EventPlayer::Defender(None) | EventPlayer::Unavailable
    ) && let Some(entry) = super::hand_choice::entry(
        matches!(scope.event_player, EventPlayer::Defender(None)),
        scope.resolution == Resolution::Activated,
        program,
    ) {
        return Some(Ok(entry));
    }
    if frame == Frame::Spell
        && let Some(body) = super::choose::measured_draw(program)
            .or_else(|| super::hands::resource_payments(program))
            .or_else(|| super::clash::spell(program))
            .or_else(|| super::staged_choice::lower(program))
            .or_else(|| super::keyword_action::time_travel(program, ProgramKind::Resolution))
            .or_else(|| super::delayed::copy_next_spell(program))
            .or_else(|| super::mana::land_bonus(program))
            .or_else(|| super::mana::controlled_production(program, scope.resolution))
    {
        return Some(Ok(body));
    }
    let triggered = matches!(frame, Frame::Triggered { .. });
    if (triggered || matches!(frame, Frame::Activated { .. }))
        && let Some(mut body) = super::game_action::sole_time_travel(program, triggered)
    {
        if other_player {
            return Some(bind_controller(lowering, &mut body).map(|()| body));
        }
        return Some(Ok(body));
    }
    if scope.source_entry
        && let Some(body) = super::selected_move::entry(program)
    {
        return Some(Ok(body));
    }
    if let Some(transform) = super::event_subject::optional_transform(scope, program) {
        return Some(Ok(transform));
    }
    (!other_player)
        .then(|| super::library_tops::counted_reveal(lowering, scope.resolution, program))
        .flatten()
}

/// An entry division retains the original shares through its sacrifice
/// decision. A trigger may also announce one mandatory target and then
/// sacrifice its own source independently of the chosen object.
/// The links that a program's targets need.
fn check_announced_links(
    lowering: &mut Lowering,
    scope: &Scope,
    program: &ir::Program,
    targets: &[crate::TargetSpec],
) -> Lowered<()> {
    super::reversible_aura::check(lowering, scope, program, targets)?;
    super::reattach::check_target(lowering, scope, program, targets)?;
    Ok(())
}

/// The forms that lower a whole body before its instructions.
fn complete_body(
    lowering: &mut Lowering,
    frame: Frame,
    scope: &Scope,
    announcement: &ir::Announcement,
    program: &ir::Program,
    targets: &[crate::TargetSpec],
) -> Option<Lowered<NodeBody>> {
    if targets.is_empty()
        && let Some(body) = unannounced_body(lowering, frame, scope, program)
    {
        return Some(body);
    }
    targeted::complete(frame, scope, announcement, program, targets)
}

/// The alternatives of a resolution choice as modes that the player chooses
/// while the ability resolves. A mode runs as one complete program that
/// cannot wait for an answer, so `None` sends a choice whose branch asks for
/// one to the sequential owner.
fn resolution_modes(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    instruction: &ir::Instruction,
    options: &[ir::Program],
) -> Lowered<Option<NodeBody>> {
    let modes =
        lowering.each("options", options, |lowering, option| {
            let body = lower_frame(lowering, frame, true, false, announcement, option)?;
            // No additional choice, payment or input can be moved out of a
            // branch. Each branch keeps its own continuous effects, which the
            // engine selects by the branch's program. The names of its
            // keywords join those of the other branches.
            let plain = NodeBody {
                targets: body.targets.clone(),
                continuous: body.continuous.clone(),
                continuous_grants: body.continuous_grants.clone(),
                keywords: body.keywords.clone(),
                keyword_actions: body.keyword_actions.clone(),
                ..NodeBody::from_program(body.program.clone())
            };
            if body != plain
                || body.program.required_capabilities.contains(
                    &vizier_rules::Capability::CoreAction(ActionKind::AddResource),
                )
                || body.program.required_capabilities.contains(
                    &vizier_rules::Capability::CoreAction(ActionKind::AddValidatedResource),
                )
            {
                return Err(lowering.refuse(
                    "Instruction",
                    instruction,
                    NodeCapability::Engine(
                        "choice, payment or added mana inside a resolution choice",
                    ),
                ));
            }
            Ok(body)
        })?;
    if modes.iter().any(|mode| mode.targets != modes[0].targets) {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("shared resolution targets"),
        ));
    }
    if modes
        .iter()
        .any(|mode| asks_for_objects(&mode.program.operations))
    {
        return Ok(None);
    }
    Ok(Some(super::chosen::on_resolution(modes)))
}

/// Whether an operation waits for a player to select objects or pay.
fn asks_for_objects(operations: &[vizier_rules::Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: ActionKind::ObjectSelection
                    | ActionKind::PlayersObjectSelection
                    | ActionKind::BindLibrarySelection,
                ..
            } | vizier_rules::Operation::Choose { .. }
                | vizier_rules::Operation::PayCost { .. }
        ) || vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .any(asks_for_objects)
    })
}

fn lower_frame(
    lowering: &mut Lowering,
    frame: Frame,
    modal: bool,
    whole_spell_form: bool,
    announcement: &ir::Announcement,
    program: &ir::Program,
) -> Lowered<NodeBody> {
    let chosen = super::chosen_pair::rewritten(program);
    let program = chosen.as_ref().unwrap_or(program);
    lowering.or_pay_in_program(|lowering| {
        lower_frame_once(
            lowering,
            frame,
            modal,
            whole_spell_form,
            announcement,
            program,
            None,
        )
    })
}

/// Lower one scalar mixed-domain target with its already checked predicate.
fn lower_mixed_frame(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    program: &ir::Program,
    target: &crate::TargetSpec,
) -> Lowered<NodeBody> {
    let chosen = super::chosen_pair::rewritten(program);
    let program = chosen.as_ref().unwrap_or(program);
    lowering.or_pay_in_program(|lowering| {
        lower_frame_once(
            lowering,
            frame,
            false,
            false,
            announcement,
            program,
            Some(target),
        )
    })
}

fn lower_frame_once(
    lowering: &mut Lowering,
    frame: Frame,
    modal: bool,
    whole_spell_form: bool,
    announcement: &ir::Announcement,
    program: &ir::Program,
    mixed_target: Option<&crate::TargetSpec>,
) -> Lowered<NodeBody> {
    let mut scope = frame_scope(lowering, frame, modal, whole_spell_form);
    let targets = announce_targets(lowering, &mut scope, announcement, program, mixed_target);
    if allows_emblem_creation(frame, modal)
        && let Some(operation) = super::emblem::creation(program)
    {
        return super::emblem::lower(lowering, targets?, operation);
    }
    if !modal
        && let Ok(specs) = &targets
        && let Some(body) = complete_body(lowering, frame, &scope, announcement, program, specs)
    {
        return body;
    }
    let lowered = lowering.field("body", |lowering| {
        lower_frame_body(lowering, &mut scope, targets.as_deref().ok(), program)
    });
    let (targets, complete_hand) = (targets?, lowered?);
    staged::check_tap_source(lowering, program, &scope)?;
    if scope.counter_mana_conversion.is_some() || scope.exile_payment.is_some() {
        return staged::finish_payment(
            lowering,
            program,
            scope,
            targets,
            frame,
            modal,
            complete_hand,
        );
    }
    if let Some(bonus) = scope.snow_mana_bonus {
        return snow_bonus_body(
            lowering,
            program,
            &scope,
            bonus,
            modal || !targets.is_empty() || complete_hand,
        );
    }
    captures::check_opponent_choices(lowering, &scope, frame, modal, &targets, program)?;
    if scope.optional_target_hand_move {
        return captures::optional_graveyard_return(lowering, program, targets);
    }
    staged::check_return_group(lowering, program, &scope)?;
    let subgame = super::subgame::finish(
        lowering,
        &scope,
        program,
        frame == Frame::Spell && !modal && targets.is_empty(),
    )?;
    check_announced_links(lowering, &scope, program, &targets)?;
    check_cost_bindings(lowering, frame, &scope, &targets, program)?;
    if scope.source_chosen_color_protection {
        return captures::source_protection(lowering, frame, program, targets);
    }
    staged::check_walk_schedule(lowering, program, &scope)?;
    if let Some(choice) = scope.choice.take() {
        return super::chosen::finish(lowering, &scope, program, choice, targets);
    }
    let mana_kinds =
        captures::check_resolution_inputs(lowering, frame, &mut scope, &targets, program)?;
    let preselected_library = scope.object_choice.is_some() && !scope.selections.is_empty();
    let instruction_library_search = scope.instruction_library.is_some() || scope.inspected_library;
    if let Some(binding) = scope.instruction_library.take() {
        super::search::finish_instruction_library(lowering, &mut scope, program, &binding)?;
    }
    captures::capture_resolution_source(lowering, frame, &mut scope, program)?;
    let complete = super::reattach::complete(lowering, &scope, program)?
        || ((scope.copy_schedule_complete
            || scope.damage_death_complete
            || scope.scheduled_successor_complete
            || scope.attached_destroy_damage_complete)
            && scope.emitter.is_sole_program());
    let mut resolution = finish_program(lowering, &mut scope, program, complete, complete_hand)?;
    super::event_successor::bind_card_of_departed(&mut scope, &mut resolution);
    if super::staged_actions::stage(&mut resolution) {
        scope.object_choice = None;
    }
    super::listed_choice::admit(lowering, program, &scope)?;
    let cursor = (scope.object_choice.is_some(), scope.amass_staged);
    super::performed::check(lowering, program, &resolution, cursor)?;
    captures::bind_untap_restriction(lowering, program, &mut scope, &targets, &mut resolution)?;
    captures::finish_bindings(lowering, program, &scope, &mut resolution, frame, &targets)?;
    captures::finish_unpaid_control(
        lowering,
        frame,
        program,
        &mut scope,
        &targets,
        &mut resolution,
    )?;
    let optional_discover = scope.resolution == Resolution::Spell
        && scope.optional_hand_move.is_some_and(|binding| {
            resume::optional_move_before_discover(&mut resolution, &targets, binding)
        });
    if scope.optional_resolution
        && !matches!(
            scope.draw_settlement,
            Some(super::body::draw_settlement::Stage::Complete)
        )
        && scope.object_choice.is_none()
        && !instruction_library_search
        && !vizier_content_magic::casualty::is_copy_program(&resolution)
        && !vizier_content_magic::casualty::is_same_targets_copy_program(&resolution)
        // The answer comes first, and the copy then asks for its new targets
        // after the whole program.
        && !vizier_content_magic::casualty::is_marked_copy_program(&resolution)
        && !(scope.resolution == Resolution::Triggered
            && !scope.bindings.announces()
            && vizier_content_magic::controller_draw_discard::is_program(&resolution))
        && resolution
            .required_capabilities
            .contains(&vizier_rules::Capability::PlayerDecision)
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("nested decision"),
        ));
    }
    lowering.field("body", |lowering| {
        if let Some(vote) = scope.vote.take() {
            super::voting::finish(lowering, program, *vote, &mut resolution)?;
        } else if scope.inspection.is_some() {
            super::flow::inspection::finish(lowering, program, &scope, &mut resolution)?;
        } else if !(subgame.is_some()
            || scope.unpaid_opponent_control
            || complete
            || complete_hand
            || scope.attached_departure_return
            || (scope.resolution == Resolution::Activated
                && vizier_content_magic::scheduled_land_type_choice_boundary(&resolution)
                    .is_some())
            || ((matches!(scope.resolution, Resolution::Spell | Resolution::Triggered)
                || (scope.resolution == Resolution::Activated && lowering.stack_activation))
                && program.instructions.len() == 1
                && super::mana::resolution_color_choice(&resolution))
            || scope.resolution == Resolution::Spell
                && super::sacrifice_pair::stage_damage(&mut resolution, &targets))
        {
            resumable(
                lowering,
                program,
                &mut resolution,
                scope.resolution,
                preselected_library || scope.single_library_search || instruction_library_search,
                scope.amass_after_counter || optional_discover,
                matches!(
                    scope.library_transfer,
                    Some(super::library_transfer::LibraryTransfer::Shuffled)
                ),
            )?;
        }
        resume::payments_resume(lowering, program, &resolution, scope.optional_resolution)?;
        let separate = resume::plans_paid_body(&scope)
            || scope.number_choice.is_some()
            || scope.object_choice.is_some()
            || subgame.is_some();
        let awaits = scope.emitter.awaits_cursor();
        resume::tests_resume(lowering, program, &resolution, separate, awaits)?;
        let separate = separate || scope.controller_sacrifice.is_some();
        resume::random_discard_resumes(lowering, program, &resolution, separate)
    })?;
    let event = event_roles::Bound::read(&scope, frame);
    let event_amount_read = event_frame::reads_amount(&scope);
    let mut body = NodeBody {
        reads_announced_x: scope.bindings.announced_x.is_some(),
        subgame,
        notes_paid_mana_kind: scope.notes_paid_mana_kind,
        linked_payment: scope.linked_payment == Some(super::linked_payment::Stage::Complete),
        resolves_with_illegal_targets: false,
        reads_noted_mana_kind: scope.reads_noted_mana_kind,
        prior_casts: scope.prior_casts.map(|read| read.casts),
        restores_linked_exile_mana: scope.restores_linked_exile_mana,
        event_amount_read,
        counts_damaged_players: scope.damage_amount.counts_players(),
        event_successor_read: scope.aura_schedule_complete
            || scope.arrival_paid
            || scope.event_card.is_bound(),
        damage_death_return: scope.damage_death_complete,
        scheduled_successor_return: scope.scheduled_successor_complete,
        combined_pair_read: scope.pair_object.is_some()
            && scope.pair == Some(crate::TriggerSubject::Any),
        pair_members_read: scope.pair_members.is_some(),
        targets,
        resolution_keyword: scope.resolution_keyword,
        keyword_actions: scope.keyword_actions,
        tokens: scope.tokens,
        emblem: scope.emblem,
        effect_body: scope.effect_body,
        continuous: scope.continuous,
        keywords: scope.keywords,
        named_conjure: scope.conjured,
        mana_kinds,
        mana_colors_among: scope.mana_colors_among,
        mana_restriction: scope.mana_restriction,
        controller_sacrifice: scope.controller_sacrifice,
        sacrifice_subtype_used: scope.sacrifice_subtype_used,
        object_choice: scope.object_choice.map(Box::new),
        number_choice: scope.number_choice,
        preselected_library,
        single_library_search: scope.single_library_search,
        instruction_library_search,
        revealed_hand_library: scope.revealed_hand_library,
        payment: scope.payment.map(Box::new),
        optional_resolution: scope.optional_resolution,
        uses_attached_object: scope.uses_attached_object
            || (scope.pair_object.is_some()
                && scope.pair == Some(crate::TriggerSubject::AttachedObject)),
        cast_spell: scope.cast_spell,
        event_spell: None,
        spell_payment: scope.spell_payment,
        times_kicked: scope.times_kicked,
        turn_start_untapped_lands: scope.turn_start_untapped_lands,
        source_acquisition_history: scope.source_acquisition_history,
        exploit_read: scope.exploit_read,
        activated_stack_read: scope.activated_stack_read,
        targeting_stack_read: scope.targeting_stack.is_some(),
        payment_alternate: scope.payment_alternate,
        scheduled: scope.scheduled,
        continuous_grants: scope.continuous_grants,
        land_return: scope.land_return,
        ..NodeBody::from_program(resolution)
    };
    staged::bind_objects(
        &mut body,
        scope.target_mana_payment_complete,
        scope.event_subject_read,
        scope.observed_permanent,
    );
    let spell = matches!(frame, Frame::Spell);
    event_roles::finish(lowering, program, (event, spell), &mut body)?;
    Ok(body)
}

fn allows_emblem_creation(frame: Frame, modal: bool) -> bool {
    !modal
        && matches!(
            frame,
            Frame::Activated {
                variable_x: false,
                payment_input: None
                    | Some(
                        super::payment_input::PaidObject::AttachedTap(_)
                            | super::payment_input::PaidObject::ValueOnly(_)
                    ),
                ..
            }
        )
}

fn announce_targets(
    lowering: &mut Lowering,
    scope: &mut Scope,
    announcement: &ir::Announcement,
    program: &ir::Program,
    mixed_target: Option<&crate::TargetSpec>,
) -> Lowered<Vec<crate::TargetSpec>> {
    scope.bindings.names_members = targets::names_members(program);
    if let Some(target) = mixed_target {
        targets::bind_mixed_object(scope);
        return Ok(vec![target.clone()]);
    }
    lowering.field("announcement", |lowering| {
        let variable_x = scope.variable_x;
        targets::lower_announcement_with_object_groups(
            lowering,
            scope,
            announcement,
            variable_x,
            announcement
                .targets
                .iter()
                .all(|target| matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1))))
                && super::objects::needs_legal_groups(program),
        )
    })
}

fn finish_program(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
    complete: bool,
    complete_hand: bool,
) -> Lowered<Program> {
    super::combat_objects::check_targets(lowering, scope, program)?;
    super::search::check_in_place(lowering, scope, program)?;
    let kind = if complete && scope.mana_productions == 1 {
        ProgramKind::ActivatedCost
    } else {
        ProgramKind::Resolution
    };
    let discard_chooser =
        (complete_hand && scope.resolution == Resolution::Triggered).then(|| scope.controller());
    let mut resolution = std::mem::take(&mut scope.emitter).finish(kind);
    if let Some(target) = scope.conditional_keyword
        && !super::continuous::finish_keyword(&mut resolution, target)
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("conditional keyword creation"),
        ));
    }
    if resolution
        .required_capabilities
        .contains(&vizier_rules::Capability::CoreAction(
            ActionKind::ExileTopForPlay,
        ))
    {
        if scope.resolution == Resolution::Triggered {
            resolution.kind = ProgramKind::TriggerResolution;
        }
        if vizier_rules::top_exile_play(&resolution).is_none() {
            return Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Engine("top exile play procedure"),
            ));
        }
    }
    if resolution
        .required_capabilities
        .contains(&vizier_rules::Capability::CoreAction(
            ActionKind::RegisterTopExilePlayGrant,
        ))
    {
        if scope.resolution == Resolution::Triggered {
            resolution.kind = ProgramKind::TriggerResolution;
        }
        if !matches!(
            scope.resolution,
            Resolution::Triggered | Resolution::Activated
        ) || !vizier_rules::is_top_exile_grant(&resolution)
        {
            return Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Engine("top exile grant procedure"),
            ));
        }
    }
    if [
        ActionKind::CopyStackObject,
        ActionKind::CopyStackObjectForEach,
    ]
    .into_iter()
    .any(|kind| {
        resolution
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(kind))
    }) {
        if matches!(scope.resolution, Resolution::Triggered | Resolution::Other) {
            resolution.kind = ProgramKind::TriggerResolution;
        }
        stack_copy::admit(lowering, scope, program, &resolution)?;
    }
    if resolution
        .required_capabilities
        .contains(&vizier_rules::Capability::CoreAction(
            ActionKind::CopyResolvingSpell,
        ))
    {
        stack_copy::admit_resolving(lowering, program, &resolution)?;
    }
    // The private top-order continuation takes the announced player
    // directly. Trigger programs validate that player on the stack. For
    // spells and activations the staged resolver supplies a legal owner.
    if scope.reorder_observed {
        if scope.resolution == Resolution::Triggered {
            resolution.kind = ProgramKind::TriggerResolution;
        } else if matches!(
            resolution.operations.first(),
            Some(vizier_rules::Operation::ValidateTarget { target_spec: 1, .. })
        ) {
            resolution.operations.remove(0);
            resolution
                .required_capabilities
                .remove(&vizier_rules::Capability::TargetValidation);
        }
        if vizier_content_magic::inspected_top_reorder::decode(&resolution).is_none() {
            return Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Engine("private top reorder"),
            ));
        }
    }
    // Private optional discard takes its chooser as an explicit second
    // parameter. Public reveals use the trigger controller capture.
    if let Some(controller) = discard_chooser
        && !resolution
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                ActionKind::TargetHandOptionalNonlandDiscardByChooser,
            ))
    {
        crate::compiler_trigger_controller_binding::bind(&mut resolution, controller);
    }
    if let Some(division) = scope.bindings.division.take() {
        division.check(lowering, program, &resolution.parameters)?;
    }
    // Continuation admission must inspect the same program kind the runtime
    // receives. In particular, trigger resolution stages library reorders
    // after preceding effects even when those effects do not draw cards.
    if scope.resolution == Resolution::Triggered
        && !resolution
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                ActionKind::CopyTargetSpell,
            ))
    {
        resolution.kind = ProgramKind::TriggerResolution;
    }
    Ok(resolution)
}

/// The checks of a program whose conditional instruction holds two complete
/// bodies. A branch obeys the rules of "if <condition>", and a decision in a
/// branch needs the engine to resume the whole program.
pub(super) fn admit_branches(
    lowering: &mut Lowering,
    body: &ir::Program,
    program: &mut Program,
) -> Lowered<()> {
    let mut waits = false;
    for operation in &program.operations {
        let vizier_rules::Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        else {
            continue;
        };
        for arm in [then_operations, else_operations] {
            if let Some(slot) = super::flow::unsupported_in_branch(arm) {
                return Err(lowering.refuse("Program", body, NodeCapability::Engine(slot)));
            }
            waits |= arm.iter().any(stages_in_branch);
        }
    }
    if waits && !vizier_rules::choice_prefix::staged_sequence(program) {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("decision within a sequence"),
        ));
    }
    resumable(
        lowering,
        body,
        program,
        Resolution::Spell,
        false,
        false,
        false,
    )?;
    resume::payments_resume(lowering, body, program, false)?;
    resume::tests_resume(lowering, body, program, false, false)?;
    resume::random_discard_resumes(lowering, body, program, false)
}

/// An action that the resolution suspends at and rebuilds by its place.
fn stages_in_branch(operation: &vizier_rules::Operation) -> bool {
    if let vizier_rules::Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations
            .iter()
            .chain(else_operations)
            .any(stages_in_branch);
    }
    matches!(operation, vizier_rules::Operation::ApplyAction { kind, .. }
        if vizier_rules::choice_prefix::stages(*kind))
        || matches!(operation, vizier_rules::Operation::ChooseOutsideCard { .. })
}

mod captures;
pub(super) mod entry_discard;
mod event_roles;
pub(super) mod replaced_event;
mod resume;
mod stack_copy;
use resume::{action_kinds, resumable};
pub(super) use resume::{delayed_waits, has_choice, unresumable};

mod library;
use library::{check_library_activation, has_preselected_library_choice};

/// A delayed program is planned as one complete effect list, which applies
/// its random discards before its draws and zone moves. A random discard
/// that follows one of them would choose from the hand before it, so the
/// body is refused.
pub(super) fn ordered(
    lowering: &mut Lowering,
    body: &ir::Program,
    program: &Program,
) -> Lowered<()> {
    resume::random_discard_resumes(lowering, body, program, true)
}

mod trigger_player;
use trigger_player::{bind_controller, observes_other_player};

/// The permission applies to this attacker only. Its reflexive trigger
/// resolves after the declaration, with the ordinary trigger bindings.
/// What exerting does can name targets, which the trigger's own announcement
/// chooses (rule 603.12).
fn exert_on_attack(ability: &ir::Ability) -> Option<(Option<&ir::Announcement>, &ir::Program)> {
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        changes,
    } = ability
    else {
        return None;
    };
    let [ir::Change::Rule(ir::RuleChange::MayExert(Some(exert)))] = changes.as_slice() else {
        return None;
    };
    if let ir::Operand::Program(body) = exert.as_ref() {
        return Some((None, body));
    }
    let ir::Operand::Ability(callback) = exert.as_ref() else {
        return None;
    };
    let ir::Ability::Spell { announcement, body } = callback.as_ref() else {
        return None;
    };
    Some((Some(announcement), body))
}

fn exert_trigger(
    lowering: &mut Lowering,
    printed: Option<&ir::Announcement>,
    program: &ir::Program,
) -> Lowered<NodeAbility> {
    let spec = trigger::spec(
        crate::TriggerEventKind::ExertedAsAttacker,
        crate::TriggerSubject::Source,
    );
    let mut trigger = NodeTrigger::single(spec, true);
    let untargeted = ir::Announcement {
        targets: vec![],
        modes: None,
    };
    let announcement = printed.unwrap_or(&untargeted);
    let frame = trigger_frame(
        lowering.host,
        Some(&mut trigger),
        true,
        true,
        announcement,
        program,
    );
    let mut body = lower_frame(lowering, frame, false, false, announcement, program)?;
    body.keyword_actions.insert("Exert");
    Ok(NodeAbility::Triggered(Box::new(NodeTriggered {
        condition: None,
        trigger,
        body,
        zones: None,
    })))
}

fn grouped_trigger(
    lowering: &mut Lowering,
    trigger: &Lowered<NodeTrigger>,
    ability: &ir::Ability,
) -> Option<Lowered<NodeAbility>> {
    super::combat_selection::lower(lowering, trigger, ability)
        .or_else(|| super::copy_tokens::attached(lowering, trigger, ability).map(Ok))
        .or_else(|| super::ordered_return::lower(lowering, trigger, ability).map(Ok))
}

/// Require the exact turn-player binding used by a per-permanent payment.
/// An event announcing a land play has a separate conditional payment path.
#[cfg(test)]
#[path = "frame/modal_weight_tests.rs"]
mod modal_weight_tests;

#[cfg(test)]
#[path = "frame/paid_mana_binding_tests.rs"]
mod paid_mana_binding_tests;

use event_frame::{TriggerFrameOptions, frame_by_role, supplies_defender, trigger_frame};

use mana_frame::{bind_mana_activation, mana_program_kind, snow_bonus_body};
use staged::check_activation_x;
