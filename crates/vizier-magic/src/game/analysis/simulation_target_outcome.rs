//! What an open target decision's ability does to each target, read from its
//! compiled program rather than from a list of cards. A group's target is
//! followed through the resolution program, into the continuous effect it
//! locks the target into, or, for an Aura, into the contributions to the
//! object it enchants. Only effects whose direction is plain are named;
//! everything else, and any mixture, is `Either`.

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{
    AbilityDefinition, AbilityKind, DefinitionCatalog, StaticObjectRelation, TargetChooser,
};
use vizier_rules::{ActionKind, ContributionKind, Operation, ProposalKind, RegionKind};

use crate::game::MagicEngine;
use crate::game::in_flight::{InFlightStage, InFlightSubject};

/// What an ability does to what it targets, for the target's controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TargetOutcome {
    Harms,
    Helps,
    Either,
}

/// The outcome of each group of the open target decision, by group id; empty
/// when no target decision is open or its ability is modal.
pub(super) fn target_outcomes(engine: &MagicEngine) -> BTreeMap<u32, TargetOutcome> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return BTreeMap::new();
    };
    let InFlightStage::Targets { groups, .. } = &cursor.stage else {
        return BTreeMap::new();
    };
    target_outcomes_for_subject(engine, cursor.decision_player, cursor.subject, groups)
}

/// The outcome of each group of `subject` from `player`'s view, without
/// requiring an open `in_flight` target decision.
pub(super) fn target_outcomes_for_subject(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    subject: InFlightSubject,
    groups: &[crate::PendingTargetGroup],
) -> BTreeMap<u32, TargetOutcome> {
    let Some(ability) = engine.ability_for_subject(subject) else {
        return BTreeMap::new();
    };
    if ability.mode_choice.is_some() {
        return BTreeMap::new();
    }
    let catalog = engine.pack.catalog();
    let auras = match subject {
        InFlightSubject::Cast(object) => engine
            .card_definition(object)
            .map(|card| card_abilities(&engine.pack, card))
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let board = Board::read(engine, player);
    groups
        .iter()
        .map(|group| {
            let outcome = match group_outcome(catalog, ability, &auras, group.id) {
                // Growing a creature is wasted on an opponent's only while
                // nothing on the board cares how big a creature is.
                TargetOutcome::Helps if board.size_matters => TargetOutcome::Either,
                // Harming one's own object is wasted only while nothing of
                // one's own triggers on it leaving or being damaged.
                TargetOutcome::Harms if board.harm_triggers => TargetOutcome::Either,
                outcome => outcome,
            };
            (group.id, outcome)
        })
        .collect()
}

/// What the cards `player` can see say about when a plain direction is not.
struct Board {
    /// A card reads a creature's power or toughness against a threshold: a
    /// Meekstone, or a spell that destroys only a creature of some size.
    size_matters: bool,
    /// A permanent of `player`'s triggers on leaving the battlefield or on
    /// damage.
    harm_triggers: bool,
}

impl Board {
    fn read(engine: &MagicEngine, player: vizier_core::PlayerId) -> Self {
        use crate::state::ZoneKind;
        let query = engine.rules_query();
        let mut board = Self {
            size_matters: false,
            harm_triggers: false,
        };
        let battlefield = query.objects_in(query.location(ZoneKind::Battlefield, None));
        let stack = query.objects_in(query.location(ZoneKind::Stack, None));
        let hand = query
            .optional_location(ZoneKind::Hand, Some(player))
            .map_or(&[][..], |hand| query.objects_in(hand));
        for object in battlefield.iter().chain(stack).chain(hand) {
            let Some(card) = engine.card_definition(*object) else {
                continue;
            };
            let own_permanent =
                battlefield.contains(object) && query.controller(*object) == Some(player);
            for ability in card_abilities(&engine.pack, card) {
                board.size_matters |= reads_size(engine.pack.catalog(), ability);
                board.harm_triggers |= own_permanent && triggers_on_harm(ability);
            }
        }
        board
    }
}

/// Whether `ability` compares a creature's power or toughness with a lower
/// bound, so that growing an opponent's creature can bring it within reach:
/// Meekstone's untap restriction, a block restriction on power, a query of a
/// target's size. An upper bound on what may be targeted (Dwarven Warriors'
/// "power 2 or less") only puts a grown creature out of reach.
fn reads_size(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability
        .programs
        .resolution
        .into_iter()
        .chain(ability.programs.condition)
        .chain(ability.programs.continuous.iter().copied())
        .chain(
            ability
                .static_contributions
                .iter()
                .map(|contribution| contribution.program),
        )
        .filter_map(|program| catalog.program(program))
        .any(|program| program.operations.iter().any(compares_size))
}

fn compares_size(operation: &Operation) -> bool {
    use vizier_rules::{QueryKind, RestrictionKind};
    match operation {
        Operation::Query { kind, .. } => {
            matches!(kind, QueryKind::TargetPower | QueryKind::TargetToughness)
        }
        Operation::EmitRestriction { kind, .. } => matches!(
            kind,
            RestrictionKind::DoesNotUntapCreaturePowerAtLeast
                | RestrictionKind::CantBlockAttackerPowerAtLeast
                | RestrictionKind::CantBlockAttackerPowerAtLeastUnlessPaid
                | RestrictionKind::CantBlockAttackerColorPowerAtLeast
                | RestrictionKind::CantBeBlockedByBlockerPowerAtLeast
                | RestrictionKind::CantBeBlockedByLowerPower
                | RestrictionKind::CantBeBlockedByGreaterPower
                | RestrictionKind::CantBeBlockedByBlockerPowerAtMost
                | RestrictionKind::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand
                | RestrictionKind::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast
        ),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => then_operations
            .iter()
            .chain(else_operations)
            .any(compares_size),
        Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } => operations.iter().any(compares_size),
        _ => false,
    }
}

