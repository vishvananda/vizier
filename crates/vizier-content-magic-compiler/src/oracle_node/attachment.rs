//! Owner of the objects attached to a permanent and what they give it:
//! abilities a static ability grants, Equip and the host an Aura or an
//! Equipment is attached to.
//!
//! An Equipment or Fortification is attached to a permanent (rule 301.5,
//! 301.6) and an Aura is (rule 303.4). A static ability may give the
//! attached permanent an ability (rule 113.3, 613.1f). The catalog stores
//! the granted ability as a companion of the static ability: a second
//! compiled ability whose ordinal counts down from `u32::MAX` by the
//! ordinal of the printed ability, and which the static ability's
//! contribution names. The companion is not part of the card's own
//! abilities. It exists for the permanent that has it.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, ContributionKind, Operation, Program, ProgramKind, ValueType};

use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::frame::{self, NodeAbility};
use super::group::{GroupKind, PartRole};
use crate::{EffectSpec, SourceDisplay, SourceToken, StaticPermanentSelector};
use vizier_content_magic::RulesTextToken;

/// All three steps refer to the same announced permanent. The
/// Equipment is chosen during resolution and is never another target.
pub(crate) fn equipment_steps(
    body: &ir::Program,
) -> Option<vizier_content_magic::optional_equipment_attachment::TargetEquipmentAttachment<'static>>
{
    use ir::{Condition, Instruction, ObjectFilter, ObjectRef, Operation};
    let (untap, steps) = match body.instructions.as_slice() {
        [
            Instruction::Effect {
                operation:
                    Operation::SetTapped {
                        objects,
                        tapped: false,
                    },
                ..
            },
            tail @ ..,
        ] if first_target(objects) => (true, tail),
        rest => (false, rest),
    };
    let [
        Instruction::Effect { operation, .. },
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object:
                        ObjectRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        },
                    filter: ObjectFilter::Subtype(subtype),
                },
            then,
            otherwise,
        },
    ] = steps
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() || !optional_attach(then) {
        return None;
    }
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
    ] = super::rampage::temporary_target_changes(operation)?
    else {
        return None;
    };
    Some(
        vizier_content_magic::optional_equipment_attachment::TargetEquipmentAttachment {
            power: *power,
            toughness: *toughness,
            subtype: super::vocabulary::creature_type_name(subtype)?,
            untap,
        },
    )
}

fn first_target(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::One(ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        })
    )
}

