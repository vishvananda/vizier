//! Replacement of counters about to be put and of tokens about to be created
//! (rules 111.2, 122.6, 614.1a and 616.1).
//!
//! One pass gathers the rules of the permanents, and each event asks them
//! once, before it is recorded. No rule is asked for each counter or token.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, ProgramId, RuleOperand, StaticRestriction, TokenDefId,
    works_only_in_graveyard,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    CountChange, CountEvent, CountPlayers, ENTRY_FORM_CARD_TYPES, EntryForm, ObjectPredicate,
};

use super::command::BoundaryPlan;
use super::evaluator::RuntimeQueries as _;
use super::evaluator::{PredicateInput, predicate_holds};
use super::in_flight::{
    InFlightAction, InFlightSubject, RuleReplacementProposal, RuleReplacementSelection,
};
use super::life_replacement::PendingOrder;
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::turn::LiveStaticRestriction;
use super::{EngineFault, MagicEngine, PendingReplacementOption, ReplacementChoiceKind};
use crate::state::{
    CounterKindId, DamageEvent, DamageRecipient, EffectId, GameInstanceId, GameInt, MagicEventKind,
    MagicState, ObjectReference, ObjectRole, ObjectState, RulesSource, ZoneKind,
};

/// The most rules that one event is asked about in every order. More rules of
/// different changes are taken to depend on their order.
const MAXIMUM_PERMUTED_RULES: usize = 6;

/// One rule of one permanent, with its operands bound.
#[derive(Debug, Clone)]
struct Applicable {
    /// Only a next-entry rule has an effect that the event must retire.
    one_use: Option<EffectId>,
    source: ObjectId,
    controller: PlayerId,
    event: CountEvent,
    change: CountChange,
    effect_only: bool,
    by: CountPlayers,
    players: Option<CountPlayers>,
    permanents: bool,
    counter: Option<CounterKindId>,
    predicate: Option<ObjectPredicate>,
    operands: Vec<Operand>,
    tokens: Vec<TokenDefId>,
}

#[derive(Debug, Clone)]
enum Operand {
    Word(String),
    Player(PlayerId),
    Object(ObjectReference),
}

/// The count rules that are on the battlefield.
#[derive(Debug, Clone, Default)]
pub(in crate::game) struct CountRules {
    rules: Vec<Applicable>,
}

/// What would get counters.
#[derive(Clone, Copy)]
pub(in crate::game) enum Recipient<'a> {
    Permanent(ObjectId),
    /// A permanent that enters with the counters (rule 122.6a).
    Entering(&'a ObjectState),
    Player(PlayerId),
}

/// Counters that would be put.
#[derive(Clone, Copy)]
pub(in crate::game) struct Placement<'a> {
    pub recipient: Recipient<'a>,
    pub kind: CounterKindId,
    /// The player who puts them (rule 122.6).
    pub by: Option<PlayerId>,
    /// Whether an effect puts them, not a cost or a turn-based action.
    pub effect: bool,
}

/// Whether the ability that resolves is a modular triggered ability (rule
/// 702.43a). Its mechanic names it, also when an effect granted modular.
fn modular_resolving(query: RulesQuery<'_>) -> bool {
    let Some(ObjectReference::Live(object)) = query.active_flow().stack.resolving.as_ref() else {
        return false;
    };
    let Some(ObjectRole::StackAbility(ability)) = query.object(*object).map(|value| &value.role)
    else {
        return false;
    };
    let catalog = query.pack.catalog();
    let modular = catalog.registries.mechanics.id_for("keyword.modular.death");
    catalog
        .ability(ability.definition)
        .is_some_and(|definition| Some(definition.mechanic) == modular)
}

/// The changes that apply to one event, in the order in which they apply.
pub(in crate::game) struct Applying {
    /// The player who orders them: the one who is affected (rule 616.1).
    pub chooser: PlayerId,
    rules: Vec<(ObjectId, CountChange)>,
}

impl Applying {
    pub(in crate::game) fn amount(&self, amount: i64) -> Result<i64, EngineFault> {
        self.rules
            .iter()
            .try_fold(amount, |amount, (_, change)| changed(amount, *change))
    }

    /// The number after the rules of `first` applied, and the rules that are
    /// left.
    fn without(&self, first: &[ObjectId], amount: i64) -> Result<(i64, Self), EngineFault> {
        let (done, left): (Vec<_>, Vec<_>) = self
            .rules
            .iter()
            .copied()
            .partition(|(source, _)| first.contains(source));
        let amount = done
            .iter()
            .try_fold(amount, |amount, (_, change)| changed(amount, *change))?;
        let chooser = self.chooser;
        Ok((
            amount,
            Self {
                chooser,
                rules: left,
            },
        ))
    }

    /// The permanents whose rules apply, each once.
    pub(in crate::game) fn sources(&self) -> Vec<(ObjectId, CountChange)> {
        let mut seen = BTreeSet::new();
        self.rules
            .iter()
            .filter(|(source, _)| seen.insert(*source))
            .copied()
            .collect()
    }

    /// Whether two orders of the rules give different numbers of counters.
    pub(in crate::game) fn order_matters(&self, amount: i64) -> Result<bool, EngineFault> {
        let changes: Vec<_> = self.rules.iter().map(|(_, change)| *change).collect();
        if changes.windows(2).all(|pair| pair[0] == pair[1]) {
            return Ok(false);
        }
        if changes.len() > MAXIMUM_PERMUTED_RULES {
            return Ok(true);
        }
        let mut results = BTreeSet::new();
        every_order(amount, &changes, &mut results)?;
        Ok(results.len() > 1)
    }
}

fn every_order(
    amount: i64,
    changes: &[CountChange],
    results: &mut BTreeSet<i64>,
) -> Result<(), EngineFault> {
    if changes.is_empty() {
        results.insert(amount);
        return Ok(());
    }
    for index in 0..changes.len() {
        if results.len() > 1 {
            break;
        }
        let mut rest = changes.to_vec();
        let change = rest.remove(index);
        every_order(changed(amount, change)?, &rest, results)?;
    }
    Ok(())
}

/// The place of a change where no player stated an order. The order that gives
/// the most is taken: additions before multiplications before halves, and the
/// tokens of one kind for each before the doubling of them.
const fn rank(change: CountChange) -> u8 {
    match change {
        CountChange::Each => 0,
        // An entry rule adds its counters before any rule changes a number.
        CountChange::Plus(_)
        | CountChange::AlsoFixed(_)
        | CountChange::Computed { .. }
        | CountChange::Becomes(_)
        | CountChange::KindsOfSource => 1,
        CountChange::Also => 2,
        CountChange::Instead
        | CountChange::MayCopyAttached { .. }
        | CountChange::MayCopyOtherCreature => 3,
        CountChange::Times(_) => 4,
        CountChange::Half => 5,
    }
}

fn changed(amount: i64, change: CountChange) -> Result<i64, EngineFault> {
    if amount <= 0 {
        return Ok(amount);
    }
    match change {
        CountChange::Times(factor) => amount.checked_mul(i64::from(factor)),
        CountChange::Plus(added) => amount.checked_add(i64::from(added)),
        CountChange::Half => Some(amount / 2),
        CountChange::Also
        | CountChange::AlsoFixed(_)
        | CountChange::MayCopyAttached { .. }
        | CountChange::MayCopyOtherCreature
        | CountChange::Instead
        | CountChange::Each
        | CountChange::Becomes(_)
        | CountChange::KindsOfSource => Some(amount),
        // Gathering replaces this by the number that it reads.
        CountChange::Computed { .. } => None,
    }
    .ok_or(EngineFault::ProgramEvaluation)
}

fn stands(
    query: RulesQuery<'_>,
    set: CountPlayers,
    controller: PlayerId,
    player: Option<PlayerId>,
) -> bool {
    match (set, player) {
        (CountPlayers::Any, _) => true,
        (CountPlayers::You, Some(player)) => player == controller,
        (CountPlayers::Opponents, Some(player)) => query.players_are_opponents(controller, player),
        (CountPlayers::Team, Some(player)) => {
            player == controller || !query.players_are_opponents(controller, player)
        }
        (CountPlayers::You | CountPlayers::Opponents | CountPlayers::Team, None) => false,
    }
}