/// Whether `ability` triggers on something leaving the battlefield or being
/// dealt damage.
fn triggers_on_harm(ability: &AbilityDefinition) -> bool {
    use vizier_content_magic::{AbilityZone, TriggerEventKind};
    ability.trigger.as_ref().is_some_and(|trigger| {
        std::iter::once(trigger.event)
            .chain(trigger.additional_events.iter().copied())
            .any(|event| match event {
                TriggerEventKind::Damage => true,
                TriggerEventKind::ZoneChange => {
                    matches!(
                        trigger.from_zone,
                        Some(AbilityZone::Battlefield | AbilityZone::Any)
                    )
                }
                _ => false,
            })
    })
}

/// Every ability of every face of `card`.
fn card_abilities(
    pack: &crate::CardPack,
    card: vizier_content_magic::CardDefId,
) -> Vec<&AbilityDefinition> {
    let catalog = pack.catalog();
    pack.get(card)
        .map(|card| {
            card.faces
                .iter()
                .filter_map(|face| catalog.face(*face))
                .flat_map(|face| face.abilities.iter())
                .filter_map(|ability| catalog.ability(*ability))
                .collect()
        })
        .unwrap_or_default()
}

/// The outcome of each target group of each targeting ability of `card`, as
/// a cast of it or an activation of it would see them.
#[cfg(test)]
pub(super) fn card_target_outcomes(
    pack: &crate::CardPack,
    card: vizier_content_magic::CardDefId,
) -> Vec<Vec<TargetOutcome>> {
    let abilities = card_abilities(pack, card);
    abilities
        .iter()
        .filter(|ability| !ability.targets.is_empty() && ability.mode_choice.is_none())
        .map(|ability| {
            let auras: &[&AbilityDefinition] = if ability.kind == AbilityKind::Spell {
                &abilities
            } else {
                &[]
            };
            (1..=ability.targets.len())
                .map(|group| {
                    group_outcome(
                        pack.catalog(),
                        ability,
                        auras,
                        u32::try_from(group).expect("bounded target groups"),
                    )
                })
                .collect()
        })
        .collect()
}

/// Whether any ability of `card` makes a creature's size matter.
#[cfg(test)]
pub(super) fn card_reads_size(
    pack: &crate::CardPack,
    card: vizier_content_magic::CardDefId,
) -> bool {
    card_abilities(pack, card)
        .into_iter()
        .any(|ability| reads_size(pack.catalog(), ability))
}

/// A register's value, as far as its sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sign {
    Positive,
    Zero,
    Negative,
    NonNegative,
    NonPositive,
    Unknown,
}

impl Sign {
    const fn of(value: i64) -> Self {
        match value {
            0 => Self::Zero,
            1.. => Self::Positive,
            _ => Self::Negative,
        }
    }

    const fn negate(self) -> Self {
        match self {
            Self::Positive => Self::Negative,
            Self::Negative => Self::Positive,
            Self::NonNegative => Self::NonPositive,
            Self::NonPositive => Self::NonNegative,
            Self::Zero | Self::Unknown => self,
        }
    }