fn optional_attach(program: &ir::Program) -> bool {
    use ir::{
        Instruction, ObjectFilter as Filter, ObjectKind, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet,
    };
    use oracle_ir_grammar::model::mtg_types::SubType;
    let [
        Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = program.instructions.as_slice()
    else {
        return false;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::AttachChosen {
                    actor: PlayerSet::One(AbilityController),
                    attachments:
                        ObjectSet::Zone {
                            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                            kind: ObjectKind::Permanent,
                            filter: Filter::AllOf(filters),
                        },
                    count: ir::Count::Exactly(ir::Expr::Constant(1)),
                    hosts,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let equipment = |filter: &Filter| matches!(filter, Filter::Subtype(SubType::Equipment));
    let controlled = |filter: &Filter| {
        matches!(
            filter,
            Filter::ControlledBy(PlayerSet::One(AbilityController))
        )
    };
    first_target(hosts)
        && matches!(filters.as_slice(), [a, b] if equipment(a) && controlled(b) || equipment(b) && controlled(a))
}

pub(super) fn equipment_body(program: &ir::Program) -> Option<super::NodeBody> {
    let attachment = equipment_steps(program)?;
    Some(super::NodeBody {
        continuous: vec![
            crate::compiler_continuous_effect::captured_power_toughness_contribution(),
        ],
        ..super::NodeBody::from_program(attachment.program())
    })
}

/// Resolve one binary characteristic choice against the enchanted
/// creature. The locked host capture also covers a departed Aura.
pub(super) fn chosen_pump(
    lowering: &mut Lowering,
    program: &ir::Program,
) -> Option<Lowered<super::NodeBody>> {
    use ir::{
        Expr::ChosenPowerToughness,
        Instruction::Effect,
        Operation::{ChoosePowerToughness, CreateContinuousEffect},
    };
    if lowering.host_type() != Some(crate::PermanentType::Creature) {
        return None;
    }
    let [
        Effect {
            operation:
                ChoosePowerToughness {
                    options,
                    player: ir::PlayerRef::AbilityController,
                },
            result,
        },
        Effect {
            operation:
                CreateContinuousEffect {
                    source: ir::ObjectRef::Source,
                    affected:
                        ir::EffectSubjects::Objects(ir::ObjectSet::One(
                            ir::ObjectRef::AttachedToCurrentOrLastKnown(source),
                        )),
                    changes,
                    duration: ir::Duration::EndOfTurn,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Change::Pump {
            power:
                ChosenPowerToughness {
                    result: power,
                    toughness: false,
                },
            toughness:
                ChosenPowerToughness {
                    result: toughness,
                    toughness: true,
                },
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let [a, b] = options.as_slice() else {
        return None;
    };
    if !matches!(source.as_ref(), ir::ObjectRef::Source)
        || result.0 != power.0
        || result.0 != toughness.0
    {
        return None;
    }
    Some(pump_branches(lowering, [*a, *b]))
}

/// Both branches use the same host query and captures as a fixed pump.
/// Only their captured integers differ. Reserve the two decision registers
/// before emitting either branch, keeping the live parameters identical.
fn pump_branches(lowering: &mut Lowering, choices: [(i64, i64); 2]) -> Lowered<super::NodeBody> {
    use super::bindings::{Bindings, Resolution, Scope};
    use vizier_rules::Capability;
    let branch = |lowering: &mut Lowering, (power, toughness)| {
        let mut scope = Scope {
            resolution: Resolution::Activated,
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        scope.ability();
        let player = scope.controller();
        let options = scope.emitter.register(ValueType::DecisionOptionSet);
        scope.emitter.register(ValueType::Bool);
        super::operation::lower_operation(
            lowering,
            &mut scope,
            &ir::Operation::CreateContinuousEffect {
                source: ir::ObjectRef::Source,
                affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(
                    ir::ObjectRef::AttachedToCurrentOrLastKnown(Box::new(ir::ObjectRef::Source)),
                )),
                changes: vec![ir::Change::Pump {
                    power: ir::Expr::Constant(power),
                    toughness: ir::Expr::Constant(toughness),
                }],
                duration: ir::Duration::EndOfTurn,
                evaluation: ir::EffectEvaluation::Snapshot,
            },
        )?;
        let mut program = scope.emitter.finish(ProgramKind::Resolution);
        program.operations.pop();
        Ok::<_, super::context::Refused>((program, scope.continuous, player, options))
    };
    let (mut program, continuous, player, options) = branch(lowering, choices[0])?;
    let (other, _, _, _) = branch(lowering, choices[1])?;
    program
        .required_capabilities
        .extend([Capability::CandidateSelection, Capability::PlayerDecision]);
    program.operations = vizier_content_text::binary_choice::operations(
        player,
        options.index,
        0,
        [program.operations, other.operations],
    );
    program.operations.push(Operation::Return);
    Ok(super::NodeBody {
        continuous,
        ..super::NodeBody::from_program(program)
    })
}

/// What a static ability grants to the objects it affects: the selector
/// of those objects and the ability they have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaticGrant {
    pub selector: StaticPermanentSelector,
    /// Earlier grants that share this selector and printed line. Each
    /// contribution binds a separate companion.
    pub preceding: Vec<GrantedAbility>,
    pub granted: GrantedAbility,
    /// The condition of a grant the source gives itself, which its
    /// selector cannot state (rule 611.3a).
    pub condition: Option<crate::EffectCondition>,
}

/// A keyword ability supplies its own text. Otherwise the granting
/// instruction quotes the text of the ability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantedAbility {
    pub ability: NodeAbility,
    pub display: Option<SourceDisplay>,
    /// A keyword grant is printed without quotation marks.
    pub keyword: bool,
    /// This ability shares the quotation of the grant before it.
    pub joined: bool,
}

impl GrantedAbility {
    /// An attached blocking restriction is printed on the granting line.
    /// Its internal definition shares that line and has no quoted text.
    pub(crate) fn needs_quotation(&self) -> bool {
        !self.keyword
            && !self.joined
            && self.display.is_none()
            && !matches!(&self.ability, NodeAbility::Static(rule)
            if matches!(rule.program.operations.as_slice(), [
                vizier_rules::Operation::EmitRestriction {
                    kind: vizier_rules::RestrictionKind::CanBlockOnlyFlying, inputs
                },
                vizier_rules::Operation::Return,
            ] if inputs.is_empty()))
    }
}

/// The ability a static ability grants (rule 113.3). The granted ability
/// is lowered as it would be on a card of its own: "this creature" in its
/// text is the permanent that has it, which is its source.
///
/// Each grant has exactly one companion (rule 113.3). Simple keyword
/// grants with no program are a separate change.
pub fn lower_granted(lowering: &mut Lowering, granted: &ir::Ability) -> Lowered<GrantedAbility> {
    granted_ability(lowering, granted, false)
}

/// As `lower_granted`, for a static grant that gives each rule of one
/// quotation as an ability of its own (see `separate`).
pub fn lower_granted_rules(
    lowering: &mut Lowering,
    granted: &ir::Ability,
) -> Lowered<GrantedAbility> {
    granted_ability(lowering, granted, true)
}

/// The abilities of one grant: each static rule of a quotation that joins
/// several, such as "gets +1/+1 and has trample", or else the grant itself.
pub fn separate(granted: GrantedAbility) -> Vec<GrantedAbility> {
    let parts = super::group::printed_abilities(granted.ability.clone());
    if parts.len() < 2 {
        return vec![granted];
    }
    parts
        .into_iter()
        .enumerate()
        .map(|(index, ability)| GrantedAbility {
            ability,
            display: None,
            keyword: granted.keyword,
            joined: index > 0,
        })
        .gather()
}

/// Whether each rule of a joined quotation is one that the recipient is
/// asked for.
fn separable(ability: &NodeAbility) -> bool {
    let parts = super::group::printed_abilities(ability.clone());
    parts.len() > 1
        && parts.iter().all(|part| {
            matches!(part, NodeAbility::Static(node) if super::granted_static::is_read(node))
                || matches!(part, NodeAbility::Triggered(node) if granted_trigger_is_read(node))
                || matches!(part, NodeAbility::Replacement(node) if runs_as_it_enters(node))
        })
}

/// A granted trigger that waits for any of several events, as one ability
/// for each event (rules 113.3 and 603.2): the companion of a grant is one
/// definition, which waits for one event. A trigger whose observer keeps
/// state for the ability, such as a use limit, stays one.
fn each_event_apart(ability: NodeAbility) -> NodeAbility {
    let NodeAbility::Triggered(event) = &ability else {
        return ability;
    };
    let specs = || std::iter::once(&event.trigger.spec).chain(&event.trigger.alternatives);
    if event.trigger.alternatives.is_empty()
        || !specs().all(|spec| {
            matches!(
                spec.observation_condition,
                None | Some(
                    crate::TriggerObservationCondition::DamagedPermanent(_)
                        | crate::TriggerObservationCondition::DrawOrdinal(_)
                )
            )
        })
    {
        return ability;
    }
    let parts = specs()
        .map(|spec| {
            let mut one = event.clone();
            one.trigger.spec = spec.clone();
            one.trigger.alternatives.clear();
            super::group::part(NodeAbility::Triggered(one), PartRole::Printed)
        })
        .gather();
    super::group::printed_parts(parts)
}

fn granted_ability(
    lowering: &mut Lowering,
    granted: &ir::Ability,
    several: bool,
) -> Lowered<GrantedAbility> {
    if let Some(casting) = super::casting_grant::read(granted) {
        return Ok(super::casting_grant::ability(casting));
    }
    // These keyword abilities belong to the affected permanent, not the
    // source of the continuous effect. Their own owners validate operands.
    if let ir::Ability::Mechanic {
        mechanic:
            ir::Mechanic::Riot
            | ir::Mechanic::Outlast
            | ir::Mechanic::Unleash
            | ir::Mechanic::Bloodthirst
            | ir::Mechanic::BloodthirstX
            | ir::Mechanic::Modular,
        ..
    } = granted
    {
        let mut ability = frame::lower_ability(lowering, granted)?;
        // A keyword of several rules is granted as one ability for each
        // (see `separate`), and the recipient is asked for every one.
        if let NodeAbility::Group(group) = &ability
            && group.parts.len() > 1
        {
            ability = super::group::printed_parts(group.parts.clone());
            if !(several && separable(&ability)) {
                return Err(lowering.refuse(
                    "Ability",
                    granted,
                    NodeCapability::Engine("granted keyword of several rules"),
                ));
            }
        }
        return Ok(GrantedAbility {
            ability,
            display: None,
            keyword: true,
            joined: false,
        });
    }
    let ability = if let ir::Ability::Activated {
        origin: origin @ ir::ActivationOrigin::Ordinary,
        announcement,
        cost,
        limits,
        body,
    } = granted
        && lowering.host_type() == Some(crate::PermanentType::Creature)
        && announcement.targets.is_empty()
        && announcement.modes.is_none()
        && sacrifice_then_draw_for_granting_controller(body)
    {
        NodeAbility::Activated(super::NodeActivated {
            activation: super::activation::lower_activation(lowering, origin, cost, limits)?,
            body: super::NodeBody::from_program(
                crate::compiler_effects::granting_source_controller_sacrifice_draw::program(),
            ),
            mana_ability: false,
            keyword: None,
            equip: false,
        })
    } else {
        let previous =
            std::mem::replace(&mut lowering.origin, super::context::AbilityOrigin::Granted);
        let result = frame::lower_ability(lowering, granted);
        lowering.origin = previous;
        result?
    };
    // A keyword ability is not quoted text (rule 702.1), so its companion
    // has no quotation to attribute. The five keywords of `keyword_display`
    // keep their own attribution.
    let mut named = granted;
    // "Cycling" in a hand states its zone around the keyword ability.
    while let ir::Ability::WithPresentation { ability, .. }
    | ir::Ability::Scoped {
        ability,
        condition: None,
        ..
    } = named
    {
        named = ability;
    }
    let printed_display = keyword_display(&ability, named);
    let keyword = matches!(&ability, NodeAbility::Group(group)
        if matches!(group.keyword, "Rebound" | "Conspire" | "Split second")
            && group.parts.len() == 1)
        || matches!(&ability, NodeAbility::Group(group)
        if group.keyword == "Scavenge" && group.parts.len() == 1
            && matches!(group.parts[0].ability, NodeAbility::Activated(_)))
        || (printed_display.is_none()
            && matches!(
                named,
                ir::Ability::Mechanic { .. }
                    | ir::Ability::Keyword(..)
                    | ir::Ability::Activated {
                        origin: ir::ActivationOrigin::Equip
                            | ir::ActivationOrigin::Cycling { .. }
                            | ir::ActivationOrigin::Crew,
                        ..
                    }
            )
            // "Equip {1}" and "crew 1" lower to an activation or a group.
            // Neither is quoted.
            && matches!(ability, NodeAbility::Group(..) | NodeAbility::Activated(_))
            && read_from_recipient(&ability));
    let ability = if several {
        each_event_apart(ability)
    } else {
        ability
    };
    if !(keyword
        || printed_display.is_some()
        || read_from_recipient(&ability)
        || several && separable(&ability))
    {
        return Err(lowering.refuse(
            "Ability",
            granted,
            NodeCapability::Engine("granted static rule that the recipient is not asked for"),
        ));
    }
    let printed = printed_part(&ability).unwrap_or(&ability);
    if matches!(printed, NodeAbility::Triggered(triggered) if !each_instance_collected(triggered)) {
        return Err(lowering.refuse(
            "Ability",
            granted,
            NodeCapability::Slot("granted trigger instances"),
        ));
    }
    Ok(GrantedAbility {
        ability,
        display: printed_display,
        keyword,
        joined: false,
    })
}

/// The one ability a keyword's group gives its object: the printed part.
/// The other parts are the delayed abilities that part creates, which the
/// catalog links to it (rule 603.7). A face declaration belongs to a card,
/// so no permanent can gain it.
#[must_use]
pub fn printed_part(ability: &NodeAbility) -> Option<&NodeAbility> {
    let NodeAbility::Group(group) = ability else {
        return None;
    };
    if group.declaration.is_some()
        || !matches!(
            group.kind,
            GroupKind::Mechanic | GroupKind::Keyword | GroupKind::Cast
        )
    {
        return None;
    }
    let mut printed = group.parts.iter().filter(|part| {
        !matches!(
            part.role,
            PartRole::Scheduled | PartRole::ScheduledFollowup | PartRole::CreatedWatch(_)
        )
    });
    let (Some(part), None) = (printed.next(), printed.next()) else {
        return None;
    };
    (part.role == PartRole::Printed).then_some(&part.ability)
}

/// Whether a granted replacement puts counters on its permanent as that
/// enters, or asks for a number of them. Every entry path asks the entrant
/// for these abilities (rules 614.1c and 614.12).
fn runs_as_it_enters(node: &super::replacement::NodeReplacement) -> bool {
    node.entry_subtype.is_none()
        && node.tokens.is_empty()
        && (node
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::PutEntryCounters,
            ))
            || vizier_content_magic::decode_entry_stored_integer(&node.program)
                .is_ok_and(|choice| choice.is_some()))
}

/// The engine reads the activated and triggered abilities of an object from
/// its current abilities, so it runs one that a static ability grants as it
/// runs a printed one (rules 113.3 and 613.1f). The companion is one
/// definition: a trigger that waits for several events is not.
fn read_from_recipient(ability: &NodeAbility) -> bool {
    match ability {
        NodeAbility::Activated(..) => true,
        NodeAbility::Triggered(triggered) => triggered.trigger.alternatives.is_empty(),
        NodeAbility::Group(..) => printed_part(ability).is_some_and(|part| {
            !matches!(part, NodeAbility::Group(..)) && read_from_recipient(part)
        }),
        NodeAbility::Spell(..)
        | NodeAbility::DeckRule(_)
        | NodeAbility::Prototype
        | NodeAbility::Keyword(..)
        | NodeAbility::Enchant(..) => false,
        NodeAbility::Replacement(node) => runs_as_it_enters(node),
        NodeAbility::Static(node) => super::granted_static::is_read(node),
    }
}

/// Whether the engine reads a granted trigger from the current abilities of
/// its permanent. A grant by a static ability and a grant by a resolving
/// effect ask here (rule 613.1f).
pub(super) fn granted_trigger_is_read(triggered: &super::frame::NodeTriggered) -> bool {
    triggered.trigger.alternatives.is_empty() && each_instance_collected(triggered)
}

/// Whether the engine reads this trigger from the current abilities of a
/// permanent and makes one trigger for each instance (rules 113.2c and 603.2).
/// Two grants of another trigger would trigger once, or never.
fn each_instance_collected(triggered: &super::frame::NodeTriggered) -> bool {
    use crate::TriggerEventKind as Event;
    let collected = |event: Event| match event {
        Event::DayNightChanged
        | Event::EvidenceCollected
        | Event::LastCounterRemoved(_)
        | Event::CounterRemoved(_)
        | Event::CountersRemoved(_)
        | Event::AnyCountersRemoved
        | Event::CountersPlaced(_)
        | Event::AnyCountersPlaced
        | Event::CounterPlaced(_)
        | Event::RoomFullyUnlocked
        | Event::TurnsFaceUp
        | Event::Transforms
        | Event::PhasesIn
        | Event::PhasesOut
        | Event::Mutates
        | Event::Specializes
        | Event::AttractionVisited
        | Event::BecomesMonstrous
        | Event::ZoneChange
        | Event::SpellCast
        | Event::AbilityActivated
        | Event::Damage
        | Event::StepOrPhase
        | Event::StateTrigger
        | Event::CombatBlock
        | Event::PermanentTapped
        | Event::LandPlayed
        | Event::AttackersDeclared
        | Event::AttackerUnblocked
        | Event::BecomesBlocking
        | Event::BecomesBlocked
        | Event::BecomesUntapped
        | Event::LifeChange
        | Event::BecomesTarget
        | Event::ClassLevel(_)
        | Event::DrawCard
        | Event::EnlistedAsAttacker
        | Event::CreatureBlocks
        | Event::SpellCopied
        | Event::LifeGain
        | Event::PlayerAction(_)
        | Event::ObjectAct(_) => true,
        // These events belong to a resolving ability, a card outside the
        // battlefield or a printed face. An exert is one choice for each
        // creature, not one for each instance.
        Event::Reflexive
        | Event::FinishVoting
        | Event::MiracleRevealed
        | Event::RoomDoorUnlocked
        | Event::ControllerChanged
        | Event::BecomesPlotted
        | Event::ExertedAsAttacker
        | Event::SagaChapter(_)
        | Event::FinalChapterTriggered
        | Event::DungeonRoomEntered(_) => false,
    };
    let spec = &triggered.trigger.spec;
    // The turn begins with this count only for a printed trigger.
    let turn_start = triggered.trigger.captures.as_ref().is_some_and(|captures| {
        captures.contains(&crate::TriggerCapture::ActivePlayerUntappedLandsAtTurnStart)
    });
    !turn_start
        && std::iter::once(&spec.event)
            .chain(&spec.additional_events)
            .chain(
                triggered
                    .trigger
                    .alternatives
                    .iter()
                    .map(|alternative| &alternative.event),
            )
            .all(|event| collected(*event))
}

/// The attribution of the keywords whose companion names itself rather than
/// quoting the line: melee, and toxic, fabricate, frenzy and poisonous with
/// their printed number.
fn keyword_display(ability: &NodeAbility, granted: &ir::Ability) -> Option<SourceDisplay> {
    let NodeAbility::Group(group) = ability else {
        return None;
    };
    let ir::Ability::Mechanic {
        mechanic, amount, ..
    } = granted
    else {
        return None;
    };
    let [part] = group.parts.as_slice() else {
        return None;
    };
    let text = if matches!(mechanic, ir::Mechanic::Melee)
        && matches!(part.ability, NodeAbility::Triggered(..))
    {
        "Melee".to_owned()
    } else if matches!(
        mechanic,
        ir::Mechanic::Toxic
            | ir::Mechanic::Fabricate
            | ir::Mechanic::Frenzy
            | ir::Mechanic::Poisonous
    ) && matches!(
        part.ability,
        NodeAbility::Static(..) | NodeAbility::Triggered(..)
    ) && let Some(ir::Expr::Constant(amount)) = amount
    {
        format!("{} {amount}", group.keyword)
    } else {
        return None;
    };
    Some(SourceDisplay {
        tokens: vec![SourceToken::Fixed(RulesTextToken::Text(text))],
    })
}

/// The ordinal of the companion of the printed ability `ordinal`.
#[must_use]
pub fn companion_ordinal(ordinal: usize) -> u32 {
    u32::MAX
        .checked_sub(u32::try_from(ordinal).expect("ability ordinal fits u32"))
        .expect("companion ordinal")
}

/// The static ability's effect and program for the grant of the companion
/// `ordinal`: one contribution that names the companion, which the
/// affected objects gain while the static ability applies.
#[must_use]
pub fn grant_static(selector: StaticPermanentSelector, ordinal: u32) -> (EffectSpec, Program) {
    (
        EffectSpec::StaticGrantAbility {
            selector,
            granted_ability_ordinal: ordinal,
        },
        grant_program(ordinal),
    )
}

/// The typed contribution for granting a companion at a bound ordinal.
pub(super) fn grant_program(ordinal: u32) -> Program {
    let mut emitter = Emitter::default();
    let companion = emitter.constant(i64::from(ordinal));
    let only_if_absent = emitter.register(ValueType::Bool);
    emitter.push(Operation::ConstBool {
        out: only_if_absent,
        value: false,
    });
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::GrantAbility,
        inputs: vec![companion, only_if_absent],
    });
    emitter.finish(ProgramKind::ContinuousContribution)
}

/// The text of the granted ability: what the printed text quotes. `None`
/// when the text does not quote one.
#[must_use]
pub fn granted_display(display: &SourceDisplay) -> Option<SourceDisplay> {
    granted_displays(display).into_iter().next()
}

/// Extract each quoted ability separately, preserving attributed tokens.
pub(crate) fn granted_displays(display: &SourceDisplay) -> Vec<SourceDisplay> {
    quoted_displays(display, '"')
}

pub(super) fn inner_display(display: &SourceDisplay, index: usize) -> Option<SourceDisplay> {
    quoted_displays(display, '\'').into_iter().nth(index)
}

fn quoted_displays(display: &SourceDisplay, delimiter: char) -> Vec<SourceDisplay> {
    let mut result = Vec::new();
    let mut current = Vec::new();
    let mut inside = false;
    for token in &display.tokens {
        if let SourceToken::Fixed(RulesTextToken::Text(text)) = token {
            for (index, part) in text.split(delimiter).enumerate() {
                if index > 0 {
                    if inside {
                        if current.is_empty() {
                            return Vec::new();
                        }
                        result.push(SourceDisplay {
                            tokens: std::mem::take(&mut current),
                        });
                    }
                    inside = !inside;
                }
                if inside && !part.is_empty() {
                    current.push(SourceToken::Fixed(RulesTextToken::Text(part.to_owned())));
                }
            }
        } else if inside {
            current.push(token.clone());
        }
    }
    if inside { Vec::new() } else { result }
}

/// Equip (rule 702.6a): "[Cost]: Attach this permanent to target creature
/// you control. Activate only as a sorcery." A quality narrows the creature
/// (rule 702.6c). The general owners lower the cost, the limits and the
/// announced target. This owner checks that the body attaches the source
/// and nothing else, and states the creature requirement that every quality
/// carries. The activation carries the equip mark.
pub fn equip(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    body: &mut super::frame::NodeBody,
) -> Lowered<()> {
    let attaches = body.program == attach_program()
        && body.modes.is_none()
        && body.continuous.is_empty()
        && body.tokens.is_empty();
    if !attaches {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("equip body")));
    }
    let Some(target) = equip_creature(&body.targets) else {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("equip target")));
    };
    body.targets = vec![target];
    Ok(())
}