/// What a loss of `amount` life by `player` becomes, for a reader that does
/// not stage the life change itself: damage, and an instruction that reads
/// how much life was lost. A pack without count rules reads nothing.
pub(in crate::game) fn life_lost(
    query: RulesQuery<'_>,
    player: PlayerId,
    amount: i64,
) -> Result<i64, EngineFault> {
    if amount <= 0 || !query.pack.has_count_rules() {
        return Ok(amount);
    }
    CountRules::gather(query)?.life_lost(query, player, amount)
}

/// The number of cards that `player` looks at when a scry of `count` cards
/// would happen (rules 614.1a and 701.22a). A pack without count rules reads
/// nothing.
pub(in crate::game) fn scried_number(
    query: RulesQuery<'_>,
    player: PlayerId,
    count: i64,
) -> Result<i64, EngineFault> {
    if count <= 0 || !query.pack.has_count_rules() {
        return Ok(count);
    }
    CountRules::gather(query)?.scries(query, player, count)
}

/// Whether `player` draws cards in place of a scry (rule 614.1a). A pack
/// without count rules reads nothing.
pub(in crate::game) fn scry_is_drawn(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<bool, EngineFault> {
    if !query.pack.has_count_rules() {
        return Ok(false);
    }
    Ok(CountRules::gather(query)?.draws_instead_of_scry(query, player))
}

/// The number of cards that `player` mills when a mill of `count` cards
/// would happen (rules 614.1a, 616.1 and 701.17a). The player who mills
/// orders the rules where two orders differ. `question` asks that of a
/// resolving instruction. The other paths that mill cannot ask yet: there the
/// rules apply in the order of counters that no player ordered. One gathering
/// for each mill.
pub(in crate::game) fn milled_number(
    query: RulesQuery<'_>,
    player: PlayerId,
    count: i64,
) -> Result<i64, EngineFault> {
    if count <= 0 || !query.pack.has_count_rules() {
        return Ok(count);
    }
    let mut changes = CountRules::gather(query)?.mills(query, player);
    changes.sort_by_key(|(source, _)| {
        query
            .mill_answers
            .iter()
            .position(|answer| orders_mill(answer, player, *source))
            .unwrap_or(usize::MAX)
    });
    changes
        .into_iter()
        .try_fold(count, |count, (_, change)| changed(count, change))
}

/// Whether `answer` says that `player` applies the rule of `source` first.
fn orders_mill(answer: &RuleReplacementSelection, player: PlayerId, source: ObjectId) -> bool {
    matches!(answer.proposal, RuleReplacementProposal::CountedEvent { player: miller, .. }
        if miller == player)
        && answer.selected.and_then(|selected| selected.source) == Some(source)
}

/// The number of times that `player` proliferates when one instruction would
/// have them proliferate `times` times (rules 614.1a and 701.34a).
pub(in crate::game) fn proliferated_number(
    query: RulesQuery<'_>,
    player: PlayerId,
    times: i64,
) -> Result<i64, EngineFault> {
    if times <= 0 || !query.pack.has_count_rules() {
        return Ok(times);
    }
    CountRules::gather(query)?.proliferations(query, player, times)
}

/// The size of the top window that a mill of `count` cards takes.
pub(in crate::game) fn milled_cards(
    query: RulesQuery<'_>,
    player: PlayerId,
    count: usize,
) -> Result<usize, EngineFault> {
    let asked = i64::try_from(count).map_err(|_| EngineFault::ProgramEvaluation)?;
    usize::try_from(milled_number(query, player, asked)?)
        .map_err(|_| EngineFault::ProgramEvaluation)
}

/// The change with the computed number of the rule. A negative number adds
/// nothing (rule 107.1b). One gathering runs one program for each rule.
fn stated_change(
    query: RulesQuery<'_>,
    source: ObjectId,
    controller: PlayerId,
    program: ProgramId,
    change: CountChange,
) -> Result<CountChange, EngineFault> {
    let register = match change {
        CountChange::Computed { register } => register,
        CountChange::Times(_)
        | CountChange::Plus(_)
        | CountChange::Half
        | CountChange::Also
        | CountChange::AlsoFixed(_)
        | CountChange::MayCopyAttached { .. }
        | CountChange::MayCopyOtherCreature
        | CountChange::Instead
        | CountChange::Each
        | CountChange::Becomes(_)
        | CountChange::KindsOfSource => return Ok(change),
    };
    let body = rule_ability(query, source, program)?
        .programs
        .event_body
        .ok_or(EngineFault::AbilityDefinition)?;
    let source = ObjectReference::Live(source);
    let number =
        super::condition_program::count(query, body, register, &source, controller)?.max(0);
    Ok(CountChange::Plus(
        u32::try_from(number).map_err(|_| EngineFault::ProgramEvaluation)?,
    ))
}

/// The characteristics that entry rules add to a permanent that enters. A
/// rule that describes the permanent only after another rule applies, so the
/// rules are asked again until none is left to apply. Each previews the
/// permanent once for each pass, and a pass applies a rule or ends.
fn entry_forms(
    rules: &CountRules,
    query: RulesQuery<'_>,
    object: &mut ObjectState,
    controller: PlayerId,
) -> Result<(), EngineFault> {
    let mut left: Vec<_> = rules
        .rules
        .iter()
        .filter_map(|rule| match rule.change {
            CountChange::Becomes(form)
                if rule.event == CountEvent::Entry
                    && stands(query, rule.by, rule.controller, Some(controller)) =>
            {
                Some((rule, form))
            }
            CountChange::Becomes(_)
            | CountChange::Times(_)
            | CountChange::Plus(_)
            | CountChange::Half
            | CountChange::Also
            | CountChange::AlsoFixed(_)
            | CountChange::MayCopyAttached { .. }
            | CountChange::MayCopyOtherCreature
            | CountChange::Instead
            | CountChange::Each
            | CountChange::Computed { .. }
            | CountChange::KindsOfSource => None,
        })
        .collect();
    let mut applied = true;
    while applied {
        applied = false;
        let mut waiting = Vec::with_capacity(left.len());
        for (rule, form) in left {
            let describes = query.with_prospective_created_permanent(object, |preview, id| {
                satisfies(preview, rule, id)
            })?;
            if describes {
                record_form(query, object, form)?;
                applied = true;
            } else {
                waiting.push((rule, form));
            }
        }
        left = waiting;
    }
    Ok(())
}

/// Write one form on the entering object.
fn record_form(
    query: RulesQuery<'_>,
    object: &mut ObjectState,
    form: EntryForm,
) -> Result<(), EngineFault> {
    let registries = &query.pack.catalog().registries;
    let card_types = ENTRY_FORM_CARD_TYPES
        .into_iter()
        .enumerate()
        .filter(|(bit, _)| form.card_types & (1 << bit) != 0)
        .map(|(_, name)| registries.card_types.id_for(name))
        .collect::<Option<Vec<_>>>()
        .ok_or(EngineFault::Characteristics)?;
    let subtype = (form.subtype != 0)
        .then(|| {
            vizier_content_magic::characteristic_subtype_name(i64::from(form.subtype))
                .and_then(|name| registries.subtypes.id_for(name))
                .ok_or(EngineFault::Characteristics)
        })
        .transpose()?;
    crate::state::perpetual::record_entry_form(
        object.designations.make_vec_mut(),
        &card_types,
        subtype,
        form.base
            .map(|(power, toughness)| (i64::from(power).into(), i64::from(toughness).into())),
        object.entered_location_at,
    )
    .ok_or(EngineFault::ProgramEvaluation)
}

/// The counters that an entry rule states, by kind and number: its own kind,
/// or one of each kind on its permanent.
fn entry_counts(query: RulesQuery<'_>, rule: &Applicable) -> Vec<(CounterKindId, u32)> {
    match rule.change {
        CountChange::Plus(number) => rule
            .counter
            .filter(|_| number > 0)
            .map(|kind| (kind, number))
            .into_iter()
            .collect(),
        CountChange::KindsOfSource => query.object(rule.source).map_or_else(Vec::new, |source| {
            source
                .counters
                .iter()
                .filter(|(_, held)| held.get() > 0)
                .map(|(kind, _)| (*kind, 1))
                .collect()
        }),
        CountChange::Times(_)
        | CountChange::Half
        | CountChange::Also
        | CountChange::AlsoFixed(_)
        | CountChange::MayCopyAttached { .. }
        | CountChange::MayCopyOtherCreature
        | CountChange::Instead
        | CountChange::Each
        | CountChange::Computed { .. }
        | CountChange::Becomes(_) => Vec::new(),
    }
}

/// The counters that entry rules add to a permanent that enters. Each rule
/// previews the permanent once.
fn entry_additions(
    rules: &CountRules,
    query: RulesQuery<'_>,
    object: &mut ObjectState,
    controller: PlayerId,
    used: &mut BTreeSet<EffectId>,
) -> Result<(), EngineFault> {
    let mut added = Vec::new();
    for rule in &rules.rules {
        if !matches!(rule.event, CountEvent::Entry | CountEvent::NextEntry)
            || !stands(query, rule.by, rule.controller, Some(controller))
        {
            continue;
        }
        let stated = entry_counts(query, rule);
        if stated.is_empty() {
            continue;
        }
        let gets = query.with_prospective_created_permanent(object, |preview, id| {
            if !satisfies(preview, rule, id)? {
                return Ok(Vec::new());
            }
            // Qualifying is enough, even if a prohibition prevents
            // the counters. Do not retire a rule between simultaneous entries.
            if let Some(effect) = rule.one_use {
                used.insert(effect);
            }
            Ok(stated
                .iter()
                .copied()
                .filter(|(kind, _)| super::forbidden_change::can_receive(preview, id, *kind))
                .collect::<Vec<_>>())
        })?;
        added.extend(gets);
    }
    for (kind, number) in added {
        let held = object.counters.get(&kind).map_or(0, |held| held.get());
        let held = held
            .checked_add(i64::from(number))
            .ok_or(EngineFault::ProgramEvaluation)?;
        object.counters.insert(kind, GameInt::from(held));
    }
    Ok(())
}

/// Whether the event brings a permanent to the battlefield.
fn enters(event: &MagicEventKind) -> bool {
    let permanent = |object: &ObjectState| matches!(object.role, ObjectRole::Permanent(_));
    if let MagicEventKind::ObjectCreated { object, .. } = event {
        return permanent(object);
    }
    if let MagicEventKind::ZoneChanged(batch) = event {
        return batch
            .transitions
            .iter()
            .flat_map(|transition| &transition.successors)
            .any(|successor| permanent(&successor.object));
    }
    false
}

/// Whether the damage of the event gives creatures counters (rule 120.3d).
fn wounds(event: &MagicEventKind) -> bool {
    matches!(event, MagicEventKind::DamageDealt(damage) if damage
        .assignments
        .iter()
        .any(|assignment| assignment.infect.as_ref().is_some_and(|infect| !infect.creatures.is_empty())))
}

/// Writes into the damage the number of counters that each creature gets,
/// where the rules change it, so that one event puts them all (rules 120.3d
/// and 614.6). Damage is not an effect.
fn damage_counters(
    rules: &CountRules,
    query: RulesQuery<'_>,
    first: &[ObjectId],
    damage: &mut DamageEvent,
) -> Result<(), EngineFault> {
    let kind = super::counter_kind::MINUS_ONE_MINUS_ONE_COUNTER;
    for assignment in &mut damage.assignments {
        let by = source_controller(query, &assignment.source);
        let Some(infect) = &mut assignment.infect else {
            continue;
        };
        let mut counted = BTreeMap::new();
        for recipient in &assignment.recipients {
            let DamageRecipient::Object { object, amount } = *recipient else {
                continue;
            };
            if amount <= GameInt::ZERO
                || infect.creatures.binary_search(&object).is_err()
                || infect.spared_creatures.contains(&object)
            {
                continue;
            }
            let placement = Placement {
                recipient: Recipient::Permanent(object),
                kind,
                by,
                effect: false,
            };
            let Some(applying) = rules.counters(query, placement, first)? else {
                continue;
            };
            let number = applying.amount(amount.get())?;
            if number != amount.get() {
                counted.insert(object, GameInt::new(number.max(0)));
            }
        }
        infect.counted_creatures = counted.into_iter().collect();
    }
    Ok(())
}

/// The counter rules of an entering permanent that affect only itself. A rule
/// of its own for a set that includes it does not apply to its entry (rule
/// 614.12). Work: a permanent whose abilities state a counter rule is previewed
/// once; no other permanent is.
fn own_entry_rules(
    query: RulesQuery<'_>,
    object: &ObjectState,
) -> Result<Vec<Applicable>, EngineFault> {
    if !states_count_rule(query, object) {
        return Ok(Vec::new());
    }
    query.with_prospective_created_permanent(object, |preview, id| {
        Ok(CountRules::gather(preview)?
            .rules
            .into_iter()
            .filter(|rule| {
                rule.source == id
                    && rule
                        .predicate
                        .as_ref()
                        .is_some_and(|predicate| names_itself(predicate, &rule.operands, id))
            })
            .collect())
    })
}

/// Whether an ability that the card or the copy shows states a count rule.
fn states_count_rule(query: RulesQuery<'_>, object: &ObjectState) -> bool {
    let Some(card) = object.representation.card_like() else {
        return false;
    };
    let card = card.top_component();
    let printed = card
        .card_definition()
        .and_then(|definition| query.pack.default_face(definition));
    let abilities: &[AbilityDefId] = match (&card.copy, printed) {
        (Some(copy), _) => &copy.copiable.abilities,
        (None, Some(face)) => &face.abilities,
        (None, None) => &[],
    };
    abilities
        .iter()
        .filter_map(|ability| query.pack.catalog().ability(*ability))
        .flat_map(|ability| ability.programs.continuous.iter())
        .any(|program| {
            matches!(
                query.pack.static_restriction(*program),
                Some(StaticRestriction::CountRule(_))
            )
        })
}

/// Whether the predicate holds for `source` alone.
fn names_itself(predicate: &ObjectPredicate, operands: &[Operand], source: ObjectId) -> bool {
    if let ObjectPredicate::SameObject(input) = predicate {
        return matches!(
            operands.get(usize::from(*input)),
            Some(Operand::Object(ObjectReference::Live(object))) if *object == source
        );
    }
    if let ObjectPredicate::All(members) = predicate {
        return members
            .iter()
            .any(|member| names_itself(member, operands, source));
    }
    false
}

/// Whether the permanent that `object` names satisfies the predicate of a rule.
fn satisfies(
    query: RulesQuery<'_>,
    rule: &Applicable,
    object: ObjectId,
) -> Result<bool, EngineFault> {
    let Some(predicate) = &rule.predicate else {
        return Ok(true);
    };
    let inputs: Vec<_> = rule
        .operands
        .iter()
        .map(|operand| match operand {
            Operand::Word(word) => PredicateInput::SubtypeName(word),
            Operand::Player(player) => PredicateInput::Player(*player),
            Operand::Object(object) => PredicateInput::Object(object),
        })
        .collect();
    predicate_holds(
        &query,
        &ObjectReference::Live(object),
        predicate,
        &inputs,
        &[],
    )
    .map_err(|_| EngineFault::ProgramEvaluation)
}

impl CountRules {
    /// The rules that are on the battlefield now.
    pub(in crate::game) fn gather(query: RulesQuery<'_>) -> Result<Self, EngineFault> {
        if !query.pack.has_count_rules() {
            return Ok(Self::default());
        }
        let mut rules = Vec::new();
        for restriction in &stated_rules(query)? {
            let Some(controller) = restriction.you(query) else {
                continue;
            };
            let StaticRestriction::CountRule(body) = &restriction.restriction else {
                continue;
            };
            let operands = body
                .operands
                .iter()
                .map(|operand| match operand {
                    RuleOperand::Word(word) => Ok(Operand::Word(word.clone())),
                    RuleOperand::You => Ok(Operand::Player(controller)),
                    RuleOperand::Source => {
                        Ok(Operand::Object(ObjectReference::Live(restriction.source)))
                    }
                    RuleOperand::Number(_)
                    | RuleOperand::ChosenPlayer
                    | RuleOperand::SourcePower
                    | RuleOperand::SourceToughness
                    | RuleOperand::HostPower
                    | RuleOperand::HostToughness
                    | RuleOperand::Counted { .. } => Err(EngineFault::AbilityDefinition),
                })
                .collect::<Result<Vec<_>, _>>()?;
            let tokens = if body.rule.names_tokens() {
                rule_ability(query, restriction.source, restriction.program)?
                    .token_definitions
                    .clone()
            } else {
                Vec::new()
            };
            if body.rule.event == CountEvent::FirstTokens && tokens.len() != 1 {
                return Err(EngineFault::AbilityDefinition);
            }
            let counter = body
                .rule
                .counter
                .map(|tag| {
                    super::source_counter::kind_id_from_runtime_tag(tag)
                        .ok_or(EngineFault::AbilityDefinition)
                })
                .transpose()?;
            let change = stated_change(
                query,
                restriction.source,
                controller,
                restriction.program,
                body.rule.change,
            )?;
            let one_use = if body.rule.event == CountEvent::NextEntry {
                Some(restriction.effect.ok_or(EngineFault::AbilityDefinition)?)
            } else {
                None
            };
            rules.push(Applicable {
                one_use,
                source: restriction.source,
                controller,
                event: body.rule.event,
                change,
                effect_only: body.rule.effect_only,
                by: body.rule.by,
                players: body.rule.players,
                permanents: body.rule.permanents,
                counter,
                predicate: body.predicate.clone(),
                operands,
                tokens,
            });
        }
        rules.sort_by_key(|rule| (rank(rule.change), rule.source));
        Ok(Self { rules })
    }

    /// These rules and `more`, in the order in which they apply.
    fn and(&self, more: Vec<Applicable>) -> Self {
        let mut rules = self.rules.clone();
        rules.extend(more);
        rules.sort_by_key(|rule| (rank(rule.change), rule.source));
        Self { rules }
    }

    /// The rules that apply to these counters. Those of the permanents that
    /// `first` names come first, in its order: a player chose them.
    pub(in crate::game) fn counters(
        &self,
        query: RulesQuery<'_>,
        placement: Placement<'_>,
        first: &[ObjectId],
    ) -> Result<Option<Applying>, EngineFault> {
        let mut matching = Vec::new();
        let mut chooser = None;
        for rule in &self.rules {
            if !rule.event.puts_counters()
                || (rule.event == CountEvent::ModularCounters && !modular_resolving(query))
                || (rule.effect_only && !placement.effect)
                || rule.counter.is_some_and(|kind| kind != placement.kind)
                || !stands(query, rule.by, rule.controller, placement.by)
            {
                continue;
            }
            let affected = match placement.recipient {
                Recipient::Player(player) => rule
                    .players
                    .is_some_and(|set| stands(query, set, rule.controller, Some(player)))
                    .then_some(player),
                Recipient::Permanent(object) => {
                    if rule.permanents
                        && matches!(
                            query.object(object).map(|object| &object.role),
                            Some(ObjectRole::Permanent(_))
                        )
                        && satisfies(query, rule, object)?
                    {
                        query.controller(object)
                    } else {
                        None
                    }
                }
                Recipient::Entering(planned) => {
                    if rule.permanents
                        && query.with_prospective_created_permanent(planned, |preview, id| {
                            satisfies(preview, rule, id)
                        })?
                        && let ObjectRole::Permanent(permanent) = &planned.role
                    {
                        Some(permanent.base_controller)
                    } else {
                        None
                    }
                }
            };
            if let Some(affected) = affected {
                chooser = Some(affected);
                matching.push((rule.source, rule.change));
            }
        }
        let Some(chooser) = chooser else {
            return Ok(None);
        };
        matching.sort_by_key(|(source, _)| {
            first
                .iter()
                .position(|chosen| chosen == source)
                .unwrap_or(first.len())
        });
        Ok(Some(Applying {
            chooser,
            rules: matching,
        }))
    }

    /// The rules that change a number that `player` mills, in rank order.
    fn mills(&self, query: RulesQuery<'_>, player: PlayerId) -> Vec<(ObjectId, CountChange)> {
        self.rules
            .iter()
            .filter(|rule| {
                rule.event == CountEvent::Mill
                    && rule
                        .players
                        .is_some_and(|set| stands(query, set, rule.controller, Some(player)))
            })
            .map(|rule| (rule.source, rule.change))
            .collect()
    }

    /// What a scry of `count` cards by `player` becomes. These rules only add,
    /// so their order changes nothing.
    fn scries(
        &self,
        query: RulesQuery<'_>,
        player: PlayerId,
        count: i64,
    ) -> Result<i64, EngineFault> {
        self.rules
            .iter()
            .filter(|rule| {
                rule.event == CountEvent::Scry
                    && rule.change != CountChange::Instead
                    && rule
                        .players
                        .is_some_and(|set| stands(query, set, rule.controller, Some(player)))
            })
            .try_fold(count, |count, rule| changed(count, rule.change))
    }

    /// Whether `player` draws the cards of a scry instead. The added numbers
    /// apply first: no player is asked for that order.
    fn draws_instead_of_scry(&self, query: RulesQuery<'_>, player: PlayerId) -> bool {
        self.rules.iter().any(|rule| {
            rule.event == CountEvent::Scry
                && rule.change == CountChange::Instead
                && rule
                    .players
                    .is_some_and(|set| stands(query, set, rule.controller, Some(player)))
        })
    }

    /// What a loss of `amount` life by `player` becomes (rules 119.3 and
    /// 616.1). Each rule applies once. These rules only multiply, so their
    /// order changes nothing.
    pub(in crate::game) fn life_lost(
        &self,
        query: RulesQuery<'_>,
        player: PlayerId,
        amount: i64,
    ) -> Result<i64, EngineFault> {
        self.rules
            .iter()
            .filter(|rule| {
                rule.event == CountEvent::LoseLife
                    && rule
                        .players
                        .is_some_and(|set| stands(query, set, rule.controller, Some(player)))
            })
            .try_fold(amount, |amount, rule| changed(amount, rule.change))
    }

    /// What `times` proliferations by `player` become. Each rule applies
    /// once. These rules only multiply, so their order changes nothing.
    fn proliferations(
        &self,
        query: RulesQuery<'_>,
        player: PlayerId,
        times: i64,
    ) -> Result<i64, EngineFault> {
        self.rules
            .iter()
            .filter(|rule| {
                rule.event == CountEvent::Proliferate
                    && rule
                        .players
                        .is_some_and(|set| stands(query, set, rule.controller, Some(player)))
            })
            .try_fold(times, |times, rule| changed(times, rule.change))
    }

    pub(in crate::game) fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

/// The ability of `source` that states one rule.
fn rule_ability(
    query: RulesQuery<'_>,
    source: ObjectId,
    program: ProgramId,
) -> Result<&AbilityDefinition, EngineFault> {
    let current = query
        .current_characteristics_shared(source)
        .map_err(|_| EngineFault::Characteristics)?;
    current
        .abilities
        .iter()
        .filter_map(|ability| query.pack.catalog().ability(*ability))
        .find(|ability| ability.programs.continuous.contains(&program))
        .ok_or(EngineFault::AbilityDefinition)
}

/// The count rules that work now: the live static restrictions, without those
/// that a permanent holds for its graveyard, and those of graveyard cards
/// (rule 113.6b). A pack without such a graveyard rule visits no graveyard.
fn stated_rules(query: RulesQuery<'_>) -> Result<Vec<LiveStaticRestriction>, EngineFault> {
    let from_graveyards = query.pack.has_graveyard_count_rules();
    let mut rules = Vec::new();
    for restriction in query.live_static_restrictions()?.iter() {
        if !matches!(restriction.restriction, StaticRestriction::CountRule(_)) {
            continue;
        }
        let elsewhere = from_graveyards
            && restriction.fixed_player.is_none()
            && rule_ability(query, restriction.source, restriction.program)
                .is_ok_and(works_only_in_graveyard);
        if !elsewhere {
            rules.push(restriction.clone());
        }
    }
    if from_graveyards {
        for player in query.players_in_apnap_order() {
            for source in query.objects_in(query.location(ZoneKind::Graveyard, Some(player))) {
                graveyard_rules(query, player, *source, &mut rules)?;
            }
        }
    }
    Ok(rules)
}

/// The rules of one card in the graveyard of `player`. No effect gives a
/// graveyard card such an ability, so a card that does not print one is not
/// derived.
fn graveyard_rules(
    query: RulesQuery<'_>,
    player: PlayerId,
    source: ObjectId,
    rules: &mut Vec<LiveStaticRestriction>,
) -> Result<(), EngineFault> {
    let catalog = query.pack.catalog();
    let Some(object) = query.object(source) else {
        return Ok(());
    };
    let printed = object
        .representation
        .card_like()
        .and_then(crate::state::CardLikeRepresentation::card_definition)
        .and_then(|definition| query.pack.default_face(definition))
        .is_some_and(|face| {
            face.abilities
                .iter()
                .filter_map(|ability| catalog.ability(*ability))
                .any(works_only_in_graveyard)
        });
    if !printed {
        return Ok(());
    }
    let current = query
        .current_characteristics_shared(source)
        .map_err(|_| EngineFault::Characteristics)?;
    for ability in current
        .abilities
        .iter()
        .filter_map(|ability| catalog.ability(*ability))
        .filter(|ability| works_only_in_graveyard(ability))
    {
        let mut stated = query.pack.ability_static_restrictions(ability).peekable();
        if stated.peek().is_none()
            || !query.static_guard_holds(source, ability.programs.condition)?
        {
            continue;
        }
        rules.extend(stated.map(|(program, restriction)| LiveStaticRestriction {
            source,
            fixed_player: Some(player),
            effect: None,
            program,
            timestamp: object.entered_location_at,
            restriction: restriction.clone(),
        }));
    }
    Ok(())
}

/// Tokens of one definition that would be created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) struct Batch {
    pub definition: TokenDefId,
    pub count: i64,
    /// Whether these keep the copiable values of the creation that was asked.
    pub copy: bool,
    /// An ordinary copy supplied by a replacement, independent of any
    /// exceptions on the token that was originally requested.
    pub host: Option<ObjectId>,
    /// Whether these stand for tokens that the instruction asked for, itself
    /// or in place of them. What the instruction does with its tokens
    /// applies to them.
    pub asked: bool,
}

impl CountRules {
    /// What one creation of tokens by `controller` becomes. `matches` answers
    /// whether a token of a batch satisfies a predicate, which `holds` reads.
    pub(in crate::game) fn tokens(
        &self,
        query: RulesQuery<'_>,
        controller: PlayerId,
        asked: Batch,
        models: &[(ObjectId, ObjectId)],
        mut described: impl FnMut(
            Batch,
            &mut dyn FnMut(RulesQuery<'_>, ObjectId) -> Result<bool, EngineFault>,
        ) -> Result<bool, EngineFault>,
    ) -> Result<Vec<Batch>, EngineFault> {
        let mut batches = vec![asked];
        for rule in &self.rules {
            if !matches!(rule.event, CountEvent::Tokens | CountEvent::FirstTokens)
                || !stands(query, rule.by, rule.controller, Some(controller))
            {
                continue;
            }
            let mut matching = Vec::with_capacity(batches.len());
            for batch in &batches {
                matching.push(
                    batch.count > 0
                        && (rule.predicate.is_none()
                            || described(*batch, &mut |preview, id| satisfies(preview, rule, id))?),
                );
            }
            let total = batches
                .iter()
                .zip(&matching)
                .filter(|(_, matching)| **matching)
                .try_fold(0_i64, |total, (batch, _)| total.checked_add(batch.count))
                .ok_or(EngineFault::ProgramEvaluation)?;
            if total == 0 {
                continue;
            }
            let host = if rule.change == CountChange::MayCopyOtherCreature {
                Some(
                    models
                        .iter()
                        .find_map(|(source, creature)| {
                            (*source == rule.source).then_some(*creature)
                        })
                        .ok_or(EngineFault::InvalidInFlightChoices)?,
                )
            } else if rule.event == CountEvent::FirstTokens {
                Some(
                    query
                        .attached_object(rule.source)
                        .ok_or(EngineFault::Characteristics)?,
                )
            } else {
                None
            };
            apply_token_rule(rule, &mut batches, &matching, total, host)?;
        }
        Ok(batches)
    }
}

fn apply_token_rule(
    rule: &Applicable,
    batches: &mut Vec<Batch>,
    matching: &[bool],
    total: i64,
    host: Option<ObjectId>,
) -> Result<(), EngineFault> {
    let added = |count: i64, asked: bool| {
        rule.tokens
            .iter()
            .map(move |definition| Batch {
                definition: *definition,
                count,
                copy: false,
                host,
                asked,
            })
            .collect::<Vec<_>>()
    };
    let extend = |batches: &mut Vec<Batch>| {
        let mut kept = matching.iter();
        batches.retain(|_| !kept.next().copied().unwrap_or(false));
    };
    match rule.change {
        CountChange::Times(_) | CountChange::Plus(_) | CountChange::Half => {
            for (batch, matching) in batches.iter_mut().zip(matching) {
                if *matching {
                    batch.count = changed(batch.count, rule.change)?;
                }
            }
        }
        CountChange::Also => batches.extend(added(total, false)),
        CountChange::AlsoFixed(count) => batches.extend(added(i64::from(count), false)),
        CountChange::MayCopyAttached { .. } | CountChange::MayCopyOtherCreature => {
            let [definition] = rule.tokens.as_slice() else {
                return Err(EngineFault::AbilityDefinition);
            };
            // Preserve which tokens the instruction acts upon, including
            // when another rule added distinct tokens to the event.
            for (batch, matching) in batches.iter_mut().zip(matching) {
                if *matching {
                    batch.definition = *definition;
                    batch.copy = false;
                    batch.host = host;
                }
            }
        }
        CountChange::Instead | CountChange::Each => {
            let asked = batches
                .iter()
                .zip(matching)
                .any(|(batch, matching)| *matching && batch.asked);
            extend(batches);
            batches.extend(added(total, asked));
        }
        // A token rule computes no number and states no form.
        CountChange::Computed { .. } | CountChange::Becomes(_) | CountChange::KindsOfSource => {
            return Err(EngineFault::AbilityDefinition);
        }
    }
    Ok(())
}

/// The counters that an entering permanent gets (rules 122.6a and 614.12).
/// Its controller puts them, and an effect does so.
fn entry_counters(
    rules: &CountRules,
    query: RulesQuery<'_>,
    object: &mut ObjectState,
    first: &[ObjectId],
    used: &mut BTreeSet<EffectId>,
) -> Result<(), EngineFault> {
    let ObjectRole::Permanent(permanent) = &object.role else {
        return Ok(());
    };
    let controller = permanent.base_controller;
    // The permanent's own rules about itself apply as it enters (rule 614.12).
    let own = own_entry_rules(query, object)?;
    let with_own;
    let rules = if own.is_empty() {
        rules
    } else {
        with_own = rules.and(own);
        &with_own
    };
    // What the permanent becomes decides which counter rules describe it
    // (rules 614.12 and 616.1f).
    entry_forms(rules, query, object, controller)?;
    entry_additions(rules, query, object, controller, used)?;
    let mut changes = Vec::new();
    for (kind, amount) in &object.counters {
        let placement = Placement {
            recipient: Recipient::Entering(object),
            kind: *kind,
            by: Some(controller),
            effect: true,
        };
        if let Some(applying) = rules.counters(query, placement, first)? {
            changes.push((*kind, applying.amount(amount.get())?));
        }
    }
    for (kind, amount) in changes {
        if amount > 0 {
            object.counters.insert(kind, GameInt::from(amount));
        } else {
            object.counters.remove(&kind);
        }
    }
    // A keyword counter that a rule adds needs its time (rule 613.7c).
    if !crate::state::keyword_counter_stamps::matches_bag(
        &object.keyword_counter_stamps,
        &object.counters,
    ) {
        object.keyword_counter_stamps = crate::state::keyword_counter_stamps::initial(
            &object.counters,
            object.entered_location_at,
        );
    }
    Ok(())
}

/// Whether an event can add counters.
pub(in crate::game) fn counts(event: &MagicEventKind) -> bool {
    let entering = |object: &ObjectState| {
        matches!(object.role, ObjectRole::Permanent(_)) && !object.counters.is_empty()
    };
    if let MagicEventKind::ObjectCounterChanged { .. }
    | MagicEventKind::PlayerCounterChanged { .. } = event
    {
        return true;
    }
    if let MagicEventKind::LifeChanged { before, after, .. } = event {
        return after < before;
    }
    if let MagicEventKind::ObjectCreated { object, .. } = event {
        return entering(object);
    }
    if let MagicEventKind::ZoneChanged(batch) = event {
        return batch
            .transitions
            .iter()
            .flat_map(|transition| &transition.successors)
            .any(|successor| entering(&successor.object));
    }
    false
}

/// A counter that the staging of one batch has already changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Held {
    Object(ObjectId, CounterKindId),
    Player(GameInstanceId, PlayerId, CounterKindId),
    Life(GameInstanceId, PlayerId),
}

/// The replacement of the counter events of one batch, as each is staged.
#[derive(Default)]
pub(in crate::game) struct Staging {
    /// Gathered at the first counters of a run of events, so that a permanent
    /// does not apply to what enters with it (rule 614.12).
    rules: Option<CountRules>,
    /// The counters whose later events in this batch must start from the
    /// number that the state holds.
    touched: BTreeSet<Held>,
    /// One removal per effect for the entire current creation or move group.
    used: BTreeSet<EffectId>,
    /// Removal may wait for already allocated effect creations. Later groups
    /// in the same transaction cannot use such a rule again.
    retired: BTreeSet<EffectId>,
}

impl Staging {
    pub(in crate::game) fn finish_entries(
        &mut self,
        state: &MagicState,
        removals: &mut Vec<MagicEventKind>,
    ) -> Result<(), EngineFault> {
        if self.used.is_empty() {
            return Ok(());
        }
        for effect in std::mem::take(&mut self.used) {
            let before = state
                .effects()
                .get(effect)
                .ok_or(EngineFault::Characteristics)?;
            self.retired.insert(effect);
            removals.push(MagicEventKind::EffectRemoved {
                effect,
                before: Box::new(before.clone()),
            });
        }
        Ok(())
    }

    pub(in crate::game) fn apply(
        &mut self,
        state: &MagicState,
        environment: RulesEnvironment<'_>,
        event: &mut MagicEventKind,
    ) -> Result<(), EngineFault> {
        if !environment.pack.has_count_rules() || environment.counts_exempt() {
            return Ok(());
        }
        let brings = matches!(
            event,
            MagicEventKind::ZoneChanged(_) | MagicEventKind::ObjectCreated { .. }
        );
        if !counts(event) && !enters(event) && !wounds(event) {
            if brings
                || matches!(
                    event,
                    MagicEventKind::EffectCreated(_) | MagicEventKind::EffectRemoved { .. }
                )
            {
                self.rules = None;
            }
            return Ok(());
        }
        let query = environment
            .for_flow(state, state.active_flow_address())
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        if self.rules.is_none() {
            let mut rules = CountRules::gather(query)?;
            if !self.retired.is_empty() {
                rules.rules.retain(|rule| {
                    rule.one_use
                        .is_none_or(|effect| !self.retired.contains(&effect))
                });
            }
            self.rules = Some(rules);
        }
        // A permanent's own rule applies as it enters also when no rule is on
        // the battlefield.
        let Some(rules) = self
            .rules
            .as_ref()
            .filter(|rules| enters(event) || !rules.is_empty())
        else {
            return Ok(());
        };
        replace(
            rules,
            query,
            environment.count_order(),
            &mut self.touched,
            &mut self.used,
            event,
        )?;
        if brings {
            self.rules = None;
        }
        Ok(())
    }
}

/// The signed change of one counter event, with the number it starts from.
fn rebase(
    touched: &BTreeSet<Held>,
    held: Held,
    current: GameInt,
    before: &mut GameInt,
    after: &mut GameInt,
) -> Result<(), EngineFault> {
    if !touched.contains(&held) || *before == current {
        return Ok(());
    }
    let change = after
        .get()
        .checked_sub(before.get())
        .ok_or(EngineFault::ProgramEvaluation)?;
    *before = current;
    *after = GameInt::from(
        current
            .get()
            .checked_add(change)
            .ok_or(EngineFault::ProgramEvaluation)?
            .max(0),
    );
    Ok(())
}

/// As [`rebase`] for a life total, which can be less than zero.
fn rebase_life(
    touched: &BTreeSet<Held>,
    held: Held,
    current: GameInt,
    before: &mut GameInt,
    after: &mut GameInt,
) -> Result<(), EngineFault> {
    if !touched.contains(&held) || *before == current {
        return Ok(());
    }
    let change = after
        .get()
        .checked_sub(before.get())
        .ok_or(EngineFault::LifeOverflow)?;
    *before = current;
    *after = GameInt::from(
        current
            .get()
            .checked_add(change)
            .ok_or(EngineFault::LifeOverflow)?,
    );
    Ok(())
}

/// The number after the rules that apply to the counters of one event.
fn replaced(
    rules: &CountRules,
    query: RulesQuery<'_>,
    placement: Placement<'_>,
    first: &[ObjectId],
    before: GameInt,
    after: GameInt,
) -> Result<Option<GameInt>, EngineFault> {
    let amount = after
        .get()
        .checked_sub(before.get())
        .ok_or(EngineFault::ProgramEvaluation)?;
    if amount <= 0 {
        return Ok(None);
    }
    let Some(applying) = rules.counters(query, placement, first)? else {
        return Ok(None);
    };
    before
        .get()
        .checked_add(applying.amount(amount)?)
        .map(|after| Some(GameInt::from(after)))
        .ok_or(EngineFault::ProgramEvaluation)
}

fn replace(
    rules: &CountRules,
    query: RulesQuery<'_>,
    first: &[ObjectId],
    touched: &mut BTreeSet<Held>,
    used: &mut BTreeSet<EffectId>,
    event: &mut MagicEventKind,
) -> Result<(), EngineFault> {
    let effect = query.active_flow().stack.resolving.is_some();
    if let MagicEventKind::ObjectCounterChanged {
        object,
        kind,
        before,
        after,
        by,
    } = event
    {
        let held = Held::Object(*object, *kind);
        let current = query
            .object(*object)
            .and_then(|object| object.counters.get(kind))
            .copied()
            .unwrap_or(GameInt::ZERO);
        rebase(touched, held, current, before, after)?;
        let placement = Placement {
            recipient: Recipient::Permanent(*object),
            kind: *kind,
            by: *by,
            effect,
        };
        if let Some(number) = replaced(rules, query, placement, first, *before, *after)? {
            *after = number;
            touched.insert(held);
        }
    } else if let MagicEventKind::PlayerCounterChanged {
        game,
        player,
        kind,
        before,
        after,
    } = event
    {
        let held = Held::Player(*game, *player, *kind);
        let current = query
            .player(*player)
            .and_then(|player| player.counters.get(kind))
            .copied()
            .unwrap_or(GameInt::ZERO);
        rebase(touched, held, current, before, after)?;
        let placement = Placement {
            recipient: Recipient::Player(*player),
            kind: *kind,
            by: Some(super::counter_actor::resolving_controller(query).unwrap_or(*player)),
            effect,
        };
        if let Some(number) = replaced(rules, query, placement, first, *before, *after)? {
            *after = number;
            touched.insert(held);
        }
    } else if let MagicEventKind::DamageDealt(damage) = event {
        damage_counters(rules, query, first, damage)?;
    } else if let MagicEventKind::LifeChanged {
        game,
        player,
        before,
        after,
    } = event
    {
        let held = Held::Life(*game, *player);
        let current = query.player(*player).map_or(*before, |player| player.life);
        rebase_life(touched, held, current, before, after)?;
        let lost = before
            .get()
            .checked_sub(after.get())
            .ok_or(EngineFault::LifeOverflow)?;
        let number = rules.life_lost(query, *player, lost)?;
        if number != lost {
            *after = before
                .checked_sub(GameInt::from(number))
                .map_err(|_| EngineFault::LifeOverflow)?;
            touched.insert(held);
        }
    } else if let MagicEventKind::ObjectCreated { object, .. } = event {
        entry_counters(rules, query, object, first, used)?;
        // A later event of the batch was planned without the counters that a
        // rule gives here, so it starts from the number that the token has.
        for kind in object.counters.keys() {
            touched.insert(Held::Object(object.id, *kind));
        }
    } else if let MagicEventKind::ZoneChanged(batch) = event {
        for successor in batch
            .transitions
            .iter_mut()
            .flat_map(|transition| &mut transition.successors)
        {
            entry_counters(rules, query, &mut successor.object, first, used)?;
        }
    }
    Ok(())
}

/// One placement of counters by a source that dealt damage, on one recipient.
struct Dealt {
    by: Option<PlayerId>,
    recipient: DealtTo,
    kind: CounterKindId,
    amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum DealtTo {
    Player(GameInstanceId, PlayerId),
}

pub(super) fn source_controller(
    query: RulesQuery<'_>,
    source: &ObjectReference,
) -> Option<PlayerId> {
    match source {
        ObjectReference::Live(object) => query.controller(*object),
        ObjectReference::LastKnown(known) => query
            .last_known(*known)
            .and_then(|known| known.characteristics.controller),
    }
}

/// The poison counters that infect damage and toxic gave players (rules 120.3
/// and 702.164c). The source's controller puts them. The damage event holds
/// the changed numbers of its creatures.
fn dealt(
    query: RulesQuery<'_>,
    damage: &DamageEvent,
    toxic: &[MagicEventKind],
) -> Result<Vec<Dealt>, EngineFault> {
    let mut dealt = Vec::new();
    for assignment in &damage.assignments {
        let Some(infect) = &assignment.infect else {
            continue;
        };
        let by = source_controller(query, &assignment.source);
        for recipient in &assignment.recipients {
            if let DamageRecipient::Player {
                game,
                player,
                amount,
            } = recipient
                && !infect.creatures_only
            {
                dealt.push(Dealt {
                    by,
                    recipient: DealtTo::Player(*game, *player),
                    kind: super::counter_kind::POISON_COUNTER,
                    amount: amount.get(),
                });
            }
        }
    }
    for event in toxic {
        let MagicEventKind::PlayerCounterChanged {
            game,
            player,
            kind,
            before,
            after,
        } = event
        else {
            return Err(EngineFault::Proposal);
        };
        let by = damage
            .assignments
            .iter()
            .filter(|assignment| assignment.combat)
            .find(|assignment| {
                assignment.recipients.iter().any(|recipient| {
                    matches!(recipient, DamageRecipient::Player { player: hit, .. } if hit == player)
                })
            })
            .and_then(|assignment| source_controller(query, &assignment.source));
        dealt.push(Dealt {
            by,
            recipient: DealtTo::Player(*game, *player),
            kind: *kind,
            amount: after
                .get()
                .checked_sub(before.get())
                .ok_or(EngineFault::ProgramEvaluation)?,
        });
    }
    Ok(dealt)
}

/// The counter events that the count rules add to, or take from, the counters
/// that damage has just given. Damage is not an effect.
pub(in crate::game) fn after_damage(
    state: &MagicState,
    environment: RulesEnvironment<'_>,
    damage: &DamageEvent,
    toxic: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if !environment.pack.has_count_rules() {
        return Ok(Vec::new());
    }
    let query = environment
        .for_flow(state, state.active_flow_address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let rules = CountRules::gather(query)?;
    if rules.is_empty() {
        return Ok(Vec::new());
    }
    let mut changes = BTreeMap::<(DealtTo, CounterKindId), i64>::new();
    for dealt in dealt(query, damage, toxic)? {
        let DealtTo::Player(_, player) = dealt.recipient;
        let recipient = Recipient::Player(player);
        let placement = Placement {
            recipient,
            kind: dealt.kind,
            by: dealt.by,
            effect: false,
        };
        let Some(applying) = rules.counters(query, placement, environment.count_order())? else {
            continue;
        };
        let more = applying
            .amount(dealt.amount)?
            .checked_sub(dealt.amount)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let change = changes.entry((dealt.recipient, dealt.kind)).or_insert(0);
        *change = change
            .checked_add(more)
            .ok_or(EngineFault::ProgramEvaluation)?;
    }
    let mut events = Vec::new();
    for ((recipient, kind), more) in changes {
        if more == 0 {
            continue;
        }
        let DealtTo::Player(game, player) = recipient;
        let held = query
            .player(player)
            .and_then(|player| player.counters.get(&kind))
            .copied()
            .unwrap_or(GameInt::ZERO);
        let after = GameInt::from(
            held.get()
                .checked_add(more)
                .ok_or(EngineFault::ProgramEvaluation)?
                .max(0),
        );
        events.push(MagicEventKind::PlayerCounterChanged {
            game,
            player,
            kind,
            before: held,
            after,
        });
    }
    Ok(events)
}

/// The question of one counter event whose rules give different numbers in
/// different orders.
struct Question {
    chooser: PlayerId,
    sources: Vec<(ObjectId, CountChange)>,
}

const fn choice_of(change: CountChange) -> ReplacementChoiceKind {
    match change {
        CountChange::Times(_) => ReplacementChoiceKind::CountMultiplied,
        // A form changes no number, so no order of numbers asks about it.
        CountChange::Plus(_)
        | CountChange::AlsoFixed(_)
        | CountChange::Computed { .. }
        | CountChange::Becomes(_)
        | CountChange::KindsOfSource => ReplacementChoiceKind::CountIncreased,
        CountChange::Half => ReplacementChoiceKind::CountHalved,
        CountChange::MayCopyAttached { .. } => ReplacementChoiceKind::CopyAttachedTokens,
        CountChange::MayCopyOtherCreature => ReplacementChoiceKind::MayCopyCreatureTokens,
        CountChange::Also | CountChange::Instead | CountChange::Each => {
            ReplacementChoiceKind::CountOfTokens
        }
    }
}

/// The counters that a planned event would put, with what would get them.
fn planned_placements<'a>(
    query: RulesQuery<'_>,
    event: &'a MagicEventKind,
) -> Vec<(Placement<'a>, i64)> {
    let effect = true;
    let resolving = super::counter_actor::resolving_controller(query);
    let entering = |object: &'a ObjectState| {
        let by = match &object.role {
            ObjectRole::Permanent(permanent) => Some(permanent.base_controller),
            ObjectRole::ZoneCard
            | ObjectRole::Spell(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::Emblem { .. }
            | ObjectRole::InherentAbility(_) => None,
        };
        by.into_iter().flat_map(move |by| {
            object.counters.iter().map(move |(kind, amount)| {
                (
                    Placement {
                        recipient: Recipient::Entering(object),
                        kind: *kind,
                        by: Some(by),
                        effect,
                    },
                    amount.get(),
                )
            })
        })
    };
    if let MagicEventKind::ObjectCounterChanged {
        object,
        kind,
        before,
        after,
        by,
    } = event
    {
        let placement = Placement {
            recipient: Recipient::Permanent(*object),
            kind: *kind,
            by: by.or(resolving),
            effect,
        };
        return vec![(placement, after.get().saturating_sub(before.get()))];
    }
    if let MagicEventKind::PlayerCounterChanged {
        player,
        kind,
        before,
        after,
        ..
    } = event
    {
        let placement = Placement {
            recipient: Recipient::Player(*player),
            kind: *kind,
            by: resolving.or(Some(*player)),
            effect,
        };
        return vec![(placement, after.get().saturating_sub(before.get()))];
    }
    if let MagicEventKind::ObjectCreated { object, .. } = event {
        return entering(object).collect();
    }
    if let MagicEventKind::ZoneChanged(batch) = event {
        return batch
            .transitions
            .iter()
            .flat_map(|transition| &transition.successors)
            .flat_map(|successor| entering(&successor.object))
            .collect();
    }
    Vec::new()
}

/// The players who mill in the plan of the resolving instruction, in turn
/// order from the active player (rule 101.4).
fn millers(engine: &MagicEngine, plan: &BoundaryPlan) -> Result<Vec<PlayerId>, EngineFault> {
    if !super::resolution_evaluation::resolving_mills(engine)? {
        return Ok(Vec::new());
    }
    let query = engine.rules_query();
    let batches = [
        &plan.before_zone_change_batches,
        &plan.middle_zone_change_batches,
        &plan.zone_change_batches,
    ];
    let moved: BTreeSet<_> = batches
        .into_iter()
        .flatten()
        .flatten()
        .map(|request| request.object)
        .collect();
    Ok(query
        .players_in_turn_order()
        .into_iter()
        .filter(|player| {
            let library = query.location(ZoneKind::Library, Some(*player));
            query
                .objects_in(library)
                .iter()
                .any(|card| moved.contains(card))
        })
        .collect())
}

/// The order in which the players of a resolving instruction apply the rules
/// to its counters and mills, with the next question that has no answer (rule 616.1).
/// One answer settles every event of the instruction that its rule reads.
pub(in crate::game) fn plan_command(
    engine: &MagicEngine,
    source: &RulesSource,
    plan: &BoundaryPlan,
) -> Result<(Vec<ObjectId>, Option<PendingOrder>), EngineFault> {
    let mut first = Vec::new();
    let cursor = super::life_replacement::pending(engine);
    if !engine.pack.has_count_rules()
        || (engine.in_flight.is_some() && cursor.is_none())
        || !matches!(source, RulesSource::Object(ObjectReference::Live(object))
            if super::life_replacement::pending_stack_object(engine) == Some(*object))
    {
        return Ok((first, None));
    }
    let query = engine.rules_query();
    let rules = CountRules::gather(query)?;
    if rules.is_empty() {
        return Ok((first, None));
    }
    let mut answers = order_answers(cursor).peekable();
    let mut occurrence = 0_u32;
    if query.pack.runtime_index.has_first_token_rules()
        && let Some(order) = token_order::pending(
            &rules,
            query,
            plan,
            &mut answers,
            &mut occurrence,
            None,
            &[],
        )?
    {
        return Ok((first, Some(order)));
    }
    for miller in millers(engine, plan)? {
        let applying = Applying {
            chooser: miller,
            rules: rules.mills(query, miller),
        };
        // The difference of two orders does not depend on the number.
        if applying.sources().len() < 2 || !applying.order_matters(1)? {
            continue;
        }
        let question = Question {
            chooser: miller,
            sources: applying.sources(),
        };
        let proposal = RuleReplacementProposal::CountedEvent {
            player: miller,
            occurrence,
        };
        let options = options(&question)?;
        let Some(answer) = answers.next() else {
            return Ok((first, Some(PendingOrder { proposal, options })));
        };
        if !answer.is_valid()
            || answer.proposal != proposal
            || !question
                .sources
                .iter()
                .any(|(source, _)| orders_mill(answer, miller, *source))
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        occurrence = occurrence
            .checked_add(1)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
    }
    let events = [&plan.before, &plan.middle, &plan.post_middle, &plan.after];
    for event in events.into_iter().flatten() {
        for (placement, amount) in planned_placements(query, event) {
            if amount <= 0 {
                continue;
            }
            let asked = ask_order(
                &rules,
                query,
                (placement, amount),
                &mut first,
                &mut answers,
                &mut occurrence,
            )?;
            if asked.is_some() {
                return Ok((first, asked));
            }
        }
    }
    if answers.next().is_some() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok((first, None))
}

/// The question of one placement of counters that has no answer (rule 616.1),
/// or the answered rule added to `first`.
fn ask_order<'a>(
    rules: &CountRules,
    query: RulesQuery<'_>,
    (placement, amount): (Placement<'_>, i64),
    first: &mut Vec<ObjectId>,
    answers: &mut impl Iterator<Item = &'a RuleReplacementSelection>,
    occurrence: &mut u32,
) -> Result<Option<PendingOrder>, EngineFault> {
    loop {
        let Some(applying) = rules.counters(query, placement, first)? else {
            return Ok(None);
        };
        // After one rule is chosen the others are looked at again (rule
        // 616.1f).
        let (amount, rest) = applying.without(first, amount)?;
        let sources = rest.sources();
        if sources.len() < 2 || !rest.order_matters(amount)? {
            return Ok(None);
        }
        let question = Question {
            chooser: rest.chooser,
            sources,
        };
        let proposal = RuleReplacementProposal::CountedEvent {
            player: question.chooser,
            occurrence: *occurrence,
        };
        let options = options(&question)?;
        let Some(answer) = answers.next() else {
            return Ok(Some(PendingOrder { proposal, options }));
        };
        let chosen = answer.selected.and_then(|selected| selected.source);
        let Some(chosen) = chosen.filter(|chosen| {
            answer.is_valid()
                && answer.proposal == proposal
                && question.sources.iter().any(|(source, _)| source == chosen)
        }) else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        first.push(chosen);
        *occurrence = occurrence
            .checked_add(1)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
    }
}

/// The order of the rules for the counters that a resolving permanent spell
/// enters with, with the next question that has no answer (rules 616.1 and
/// 122.6a). Its controller puts them and is asked. The permanent's own rules
/// have no object to name and keep their default place.
pub(in crate::game) fn plan_entry(
    engine: &MagicEngine,
    events: &[MagicEventKind],
) -> Result<(Vec<ObjectId>, Option<PendingOrder>), EngineFault> {
    let mut first = Vec::new();
    let cursor = super::life_replacement::pending(engine);
    if !engine.pack.has_count_rules() || (engine.in_flight.is_some() && cursor.is_none()) {
        return Ok((first, None));
    }
    let query = engine.rules_query();
    let rules = CountRules::gather(query)?;
    if rules.is_empty() {
        return Ok((first, None));
    }
    let mut answers = order_answers(cursor);
    let mut occurrence = 0_u32;
    let batches = events.iter().filter_map(|event| {
        if let MagicEventKind::ZoneChanged(batch) = event {
            Some(batch)
        } else {
            None
        }
    });
    let entering = batches
        .flat_map(|batch| &batch.transitions)
        .flat_map(|transition| &transition.successors)
        .map(|successor| &successor.object);
    for object in entering {
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        for (kind, amount) in &object.counters {
            let placement = Placement {
                recipient: Recipient::Entering(object),
                kind: *kind,
                by: Some(permanent.base_controller),
                effect: true,
            };
            let asked = ask_order(
                &rules,
                query,
                (placement, amount.get()),
                &mut first,
                &mut answers,
                &mut occurrence,
            )?;
            if asked.is_some() {
                return Ok((first, asked));
            }
        }
    }
    if answers.next().is_some() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok((first, None))
}

fn order_answers(
    cursor: Option<&InFlightAction>,
) -> impl Iterator<Item = &RuleReplacementSelection> {
    cursor
        .into_iter()
        .flat_map(|cursor| &cursor.rule_replacement_selections)
        .filter(|answer| {
            matches!(
                answer.proposal,
                RuleReplacementProposal::CountedEvent { .. }
                    | RuleReplacementProposal::TokenCreation { .. }
            )
        })
}

fn options(question: &Question) -> Result<Vec<PendingReplacementOption>, EngineFault> {
    question
        .sources
        .iter()
        .enumerate()
        .map(|(index, (source, change))| {
            Ok(PendingReplacementOption {
                id: u32::try_from(index + 1).map_err(|_| EngineFault::InvalidInFlightChoices)?,
                kind: choice_of(*change),
                source: Some(*source),
                effect: None,
            })
        })
        .collect()
}

/// A pending order question names permanents whose count rules apply.
pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    player: PlayerId,
    occurrence: u32,
    offered: &[PendingReplacementOption],
) -> Result<(), EngineFault> {
    let rules = CountRules::gather(engine.rules_query())?;
    let mut sources = BTreeSet::new();
    let offered_rules = offered.iter().enumerate().all(|(index, option)| {
        usize::try_from(option.id).ok() == Some(index + 1)
            && option.effect.is_none()
            && option.source.is_some_and(|source| {
                sources.insert(source)
                    && rules.rules.iter().any(|rule| {
                        rule.source == source
                            && (rule.event.puts_counters() || rule.event == CountEvent::Mill)
                            && choice_of(rule.change) == option.kind
                    })
            })
    });
    let answered = cursor
        .rule_replacement_selections
        .iter()
        .filter_map(|answer| {
            if let RuleReplacementProposal::CountedEvent { occurrence, .. }
            | RuleReplacementProposal::TokenCreation { occurrence, .. } = answer.proposal
            {
                Some(occurrence)
            } else {
                None
            }
        });
    if cursor.subject != InFlightSubject::TurnBoundary
        || cursor.evaluation.is_some()
        || super::life_replacement::pending_stack_object(engine).is_none()
        || cursor.decision_player != player
        || offered.len() < 2
        || !offered_rules
        || !answered.eq(0..occurrence)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

#[path = "counted_token_order.rs"]
mod token_order;
pub(in crate::game) use token_order::{
    evaluated as evaluated_creation, validate as validate_creation,
};

#[cfg(test)]
#[path = "counted_replacement_graveyard_tests.rs"]
mod graveyard_tests;