    /// The direction a change of this sign moves its subject.
    const fn direction(self) -> Option<TargetOutcome> {
        match self {
            Self::Positive | Self::NonNegative => Some(TargetOutcome::Helps),
            Self::Negative | Self::NonPositive => Some(TargetOutcome::Harms),
            Self::Zero | Self::Unknown => None,
        }
    }
}

/// What one program run has learned: which registers hold the target, what
/// sign each computed number has, and which capture tags lock the target in.
/// Constants are read from `program` through the production evaluator.
struct Trace<'a> {
    program: &'a vizier_rules::Program,
    target: BTreeSet<u16>,
    signs: BTreeMap<u16, Sign>,
    regions: BTreeMap<u16, RegionKind>,
    captured_signs: BTreeMap<u16, Sign>,
    locked: bool,
    creates_effect: bool,
    schedules: bool,
    effects: Vec<Option<TargetOutcome>>,
}

impl<'a> Trace<'a> {
    fn new(program: &'a vizier_rules::Program) -> Self {
        Self {
            program,
            target: BTreeSet::new(),
            signs: BTreeMap::new(),
            regions: BTreeMap::new(),
            captured_signs: BTreeMap::new(),
            locked: false,
            creates_effect: false,
            schedules: false,
            effects: Vec::new(),
        }
    }

    fn sign(&self, register: Option<&vizier_rules::Register>) -> Sign {
        register.map_or(Sign::Unknown, |register| {
            computed_sign(self.program, &self.signs, *register)
        })
    }

    fn flag(&self, register: Option<&vizier_rules::Register>) -> Option<bool> {
        crate::game::evaluator::constant_bool(self.program, *register?)
    }

    fn holds_target(&self, register: Option<&vizier_rules::Register>) -> bool {
        register.is_some_and(|register| self.target.contains(&register.index))
    }
}

fn group_outcome(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    auras: &[&AbilityDefinition],
    group: u32,
) -> TargetOutcome {
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|program| catalog.program(program))
    else {
        return TargetOutcome::Either;
    };
    // An opponent choosing the target chooses what suits them.
    if ability
        .targets
        .get(usize::try_from(group).unwrap_or(usize::MAX).wrapping_sub(1))
        .is_none_or(|target| target.chooser != TargetChooser::AbilityController)
    {
        return TargetOutcome::Either;
    }
    let mut trace = Trace::new(program);
    // A number the ability is given, such as X, is never negative.
    for parameter in &program.parameters {
        if parameter.value_type == vizier_rules::ValueType::Int {
            trace.signs.insert(parameter.index, Sign::NonNegative);
        }
    }
    let mut validated = false;
    walk(&program.operations, group, &mut validated, &mut trace);
    if !validated {
        return TargetOutcome::Either;
    }
    // What a delayed program does to a locked target is not read here.
    if trace.locked && trace.schedules {
        return TargetOutcome::Either;
    }
    if trace.locked && trace.creates_effect {
        for program in &ability.programs.continuous {
            if let Some(program) = catalog.program(*program) {
                contributions(
                    program,
                    &program.operations,
                    &trace.captured_signs,
                    &mut trace.effects,
                );
            }
        }
    }
    // An Aura spell names its target only to enchant it. An Aura that also
    // triggers or is activated may do anything else to what it enchants.
    if trace.effects.is_empty()
        && ability.kind == AbilityKind::Spell
        && auras
            .iter()
            .all(|aura| matches!(aura.kind, AbilityKind::Spell | AbilityKind::Static))
    {
        for aura in auras {
            for contribution in &aura.static_contributions {
                if contribution.selector.object_relation == StaticObjectRelation::AttachedToSource
                    && let Some(program) = catalog.program(contribution.program)
                {
                    contributions(
                        program,
                        &program.operations,
                        &BTreeMap::new(),
                        &mut trace.effects,
                    );
                }
            }
        }
    }
    combine(&trace.effects)
}

/// One direction if every effect agrees on it, `Either` otherwise.
fn combine(effects: &[Option<TargetOutcome>]) -> TargetOutcome {
    let mut effects = effects.iter();
    let Some(Some(first)) = effects.next() else {
        return TargetOutcome::Either;
    };
    if effects.all(|effect| *effect == Some(*first)) {
        *first
    } else {
        TargetOutcome::Either
    }
}