/// One announced creature that its controller controls, with the printed
/// quality (rule 702.6c). The unqualified form is the catalog's fixed
/// creature target. "Equip planeswalker" (rule 702.6e) attaches to a
/// planeswalker as though it were a creature, which the engine's attachment
/// rule does not do, so it has no target here. The work is linear in the
/// size of the printed filter.
pub(super) fn equip_creature(targets: &[crate::TargetSpec]) -> Option<crate::TargetSpec> {
    use crate::{PermanentType, TargetChooser, TargetSpecPredicate, TargetSpecPredicateInput};
    use vizier_rules::ObjectPredicate;
    let [target] = targets else {
        return None;
    };
    let TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate,
        inputs,
    } = &target.predicate
    else {
        return None;
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != TargetChooser::AbilityController
    {
        return None;
    }
    let mut parts = Vec::new();
    conjuncts(predicate, &mut parts);
    let creature = PermanentType::Creature.runtime_bit();
    let planeswalker = PermanentType::Planeswalker.runtime_bit();
    let is_creature = |part: &&ObjectPredicate| matches!(part, ObjectPredicate::CardTypes(mask) if *mask == creature);
    let is_yours = |part: &&ObjectPredicate| {
        matches!(part, ObjectPredicate::ControlledBy(input)
            if inputs.get(usize::from(*input)) == Some(&TargetSpecPredicateInput::Controller))
    };
    if !parts.iter().any(is_yours)
        || parts.iter().any(
            |part| matches!(part, ObjectPredicate::CardTypes(mask) if mask & planeswalker != 0),
        )
    {
        return None;
    }
    if parts.iter().all(|part| is_creature(part) || is_yours(part)) {
        return Some(equip_target());
    }
    let mut qualified = target.clone();
    if !parts.iter().any(is_creature) {
        qualified.predicate = TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: ObjectPredicate::All(vec![
                ObjectPredicate::CardTypes(creature),
                predicate.clone(),
            ]),
            inputs: inputs.clone(),
        };
    }
    Some(qualified)
}

/// The atoms and unions that a conjunction requires, through its nesting.
fn conjuncts<'a>(
    predicate: &'a vizier_rules::ObjectPredicate,
    parts: &mut Vec<&'a vizier_rules::ObjectPredicate>,
) {
    if let vizier_rules::ObjectPredicate::All(members) = predicate {
        for member in members {
            conjuncts(member, parts);
        }
    } else {
        parts.push(predicate);
    }
}

/// The permanent the ability's source is attached to (rule 301.5, 303.4):
/// "enchanted creature", "equipped creature". The host is read as the
/// ability's body performs the instruction (rule 608.2h). When the source
/// has left the battlefield, the source object is its last-known
/// information, so the host is the permanent it was attached to as it
/// left; a source that was not attached names no host and the instruction
/// does nothing. Only the ability's own source is attached.
pub fn attached_host(
    lowering: &mut Lowering,
    scope: &mut super::bindings::Scope,
    object: &ir::ObjectRef,
    attachment: &ir::ObjectRef,
) -> Lowered<vizier_rules::Register> {
    let host = attached_host_object(lowering, scope, object, attachment)?;
    Ok(super::objects::as_target(scope, host))
}

/// A live attachment reference must not recover a departed source's LKI.
/// The source guard is in the prelude, so it only guards a whole effect.
pub(super) fn current_host(
    lowering: &mut Lowering,
    scope: &mut super::bindings::Scope,
    object: &ir::ObjectRef,
    attachment: &ir::ObjectRef,
) -> Lowered<vizier_rules::Register> {
    // A mode reads the attachment at resolution, with last known information
    // if the source left (rule 608.2h).
    let mode = scope.triggered_mode || scope.activated_mode;
    if (mode || scope.bindings.source_departed()) && matches!(attachment, ir::ObjectRef::Source) {
        scope.uses_attached_object |= mode && !scope.bindings.source_departed();
        return attached_host(lowering, scope, object, attachment);
    }
    // A static value or a live condition reads the host that the source has
    // at that moment.
    if (scope.static_value || scope.live_condition) && matches!(attachment, ir::ObjectRef::Source) {
        let host = attached_host_object(lowering, scope, object, attachment)?;
        scope.reads_attached_value |= scope.static_value;
        return Ok(super::objects::as_target(scope, host));
    }
    let gap = if !matches!(attachment, ir::ObjectRef::Source) {
        Some("attached permanent of an object that is not the source")
    } else if scope.extent != super::bindings::Extent::Whole {
        Some("attached permanent of the source after an earlier step")
    } else if scope.resolution == super::bindings::Resolution::Other {
        // The grammar leaves a reference inside a body without a frame
        // live, without the view of its last known information.
        Some("attached permanent of the source in a mode or a static value")
    } else {
        None
    };
    if let Some(gap) = gap {
        return Err(lowering.refuse("ObjectRef", object, NodeCapability::Engine(gap)));
    }
    let source = scope.source().ok_or_else(|| {
        lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("attachment of a source that left"),
        )
    })?;
    scope.emitter.require(vizier_rules::Capability::StateQuery);
    let source_object = scope.emitter.register(ValueType::Object);
    scope.emitter.push(Operation::Query {
        out: source_object,
        kind: vizier_rules::QueryKind::TargetObject,
        inputs: vec![source],
    });
    let host = scope.emitter.register(ValueType::Object);
    scope.emitter.push(Operation::Query {
        out: host,
        kind: vizier_rules::QueryKind::AttachedObject,
        inputs: vec![source_object],
    });
    Ok(super::objects::as_target(scope, host))
}