/// Follows `group`'s target through `operations`, recording each effect on it.
fn walk(operations: &[Operation], group: u32, validated: &mut bool, trace: &mut Trace) {
    for operation in operations {
        match operation {
            Operation::ValidateTarget {
                target,
                target_spec,
            } => {
                if *target_spec == group {
                    *validated = true;
                    trace.target.insert(target.index);
                }
            }
            Operation::CheckedNegate { out, input } => {
                let sign = trace.sign(Some(input)).negate();
                trace.signs.insert(out.index, sign);
            }
            Operation::ResolveRegion { out, kind, .. } => {
                trace.regions.insert(out.index, *kind);
            }
            Operation::AsTarget { out, input } | Operation::AsObjectSet { out, input } => {
                if trace.target.contains(&input.index) {
                    trace.target.insert(out.index);
                }
            }
            Operation::Capture { capture_tag, value } => {
                if trace.target.contains(&value.index) {
                    trace.locked = true;
                } else {
                    trace
                        .captured_signs
                        .insert(*capture_tag, trace.sign(Some(value)));
                }
            }
            Operation::ProposeEvent { kind, inputs }
            | Operation::ProposeEventWithResult { kind, inputs, .. } => {
                if trace.holds_target(inputs.first()) {
                    let effect = proposal(*kind, inputs, trace);
                    trace.effects.push(effect);
                }
            }
            Operation::ApplyAction { kind, inputs, .. } => {
                if *kind == ActionKind::CreateContinuousEffect {
                    trace.creates_effect = true;
                } else if matches!(
                    kind,
                    ActionKind::ScheduleProgram
                        | ActionKind::ScheduleCancellableProgram
                        | ActionKind::CreateDelayedTriggeredAbility
                        | ActionKind::CreateReplacementEffect
                        | ActionKind::RequireAttackAtPlayer
                        | ActionKind::CreateRuleEffect
                        | ActionKind::ProgramForObjectControllerSchedule
                        | ActionKind::ArmDelayedTriggerAfterTargetDestruction
                ) {
                    trace.schedules = true;
                } else if inputs
                    .iter()
                    .any(|input| trace.target.contains(&input.index))
                {
                    let effect = trace
                        .holds_target(inputs.first())
                        .then(|| action(*kind, inputs, trace))
                        .flatten();
                    trace.effects.push(effect);
                }
            }
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                walk(then_operations, group, validated, trace);
                walk(else_operations, group, validated, trace);
            }
            Operation::ForEach {
                collection,
                item,
                operations,
                ..
            } => {
                if trace.target.contains(&collection.index) {
                    trace.target.insert(item.index);
                }
                walk(operations, group, validated, trace);
            }
            Operation::Simultaneous { operations, .. }
            | Operation::ProposeZoneMoveThen { operations, .. } => {
                walk(operations, group, validated, trace);
            }
            Operation::NativeCall { inputs, .. }
                if inputs
                    .iter()
                    .any(|input| trace.target.contains(&input.index)) =>
            {
                trace.effects.push(None);
            }
            _ => {}
        }
    }
}

/// The direction of an event proposed with the target as its subject.
fn proposal(
    kind: ProposalKind,
    inputs: &[vizier_rules::Register],
    trace: &Trace,
) -> Option<TargetOutcome> {
    match kind {
        ProposalKind::Damage => match trace.sign(inputs.get(1)) {
            Sign::Zero => None,
            _ => Some(TargetOutcome::Harms),
        },
        ProposalKind::LifeChange => trace.sign(inputs.get(1)).direction(),
        ProposalKind::Draw => Some(TargetOutcome::Helps),
        ProposalKind::Discard => Some(TargetOutcome::Harms),
        ProposalKind::TapState => tap_outcome(trace.flag(inputs.get(1))),
        ProposalKind::ZoneMove => zone_move_outcome(inputs, trace),
        _ => None,
    }
}

/// Tapping a target harms it and untapping it helps.
fn tap_outcome(tapped: Option<bool>) -> Option<TargetOutcome> {
    tapped.map(|tapped| {
        if tapped {
            TargetOutcome::Harms
        } else {
            TargetOutcome::Helps
        }
    })
}

/// A move to a graveyard or exile harms the target; other destinations
/// have no direction.
fn zone_move_outcome(inputs: &[vizier_rules::Register], trace: &Trace) -> Option<TargetOutcome> {
    match inputs
        .get(1)
        .and_then(|region| trace.regions.get(&region.index))
    {
        Some(RegionKind::Graveyard | RegionKind::Exile) => Some(TargetOutcome::Harms),
        _ => None,
    }
}