/// The host that a filter compares a candidate with, as a set of at most
/// one: a source that is attached to nothing names no candidate, and the
/// other parts of the filter still do (rule 609.3).
pub(super) fn attached_host_set(
    lowering: &mut Lowering,
    scope: &mut super::bindings::Scope,
    object: &ir::ObjectRef,
    attachment: &ir::ObjectRef,
) -> Lowered<vizier_rules::Register> {
    let kind = vizier_rules::QueryKind::AttachedObjects;
    host_query(
        lowering,
        scope,
        object,
        attachment,
        (kind, ValueType::ObjectSet),
    )
}

/// The same host as an object value for actions that consume objects.
pub(super) fn attached_host_object(
    lowering: &mut Lowering,
    scope: &mut super::bindings::Scope,
    object: &ir::ObjectRef,
    attachment: &ir::ObjectRef,
) -> Lowered<vizier_rules::Register> {
    let kind = vizier_rules::QueryKind::AttachedObject;
    host_query(
        lowering,
        scope,
        object,
        attachment,
        (kind, ValueType::Object),
    )
}

fn host_query(
    lowering: &mut Lowering,
    scope: &mut super::bindings::Scope,
    object: &ir::ObjectRef,
    attachment: &ir::ObjectRef,
    (kind, value): (vizier_rules::QueryKind, ValueType),
) -> Lowered<vizier_rules::Register> {
    if !matches!(attachment, ir::ObjectRef::Source) {
        return Err(lowering.refuse("ObjectRef", object, NodeCapability::Slot("attachment")));
    }
    // After the source left, its last known information names the host that
    // it had (rules 603.10a and 608.2h).
    let Some(source) = scope
        .source_object()
        .or_else(|| scope.bindings.departed_subject(&mut scope.emitter))
    else {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("last known host of a source that this body does not keep"),
        ));
    };
    scope.emitter.require(vizier_rules::Capability::StateQuery);
    let host = scope.emitter.register(value);
    scope.emitter.push(Operation::Query {
        out: host,
        kind,
        inputs: vec![source],
    });
    Ok(host)
}