/// The direction of an action applied to the target.
fn action(
    kind: ActionKind,
    inputs: &[vizier_rules::Register],
    trace: &Trace,
) -> Option<TargetOutcome> {
    match kind {
        ActionKind::DestroyObject
        | ActionKind::DestroyObjects
        | ActionKind::SacrificeObject
        | ActionKind::CounterStackObject
        | ActionKind::DiscardRandom
        | ActionKind::DiscardChosen
        | ActionKind::DiscardHand
        | ActionKind::TargetHandDiscardByChooser
        | ActionKind::TargetHandOptionalNonlandDiscardByChooser
        | ActionKind::TapLandsControlledByTargetPlayer
        | ActionKind::EmptyTargetPlayerManaPool
        | ActionKind::LoseGame => Some(TargetOutcome::Harms),
        ActionKind::RegenerateObject
        | ActionKind::GrantExtraTurn
        | ActionKind::GrantExtraTurns
        | ActionKind::GrantExtraTurnAfterNext
        | ActionKind::ControlPlayerNextCombat
        | ActionKind::ControlPlayerNextTurn
        | ActionKind::MayDrawCards
        | ActionKind::CreatePreventionShield => Some(TargetOutcome::Helps),
        ActionKind::SetObjectTapped => tap_outcome(trace.flag(inputs.get(1))),
        ActionKind::RelocateObject => zone_move_outcome(inputs, trace),
        _ => None,
    }
}

/// The sign of `register`: as computed so far, or as the constant `program`
/// loads into it.
fn computed_sign(
    program: &vizier_rules::Program,
    signs: &BTreeMap<u16, Sign>,
    register: vizier_rules::Register,
) -> Sign {
    signs.get(&register.index).copied().unwrap_or_else(|| {
        crate::game::evaluator::constant_int(program, register).map_or(Sign::Unknown, Sign::of)
    })
}

/// Records the direction of each contribution `operations` of `program`
/// emit, reading numbers from its constants and from `captured` signs.
fn contributions(
    program: &vizier_rules::Program,
    operations: &[Operation],
    captured: &BTreeMap<u16, Sign>,
    effects: &mut Vec<Option<TargetOutcome>>,
) {
    let mut signs = BTreeMap::new();
    for operation in operations {
        match operation {
            Operation::LoadCapture { out, capture_tag } => {
                if let Some(sign) = captured.get(capture_tag) {
                    signs.insert(out.index, *sign);
                }
            }
            Operation::CheckedNegate { out, input } => {
                let sign = computed_sign(program, &signs, *input).negate();
                signs.insert(out.index, sign);
            }
            Operation::EmitContribution { kind, inputs } => {
                let sign = |index: usize| {
                    inputs.get(index).map_or(Sign::Unknown, |input| {
                        computed_sign(program, &signs, *input)
                    })
                };
                effects.push(contribution(*kind, sign(0), sign(1)));
            }
            Operation::EmitRestriction { kind, .. } => {
                effects.push(restriction(*kind));
            }
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                contributions(program, then_operations, captured, effects);
                contributions(program, else_operations, captured, effects);
            }
            _ => {}
        }
    }
}

fn contribution(kind: ContributionKind, power: Sign, toughness: Sign) -> Option<TargetOutcome> {
    match kind {
        ContributionKind::ModifyPowerToughness => {
            if power == Sign::Unknown || toughness == Sign::Unknown {
                return None;
            }
            match (power.direction(), toughness.direction()) {
                (Some(power), Some(toughness)) if power != toughness => None,
                (Some(direction), _) | (None, Some(direction)) => Some(direction),
                (None, None) => None,
            }
        }
        ContributionKind::GrantKeyword
        | ContributionKind::ProtectionFromColor
        | ContributionKind::CantBeBlocked => Some(TargetOutcome::Helps),
        ContributionKind::RemoveKeyword
        | ContributionKind::SetController
        | ContributionKind::SetControllerToCapturedPlayer
        | ContributionKind::CantBeRegenerated
        | ContributionKind::RemoveAllAbilities => Some(TargetOutcome::Harms),
        _ => None,
    }
}

fn restriction(kind: vizier_rules::RestrictionKind) -> Option<TargetOutcome> {
    use vizier_rules::RestrictionKind;
    match kind {
        RestrictionKind::CantAttack | RestrictionKind::DoesNotUntapAttachedObject => {
            Some(TargetOutcome::Harms)
        }
        _ => None,
    }
}