/// The resolution of Equip: validate the announced creature and attach the
/// source to it (rules 701.3a and 702.6a).
#[must_use]
pub fn attach_program() -> Program {
    use std::collections::BTreeSet;
    use vizier_rules::{ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Register};
    let target = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::AttachSourceToTarget),
            Capability::TargetValidation,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::AttachSourceToTarget,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// The unqualified target of Equip: one creature the ability's controller
/// controls (rule 702.6a).
#[must_use]
pub fn equip_target() -> crate::TargetSpec {
    use crate::{
        PermanentType, TargetChooser, TargetCountBinding, TargetSpecControllerRelation,
        TargetSpecOwnerRelation, TargetSpecPredicate,
    };
    crate::TargetSpec {
        count_binding: TargetCountBinding::Fixed,
        minimum: 1,
        maximum: 1,
        predicate: TargetSpecPredicate::PermanentCharacteristics {
            required_types: vec![PermanentType::Creature],
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
            required_keywords: Vec::new(),
            required_colors: Vec::new(),
            excluded_types: Vec::new(),
            excluded_colors: Vec::new(),
            excluded_supertypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            controller: TargetSpecControllerRelation::SourceController,
            owner: TargetSpecOwnerRelation::Any,
            nontoken: false,
            attacking: None,
            exclude_source: false,
            comparisons: Vec::new(),
        },
        distinct: true,
        chooser: TargetChooser::AbilityController,
    }
}

pub(super) fn trigger_body(
    lowering: &Lowering,
    trigger: &mut super::NodeTrigger,
    body: &ir::Program,
) -> Option<super::NodeBody> {
    if trigger.spec
        == crate::ability_spec::step_trigger_spec(
            crate::TriggerStep::End,
            crate::TriggerControllerScope::SourceController,
            crate::SourceTapCondition::Any,
        )
        && trigger.alternatives.is_empty()
        && trigger.captures.is_none()
        && let [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::DealDamage {
                        source: ir::ObjectRef::Source,
                        recipients: ir::Recipients::Players(players),
                        amount: ir::Expr::Constant(amount @ 1..),
                        preventable: true,
                        rider: None,
                        additional,
                    },
                ..
            },
        ] = body.instructions.as_slice()
        && additional.is_empty()
        && let ir::PlayerSet::One(ir::PlayerRef::ControllerOf(host)) = players
        && let ir::ObjectRef::AttachedToCurrentOrLastKnown(aura) = host.as_ref()
        && matches!(aura.as_ref(), ir::ObjectRef::Source)
    {
        // The end step belongs to the Aura's controller. The host's
        // controller is read from the object reference at resolution,
        // including its last known information (608.2h).
        trigger.spec.subject = crate::TriggerSubject::AttachedObject;
        return Some(super::NodeBody::from_program(
            crate::compiler_effects::player_effect_trigger(
                *amount,
                true,
                vizier_rules::ProposalKind::Damage,
            ),
        ));
    }
    if trigger.spec.subject != crate::TriggerSubject::AttachedObject
        || !trigger.alternatives.is_empty()
        || trigger.captures.is_some()
    {
        return None;
    }
    if trigger.spec.event == crate::TriggerEventKind::StepOrPhase
        && trigger.spec.step == Some(crate::TriggerStep::Upkeep)
        && let Some(branch) = revealed_land_branch(body)
    {
        trigger.spec.controller_scope = crate::TriggerControllerScope::AttachedController;
        trigger.captures = Some(vec![crate::TriggerCapture::StepAttachedObject]);
        return Some(branch);
    }
    if trigger.spec.event == crate::TriggerEventKind::StepOrPhase
        && trigger.spec.step == Some(crate::TriggerStep::End)
        && let [
            ir::Instruction::If {
                condition,
                then,
                otherwise,
            },
        ] = body.instructions.as_slice()
        && otherwise.instructions.is_empty()
        && super::turn_history::observed_did_not_attack(condition)
        && destroys_subject(then)
    {
        // ObjectRef::EventSubject denotes the permanent named through its
        // controller in a turn event. Use that same incarnation for both
        // the history query and destruction, even if the Aura has moved.
        trigger.spec.controller_scope = crate::TriggerControllerScope::AttachedController;
        trigger.captures = Some(vec![crate::TriggerCapture::StepAttachedObject]);
        return Some(super::NodeBody::from_program(
            vizier_content_magic::attached_destroy_damage_program::destroy_subject_if_it_did_not_attack(),
        ));
    }
    if trigger.spec.event == crate::TriggerEventKind::StepOrPhase
        && trigger.spec.step == Some(crate::TriggerStep::Upkeep)
        && super::object_payments::attached_discard(body).is_some()
    {
        trigger.spec.controller_scope = crate::TriggerControllerScope::AttachedController;
        return Some(of_step_player(
            vizier_content_magic::attached_upkeep_discard::program(),
        ));
    }
    if trigger.spec.event == crate::TriggerEventKind::StepOrPhase
        && trigger.spec.step == Some(crate::TriggerStep::End)
        && let [
            ir::Instruction::If {
                condition: ir::Condition::Not(test),
                then,
                otherwise,
            },
        ] = body.instructions.as_slice()
        && otherwise.instructions.is_empty()
        && super::turn_history::attacked_this_turn(test)
        && let [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::DealDamage {
                        source: ir::ObjectRef::Source,
                        recipients:
                            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::EventSubject)),
                        amount: ir::Expr::Constant(amount @ 1..),
                        preventable: true,
                        rider: None,
                        additional,
                    },
                ..
            },
        ] = then.instructions.as_slice()
        && additional.is_empty()
    {
        // Bind both the active player and the host at observation. Only the
        // attack history is read when the trigger resolves (603.3, 608.2).
        trigger.spec.controller_scope = crate::TriggerControllerScope::AttachedController;
        trigger.captures = Some(vec![crate::TriggerCapture::StepAttachedObject]);
        let effect = crate::compiler_effects::attached_player_effect_trigger(
            *amount,
            vizier_rules::ProposalKind::Damage,
        );
        let subject = effect.parameters[1];
        return Some(of_step_player(
            vizier_content_magic::attached_destroy_damage_program::if_subject_did_not_attack(
                effect,
                subject,
                vizier_rules::Register::new(3, vizier_rules::ValueType::Bool),
            ),
        ));
    }
    super::aura_return::lower(lowering, trigger, body)
}

/// Read the granting object's controller before sacrificing it. The
/// controller of the activated ability can be a different player.
pub(crate) fn sacrifice_then_draw_for_granting_controller(body: &ir::Program) -> bool {
    use ir::{Expr, Instruction::Effect, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet};
    matches!(body.instructions.as_slice(), [
        Effect { operation: Operation::Sacrifice {
            choose: None,
            objects: ObjectSet::One(ObjectRef::GrantingObject),
            players: PlayerSet::One(PlayerRef::ControllerOf(sacrifice)),
        }, .. },
        Effect { operation: Operation::Draw {
            amount: Expr::Constant(1),
            players: PlayerSet::One(PlayerRef::ControllerOf(draw)),
        }, .. },
    ] if matches!(sacrifice.as_ref(), ObjectRef::GrantingObject)
        && matches!(draw.as_ref(), ObjectRef::GrantingObject))
}

fn destroys_subject(body: &ir::Program) -> bool {
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::Destroy {
                objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
                regeneration: true
            },
            ..
        }]
    )
}

// The turn event supplies both the active player and the permanent whose
// controller began upkeep. A later change of attachment cannot redirect it.
fn revealed_land_branch(body: &ir::Program) -> Option<super::NodeBody> {
    let mut instructions = body.instructions.iter();
    let ir::Instruction::Effect {
        operation: ir::Operation::Reveal { objects },
        result,
    } = instructions.next()?
    else {
        return None;
    };
    let (ir::PlayerRef::EventSubject, 1) = super::objects::prefix(objects).ok()? else {
        return None;
    };
    let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instructions.next()?
    else {
        return None;
    };
    if instructions.next().is_some()
        || observed_land(condition)? != result.0
        || !destroys_subject(then)
    {
        return None;
    }
    let (power, toughness) = temporary_subject_pump(otherwise)?;
    Some(super::NodeBody {
        continuous: vec![
            crate::compiler_continuous_effect::captured_power_toughness_contribution(),
        ],
        ..of_step_player(
            vizier_content_magic::attached_trigger_programs::reveal_land_or_modify(
                power, toughness,
            ),
        )
    })
}

/// The body of a fixed program of a step trigger whose one player input is
/// the player of the step. The frame must leave that input unbound, so that
/// the engine gives it the observed player and not "you" (rule 109.5).
fn of_step_player(program: Program) -> super::NodeBody {
    let event_player = program
        .parameters
        .iter()
        .copied()
        .find(|parameter| parameter.value_type == ValueType::Player);
    super::NodeBody {
        event_player,
        ..super::NodeBody::from_program(program)
    }
}

fn observed_land(condition: &ir::Condition) -> Option<u32> {
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    super::objects::observed_type(objects, |kind| {
        matches!(kind, oracle_ir_grammar::model::mtg_types::CardType::Land)
    })
}

fn temporary_subject_pump(program: &ir::Program) -> Option<(i64, i64)> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateContinuousEffect {
                    source: ir::ObjectRef::Source,
                    affected:
                        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject)),
                    evaluation: ir::EffectEvaluation::Snapshot,
                    duration: ir::Duration::EndOfTurn,
                    changes,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    Some((*power, *toughness))
}

#[test]
fn paroxysm_binds_land_test_and_pump_to_the_observation() {
    let mut syntax:serde_json::Value = serde_json::from_str(r#"{"instructions":[{"args":{"operation":{"args":{"objects":{"args":{"count":{"args":1,"kind":"Constant"},"from":"Top","objects":{"args":{"filter":{"kind":"Any"},"kind":"Card","scope":{"Players":{"players":{"args":{"kind":"EventSubject"},"kind":"One"},"zone":"Library"}}},"kind":"Zone"}},"kind":"Take"}},"kind":"Reveal"},"result":0},"kind":"Effect"},{"args":{"condition":{"args":{"left":{"args":{"args":{"filter":{"args":"Land","kind":"CardType"},"objects":{"args":0,"kind":"Observed"}},"kind":"Matching"},"kind":"CountObjects"},"test":{"args":{"comparison":"GreaterOrEqual","value":{"args":1,"kind":"Constant"}},"kind":"Compare"}},"kind":"Compare"},"otherwise":{"instructions":[{"args":{"operation":{"args":{"affected":{"Objects":{"args":{"kind":"EventSubject"},"kind":"One"}},"changes":[{"args":{"power":{"args":3,"kind":"Constant"},"toughness":{"args":3,"kind":"Constant"}},"kind":"Pump"}],"duration":"EndOfTurn","evaluation":"Snapshot","source":{"kind":"Source"}},"kind":"CreateContinuousEffect"},"result":4294967294},"kind":"Effect"}]},"then":{"instructions":[{"args":{"operation":{"args":{"objects":{"args":{"kind":"EventSubject"},"kind":"One"},"regeneration":true},"kind":"Destroy"},"result":4294967295},"kind":"Effect"}]}},"kind":"If"}]}"#).unwrap();
    let lower = |syntax: &serde_json::Value| {
        revealed_land_branch(&serde_json::from_value(syntax.clone()).unwrap())
    };
    assert_eq!(
        lower(&syntax).unwrap().program,
        vizier_content_magic::attached_trigger_programs::reveal_land_or_modify(3, 3)
    );
    syntax["instructions"][0]["args"]["result"] = serde_json::json!(4);
    assert!(lower(&syntax).is_none());
    syntax["instructions"][1]["args"]["condition"]["args"]["left"]["args"]["args"]["objects"]["args"] =
        serde_json::json!(4);
    assert!(lower(&syntax).is_some());
    for (operand, value) in [
        (
            "/instructions/0/args/operation/args/objects/args/objects/args/scope/Players/players/args/kind",
            "AbilityController",
        ),
        (
            "/instructions/1/args/condition/args/left/args/args/filter/args",
            "Creature",
        ),
        (
            "/instructions/1/args/then/instructions/0/args/operation/args/objects/args/kind",
            "Source",
        ),
        (
            "/instructions/1/args/otherwise/instructions/0/args/operation/args/affected/Objects/args/kind",
            "Source",
        ),
    ] {
        let mut changed = syntax.clone();
        *changed.pointer_mut(operand).unwrap() = serde_json::json!(value);
        assert!(lower(&changed).is_none(), "{operand}");
    }
}

/// Connect independently lowered return operands to the deployed procedure.
pub(super) fn reincarnation_trigger(
    lowering: &Lowering,
    trigger: &mut super::NodeTrigger,
    body: &ir::Program,
) -> Option<super::NodeBody> {
    use crate::{
        AbilityZone, PermanentType, TriggerCapture, TriggerControllerScope, TriggerEventKind,
        TriggerSubject,
    };
    if lowering.host_type() != Some(PermanentType::Creature)
        || trigger.spec.event != TriggerEventKind::ZoneChange
        || trigger.spec.subject != TriggerSubject::AttachedObject
        || trigger.spec.from_zone != Some(AbilityZone::Battlefield)
        || trigger.spec.to_zone != Some(AbilityZone::Graveyard)
        || !trigger.alternatives.is_empty()
        || trigger.captures.is_some()
        || trigger.optional_resolution
    {
        return None;
    }
    let mut expected =
        super::trigger::spec(TriggerEventKind::ZoneChange, TriggerSubject::AttachedObject);
    expected.from_zone = Some(AbilityZone::Battlefield);
    expected.to_zone = Some(AbilityZone::Graveyard);
    expected.object_filter = Some(crate::TargetSpecPredicate::PermanentTypes(vec![
        PermanentType::Creature,
    ]));
    if trigger.spec != expected {
        return None;
    }
    let damage = super::body::aura_return_damage(body)?;
    trigger.spec.zone_change_reason = crate::ZoneChangeReasonFilter::DiesOrExiled;
    trigger.captures = Some(vec![TriggerCapture::ZoneChangePredecessor]);
    let mut spec = super::trigger::spec(TriggerEventKind::StepOrPhase, TriggerSubject::Any);
    spec.step = Some(crate::TriggerStep::Upkeep);
    spec.controller_scope = TriggerControllerScope::ChosenPlayer;
    let companion = super::group::triggered(
        spec,
        vec![AbilityZone::Battlefield],
        crate::compiler_effects::player_effect_trigger(
            damage,
            false,
            vizier_rules::ProposalKind::Damage,
        ),
    );
    let mut body =
        super::NodeBody::from_program(vizier_content_magic::aura_reincarnation::program(0));
    body.scheduled = Some(Box::new(super::group::part(
        companion,
        super::group::PartRole::ArrivalGrantCompanion,
    )));
    Some(body)
}

/// "Each Equipment attached to it" in a resolving instruction, where "it" is
/// the source, or "all Equipment that were attached to it", where "it" is a
/// target or the creature that died. The attachments are those of that object
/// as it is, or as it last existed if it left (rule 608.2h). The engine gives
/// the candidates, and the rest of the filter reads each one, also one that
/// left with its host. `None` is another set, or a set that a static ability or
/// a condition reads now.
///
/// Work: one pass over the relations, then one over the attachments.
pub(super) fn of_source(
    lowering: &mut Lowering,
    scope: &mut super::bindings::Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<super::objects::Objects>> {
    let (objects, matching) = if let ir::ObjectSet::Matching { objects, filter } = objects {
        (objects.as_ref(), Some(filter))
    } else {
        (objects, None)
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent | ir::ObjectKind::Any,
        filter,
    } = objects
    else {
        return None;
    };
    if scope.static_value
        || scope.live_condition
        || scope.resolution == super::bindings::Resolution::Other
    {
        return None;
    }
    let parts: Vec<&ir::ObjectFilter> = std::iter::once(filter)
        .chain(matching)
        .flat_map(|filter| {
            if let ir::ObjectFilter::AllOf(parts) = filter {
                parts.as_slice()
            } else {
                std::slice::from_ref(filter)
            }
        })
        .collect();
    let mut hosts = parts.iter().filter_map(|part| Host::named(part));
    let (Some(host), None) = (hosts.next(), hosts.next()) else {
        return None;
    };
    // A described set of the source's attachments is read with its pool.
    if matching.is_some() && matches!(host, Host::Source) {
        return None;
    }
    let rest: Vec<_> = parts
        .iter()
        .filter(|part| Host::named(part).is_none())
        .map(|part| (*part).clone())
        .gather();
    // Only what a departed attachment keeps can be asked of it.
    if !rest.iter().all(printed) {
        return None;
    }
    let host = host.register(scope)?;
    Some((|| {
        let filter = lowering.field("filter", |lowering| {
            super::filter::lower_performed(lowering, scope, &ir::ObjectFilter::AllOf(rest.clone()))
        })?;
        let tag = scope
            .emitter
            .constant(vizier_rules::ObjectRelationKind::Attachments.runtime_tag());
        let candidates = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out: candidates,
            selector: vizier_rules::SelectorKind::RelatedObjectsOfObject,
            inputs: vec![host, tag],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        });
        let selected = if rest.is_empty() {
            candidates
        } else {
            super::objects::select_matching(
                lowering,
                scope,
                candidates,
                vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                filter,
            )?
        };
        Ok(super::objects::Objects::Set(
            selected,
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        ))
    })())
}

/// The object whose attachments a set names.
enum Host<'a> {
    Source,
    Target(u16, u16),
    Event(&'a ir::ObjectRef),
}

impl<'a> Host<'a> {
    fn named(part: &'a ir::ObjectFilter) -> Option<Self> {
        if matches!(part, ir::ObjectFilter::AttachedTo(host)
            if matches!(host.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))
        {
            return Some(Self::Source);
        }
        // "Attached to that creature" of a block names the other creature of
        // the pair, which can have left the battlefield (rule 608.2h).
        if let ir::ObjectFilter::AttachedTo(host) = part
            && let ir::ObjectFilter::SameObject(object @ ir::ObjectRef::BlockPair(..)) =
                host.as_ref()
        {
            return Some(Self::Event(object));
        }
        let ir::ObjectFilter::WasAttachedTo(object) = part else {
            return None;
        };
        if let ir::ObjectRef::Target { slot, index } = object {
            return Some(Self::Target(slot.0, *index));
        }
        matches!(object, ir::ObjectRef::EventSubject).then_some(Self::Event(object))
    }

    fn register(&self, scope: &mut super::bindings::Scope) -> Option<vizier_rules::Register> {
        match self {
            Self::Source => scope.bindings.source_characteristics(&mut scope.emitter),
            Self::Target(slot, index) => {
                let target = scope.bindings.target(*slot, *index)?;
                Some(super::object_condition::target_information(
                    scope,
                    target.register,
                ))
            }
            Self::Event(ir::ObjectRef::BlockPair(role)) => {
                super::object_refs::pair_object(scope, role)
            }
            Self::Event(object) => super::object_refs::event_object(scope, object),
        }
    }
}

/// Whether a test reads only types, subtypes and the controller, which last
/// known information keeps.
fn printed(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(parts) | ir::ObjectFilter::AnyOf(parts) = filter {
        parts.iter().all(printed)
    } else {
        matches!(
            filter,
            ir::ObjectFilter::CardType(_)
                | ir::ObjectFilter::Subtype(_)
                | ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
        )
    }
}
