//! The atoms of a static ability's affected set that its selector cannot
//! state. The filter owner lowers them to the shared object predicate, which
//! the engine tests beside the other fields of the selector.
//!
//! One rule bounds what the predicate reads (rule 613.8): a contribution in
//! layer N reads only facts that layers 1 to N-1 settle, or facts that no
//! layer changes. So the ability cannot change which objects it affects, and
//! the set that its first layer finds stays the same in the later ones (rule
//! 613.6).
//!
//! Work: one test of each atom for one object and one contribution.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    EntryValueKind, ObjectNumber, ObjectPredicate, ObjectQuality, ObjectStateFact, Operation,
    Program, ProgramKind, ProhibitedAct, SharedQuality,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::filter::{self, Input, Reads};
use super::{Affected, Atoms, NodeStatic, StaticObjectRelation, selector};
use crate::TargetSpecPredicateInput;
use crate::ability_spec::SelectionPredicateSpec;
use vizier_content_magic::{StaticObjectFilter, StaticOperation};

/// The block rules over a predicate: "can't be blocked by ..." keeps its
/// owner, and "can't block ..." tests each attacker (rule 509.1b). `None`
/// leaves the rule to the closed rules, which record their own refusal.
pub(super) fn static_block(
    lowering: &mut Lowering,
    rule: &ir::RuleChange,
) -> Lowered<Option<Program>> {
    // Blockers that a number of the source describes are read with each
    // pair, which the reader without inputs does not hold.
    if let ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(blockers)) = rule
        && lowering
            .trial(|lowering| super::super::continuous::static_block(lowering, rule))
            .is_none()
        && let Some(program) = lowering
            .trial(|lowering| described(lowering, blockers, ProhibitedAct::BlockAffected))
            .flatten()
    {
        return Ok(Some(program));
    }
    if let Some(program) = super::super::continuous::static_block(lowering, rule)? {
        return Ok(Some(program));
    }
    if lowering
        .trial(|lowering| super::super::rule_change::lower(lowering, rule))
        .is_none()
        && let Some(program) = super::super::rule_change::player_combat::lower(lowering, rule)
            .or_else(|| super::super::rule_change::targeting::lower(lowering, rule))
    {
        return Ok(Some(program));
    }
    // A requirement about every creature has a closed form (rule 509.1c).
    if let ir::RuleChange::AttachOnlyTo(hosts) = rule {
        return attach_only_to(lowering, hosts).map(Some);
    }
    // "If it attacks, those creatures attack if able": the rule describes
    // the other creatures of the declaration (rule 508.1d).
    if let ir::RuleChange::AttackDrags(followers) = rule {
        return Ok(lowering
            .trial(|lowering| described(lowering, followers, ProhibitedAct::DragsAttackers))
            .flatten());
    }
    if let Some(program) = companions(lowering, rule) {
        return Ok(Some(program));
    }
    if let ir::RuleChange::RequireCombat {
        action: ir::ObjectAction::BeBlocked(blockers),
        amount,
    } = rule
    {
        // A rule that the closed form states keeps that form. A condition
        // cannot guard the closed form, so a gated rule takes the described
        // one.
        if !lowering.guards.conditional
            && lowering
                .trial(|lowering| super::super::rule_change::lower(lowering, rule))
                .is_some()
        {
            return Ok(None);
        }
        return Ok(required_blockers(lowering, blockers, amount));
    }
    let ir::RuleChange::Prohibit(ir::ObjectAction::Block(attackers)) = rule else {
        return Ok(None);
    };
    if lowering
        .trial(|lowering| super::super::rule_change::lower(lowering, rule))
        .is_some()
    {
        return Ok(None);
    }
    Ok(lowering
        .trial(|lowering| described(lowering, attackers, ProhibitedAct::BlockByAffected))
        .flatten())
}

/// "Can't attack unless a black or green creature also attacks" (rules
/// 508.1c and 509.1b). A minimum of any other creatures keeps the closed
/// form of the rule.
fn companions(lowering: &mut Lowering, rule: &ir::RuleChange) -> Option<Program> {
    let ir::RuleChange::CombatGroup {
        role,
        participants,
        others_only: true,
        comparison: ir::Comparison::Greater,
        amount: ir::Expr::Constant(0),
    } = rule
    else {
        return None;
    };
    if matches!(
        participants,
        ir::ObjectFilter::Any
            | ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)
    ) {
        return None;
    }
    let act = match role {
        ir::CombatRole::Attacker => ProhibitedAct::AttackNeedsCompanion,
        ir::CombatRole::Blocker => ProhibitedAct::BlockNeedsCompanion,
        ir::CombatRole::BlockedAttacker => return None,
    };
    lowering
        .trial(|lowering| described(lowering, participants, act))
        .flatten()
}

/// "This Equipment can be attached only to a creature with ..." (rules 301.5
/// and 704.5n): the shared object predicate tested on each candidate host.
fn attach_only_to(lowering: &mut Lowering, hosts: &ir::ObjectFilter) -> Lowered<Program> {
    let mut scope = Scope::default();
    let lowered = lowering.field("AttachOnlyTo", |lowering| {
        filter::lower_reading(lowering, &mut scope, Reads::default(), hosts)
    })?;
    let admitted = lowered
        .inputs
        .iter()
        .all(|input| matches!(input, Input::Subtype(_)));
    let Some(predicate) = lowered.predicate.filter(|predicate| {
        admitted && vizier_content_magic::blocker_predicate_is_supported(predicate)
    }) else {
        return Err(lowering.refuse(
            "ObjectFilter",
            hosts,
            NodeCapability::Engine("attach restriction over described permanents"),
        ));
    };
    let inputs = filter::registers(lowering, &mut scope, lowered.inputs)?;
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::AttachOnlyTo,
        predicate: Some(predicate),
        inputs,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// "All Walls able to block this creature do so" and "must be blocked by a
/// Dalek if able" (rule 509.1c). `None` leaves a rule about every creature,
/// or about every creature with flying, to its closed form, and the rest to
/// the rules that refuse.
fn required_blockers(
    lowering: &mut Lowering,
    blockers: &ir::ObjectFilter,
    amount: &ir::RequirementAmount,
) -> Option<Program> {
    let each = matches!(amount, ir::RequirementAmount::Each);
    let closed_flying = !lowering.guards.conditional && each && filter::flying_creatures(blockers);
    if matches!(blockers, ir::ObjectFilter::Any) || closed_flying {
        return None;
    }
    let one = matches!(
        amount,
        ir::RequirementAmount::AtLeast(ir::Expr::Constant(1))
    );
    if !each && !one {
        return None;
    }
    lowering
        .trial(|lowering| described(lowering, blockers, ProhibitedAct::RequireBlockBy { each }))
        .flatten()
}

/// "Can't be blocked by" on a described group. The group reader holds the
/// described form alone, so a filter that a closed rule names takes it too
/// (rule 509.1b).
pub(super) fn group_block(
    lowering: &mut Lowering,
    rule: &ir::RuleChange,
) -> Lowered<Option<Program>> {
    let ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(blockers)) = rule else {
        return Ok(None);
    };
    // The other half of a minimum of blockers stays a rule, which the owner
    // of the pair reads.
    if matches!(blockers, ir::ObjectFilter::Any)
        || matches!(
            lowering.trial(|lowering| super::super::rule_change::lower(lowering, rule)),
            Some(super::super::rule_change::Rule::BlockersMustBeCreatures)
        )
    {
        return Ok(None);
    }
    // A predicate that reads a number of the source, as "with power less
    // than this creature's power", is read with each pair.
    if let Some(program) =
        lowering.trial(|lowering| super::super::continuous::block_contribution(lowering, blockers))
    {
        return Ok(Some(program));
    }
    if let Some(program) = lowering
        .trial(|lowering| described(lowering, blockers, ProhibitedAct::BlockAffected))
        .flatten()
    {
        return Ok(Some(program));
    }
    super::super::continuous::block_contribution(lowering, blockers).map(Some)
}

/// The inputs of this program are subtype words, the controller of the
/// source and numbers of the source or its host, which the engine binds as it
/// reads the other creature of the pair.
pub(in crate::oracle_node) fn described(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    act: ProhibitedAct,
) -> Lowered<Option<Program>> {
    let mut scope = Scope::default();
    scope.bindings.source = super::super::bindings::SourceBinding::Available;
    let reads = Reads {
        rule_numbers: true,
        ..Reads::default()
    };
    let lowered = filter::lower_reading(lowering, &mut scope, reads, filter)?;
    let Some(predicate) = lowered.predicate else {
        return Ok(None);
    };
    let bound = lowered.inputs.iter().all(|input| {
        matches!(
            input,
            Input::Subtype(_) | Input::Controller | Input::Register(_)
        )
    });
    if !bound {
        return Ok(None);
    }
    let inputs = filter::registers(lowering, &mut scope, lowered.inputs)?;
    scope.emitter.push(Operation::EmitProhibition {
        act,
        predicate: Some(predicate),
        inputs,
    });
    let program = scope.emitter.finish(ProgramKind::ContinuousContribution);
    // The decoder holds what the engine can read.
    Ok(vizier_content_magic::decode_static_operation(&program)
        .is_ok()
        .then_some(program))
}

/// The affected set of `plain`, or else the same set of battlefield
/// permanents with the shared predicate. The refusals are those of the
/// reading that says most about the filter.
pub(super) fn or_predicate(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
    plain: impl Fn(&mut Lowering) -> Lowered<Affected>,
) -> Lowered<Affected> {
    let selected = select(lowering, affected, changes, plain)?;
    // Static abilities can themselves goad. Only the blocker restriction
    // reader asks this question after those abilities have settled.
    if let Affected::Selector(selector) = &selected
        && selector.object_filter == Some(StaticObjectFilter::State(ObjectStateFact::Goaded))
        && !matches!(
            changes,
            [ir::Change::Rule(ir::RuleChange::Prohibit(
                ir::ObjectAction::Block(ir::ObjectFilter::Any)
            ))]
        )
    {
        return Err(lowering.refuse(
            "EffectSubjects",
            affected,
            NodeCapability::Engine("goaded selector outside a blocking restriction"),
        ));
    }
    Ok(selected)
}

fn select(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
    plain: impl Fn(&mut Lowering) -> Lowered<Affected>,
) -> Lowered<Affected> {
    if let Some(affected) = lowering.trial(&plain) {
        return Ok(affected);
    }
    let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent | ir::ObjectKind::Any,
        filter,
    }) = affected
    else {
        return plain(lowering);
    };
    let Some((atoms, residual)) = split(lowering, filter) else {
        return plain(lowering);
    };
    lowering.field("Objects", |lowering| {
        lowering.field("Zone", |lowering| {
            lowering.field("filter", |lowering| {
                with_predicate(lowering, atoms, residual, changes)
            })
        })
    })
}

/// A change that only gives the object an ability.
fn grants_an_ability(change: &ir::Change) -> bool {
    matches!(change, ir::Change::GrantAbility(..))
        || matches!(change, ir::Change::GrantKeyword(keyword)
            if !matches!(keyword, ir::Keyword::Protection(..)))
}

/// A keyword test must follow grants and removals in layer 6. The affected
/// set cannot depend on a fact that its own contribution changes.
pub(super) fn permits_changes(atoms: &Atoms, changes: &[ir::Change]) -> bool {
    match atoms.object_filter {
        // A grant of layer 6 waits for the keywords that the layer
        // leaves each object.
        Some(StaticObjectFilter::HasKeyword(_)) => {
            changes.iter().all(grants_an_ability)
                || (atoms.types == [super::PermanentType::Creature]
                    && matches!(
                        changes,
                        [ir::Change::Pump {
                            power: ir::Expr::Constant(_),
                            toughness: ir::Expr::Constant(_)
                        }]
                    ))
        }
        Some(StaticObjectFilter::HasToxic) => {
            matches!(changes, [ir::Change::GrantKeyword(_)])
                && changes.iter().all(grants_an_ability)
        }
        Some(StaticObjectFilter::Modified) => {
            atoms.types == [super::PermanentType::Creature]
                && matches!(
                    changes,
                    [ir::Change::GrantKeyword(
                        ir::Keyword::Lifelink
                            | ir::Keyword::Haste
                            | ir::Keyword::Trample
                            | ir::Keyword::Vigilance
                    )]
                )
        }
        None
        | Some(
            StaticObjectFilter::AnyCounter
            | StaticObjectFilter::AttackingLastChosenPlayer
            | StaticObjectFilter::Counter(_)
            | StaticObjectFilter::State(_),
        ) => true,
    }
}

/// The conjuncts that the selector states, and the others. `None` is a filter
/// with no other conjunct, which the predicate cannot help.
fn split(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Option<(Atoms, Vec<ir::ObjectFilter>)> {
    let mut conjuncts = Vec::new();
    flatten(filter, &mut conjuncts);
    let mut atoms = Atoms::default();
    let mut residual = Vec::new();
    for conjunct in conjuncts {
        // The selector's keyword and modification tests are for single
        // changes; the predicate states them for every later layer.
        let deferred = matches!(
            conjunct,
            ir::ObjectFilter::HasKeyword(..)
                | ir::ObjectFilter::HasKeywordFamily(..)
                | ir::ObjectFilter::Modified
        );
        let mut next = atoms.clone();
        if !deferred
            && lowering
                .trial(|lowering| next.add(lowering, conjunct, false))
                .is_some()
        {
            atoms = next;
        } else {
            residual.push(conjunct.clone());
        }
    }
    // One relation holds either the relation to the source or another one.
    if atoms.relation.is_some() {
        let source = ir::ObjectFilter::SameObject(ir::ObjectRef::Source);
        if std::mem::take(&mut atoms.other) {
            residual.push(ir::ObjectFilter::Not(Box::new(source)));
        }
        if std::mem::take(&mut atoms.token) {
            residual.push(ir::ObjectFilter::Token);
        }
        if std::mem::take(&mut atoms.nontoken) {
            residual.push(ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::Token)));
        }
    }
    (!residual.is_empty()).then_some((atoms, residual))
}

pub(super) fn flatten<'a>(filter: &'a ir::ObjectFilter, conjuncts: &mut Vec<&'a ir::ObjectFilter>) {
    if let ir::ObjectFilter::AllOf(members) = filter {
        for member in members {
            flatten(member, conjuncts);
        }
    } else {
        conjuncts.push(filter);
    }
}

fn with_predicate(
    lowering: &mut Lowering,
    mut atoms: Atoms,
    mut residual: Vec<ir::ObjectFilter>,
    changes: &[ir::Change],
) -> Lowered<Affected> {
    let filter = if residual.len() == 1 {
        residual.remove(0)
    } else {
        ir::ObjectFilter::AllOf(residual)
    };
    let refuse = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("ObjectFilter", &filter, NodeCapability::Engine(gap))
    };
    // A landwalk restriction names its recipients apart from a selector, and
    // a chosen type or color selects creatures alone.
    let types = std::mem::take(&mut atoms.types);
    if atoms.landwalk_family
        || matches!(
            atoms.relation,
            Some(StaticObjectRelation::ChosenCreatureType | StaticObjectRelation::ChosenColor)
        ) && types != [super::PermanentType::Creature]
    {
        return Err(refuse(lowering, "predicate in a static selector"));
    }
    if atoms.relation.is_none() {
        atoms.relation = Some(atoms.source_relation());
    }
    let mut selected = selector(types, atoms);
    // This selector reads a supertype but changes only creature subtypes in
    // layer 4. The later base change must keep the layer-4 recipients.
    let same_type_layer = selected
        == selector(
            vec![super::PermanentType::Creature],
            Atoms {
                controller: Some(super::StaticControllerScope::EnchantedPlayer),
                relation: Some(StaticObjectRelation::Any),
                ..Atoms::default()
            },
        )
        && matches!(&filter, ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::Supertype(_)))
        && clear_creature_types_with_base(changes);
    selected.predicate =
        predicate_with_layer_exception(lowering, &filter, changes, false, same_type_layer)?;
    Ok(Affected::Selector(Box::new(selected)))
}

/// The shared predicate of the atoms that the selector does not state, with
/// its inputs. Each atom is settled before the first layer of the changes.
pub(super) fn predicate_of(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    changes: &[ir::Change],
    card_subtypes: bool,
) -> Lowered<Option<Box<SelectionPredicateSpec>>> {
    predicate_with_layer_exception(lowering, filter, changes, card_subtypes, false)
}

/// Only this combination keeps card types and supertypes while clearing the
/// creature subtype domain. Other changes retain the ordinary layer refusal.
fn clear_creature_types_with_base(changes: &[ir::Change]) -> bool {
    let base = |change: &ir::Change| {
        matches!(
            change,
            ir::Change::SetBasePowerToughness {
                power: Some(ir::Expr::Constant(_)),
                toughness: Some(ir::Expr::Constant(_)),
            }
        )
    };
    let clear = |change: &ir::Change| {
        matches!(change,
        ir::Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(types)))
            if types.is_empty())
    };
    matches!(changes, [first, second] if base(first) && clear(second) || clear(first) && base(second))
}

fn predicate_with_layer_exception(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    changes: &[ir::Change],
    card_subtypes: bool,
    same_type_layer: bool,
) -> Lowered<Option<Box<SelectionPredicateSpec>>> {
    let block_rule = matches!(
        changes,
        [ir::Change::Rule(ir::RuleChange::Prohibit(
            ir::ObjectAction::Block(..)
        ))]
    );
    let reads = Reads {
        source: true,
        names: true,
        card_subtypes,
        rule_bounds: first_layer(changes) == RULES && !block_rule,
        ..Reads::default()
    };
    // A static change applies to objects as they are now.
    let lowered = filter::lower_target_reading(lowering, &mut Scope::default(), reads, filter)?;
    // A change that only adds card types and sets numbers changes no
    // subtype, so it can describe its objects by one.
    let keeps_subtypes = changes.iter().all(|change| {
        matches!(
            change,
            ir::Change::AddCardType(..) | ir::Change::SetBasePowerToughness { .. }
        )
    });
    // An ability that only adds card types applies in one layer, so its set
    // is fixed as it starts to apply (rule 613.6) and a test of card types
    // reads the types before the addition: "permanent spells you control".
    let adds_types = changes
        .iter()
        .all(|change| matches!(change, ir::Change::AddCardType(..)));
    let layer = if adds_types {
        TYPE_LAYER + 1
    } else {
        first_layer(changes)
    };
    if let Some(predicate) = &lowered.predicate
        && !(same_type_layer
            && matches!(predicate, ObjectPredicate::Not(inner)
                if matches!(inner.as_ref(), ObjectPredicate::Supertype(_))))
        && let Err(gap) = readable(predicate, layer, keeps_subtypes)
    {
        return Err(lowering.refuse("ObjectFilter", filter, NodeCapability::Engine(gap)));
    }
    let mut inputs = Vec::new();
    for input in lowered.inputs {
        inputs.push(match input {
            Input::Source => TargetSpecPredicateInput::Source,
            Input::Controller => TargetSpecPredicateInput::Controller,
            Input::Subtype(subtype) => TargetSpecPredicateInput::Subtype(subtype),
            Input::Counted(value) if layer == RULES => TargetSpecPredicateInput::Counted(value),
            Input::Register(_)
            | Input::ChosenX
            | Input::Counted(_)
            | Input::SourceSuccessor
            | Input::EventSuccessor
            | Input::DefendingPlayer
            | Input::ActivePlayer
            | Input::EventObject(_)
            | Input::ControllerGraveyardSize
            | Input::EventAmount
            | Input::EventPlayer => {
                let missing = NodeCapability::Binding("value that a static selector reads");
                return Err(lowering.refuse("ObjectFilter", filter, missing));
            }
        });
    }
    Ok(lowered
        .predicate
        .map(|predicate| Box::new(SelectionPredicateSpec { predicate, inputs })))
}

/// Whether the change applies in layer 4 or 5 (rule 613.1).
pub(super) fn types_or_colors(change: &ir::Change) -> bool {
    matches!(layer(change), TYPE_LAYER | COLOR)
}

/// The layers of rule 613.1 and, after them, the effects that change no
/// characteristic of an object (rule 613.11). A change without a layer in
/// this list is one of those.
const UNCHANGED: u8 = 0;
const COPIABLE: u8 = 1;
const CONTROL: u8 = 2;
const TEXT: u8 = 3;
const TYPE_LAYER: u8 = 4;
const COLOR: u8 = 5;
const ABILITY: u8 = 6;
const POWER_TOUGHNESS: u8 = 7;
const RULES: u8 = 8;

/// The first layer in which one of `changes` applies.
fn first_layer(changes: &[ir::Change]) -> u8 {
    changes.iter().map(layer).min().unwrap_or(RULES)
}

fn layer(change: &ir::Change) -> u8 {
    match change {
        ir::Change::SetController(..) => CONTROL,
        ir::Change::ReplaceWord { .. }
        | ir::Change::TextOf { .. }
        | ir::Change::SetName(..)
        | ir::Change::AddNames(..)
        | ir::Change::ChosenName => TEXT,
        ir::Change::SetCardTypes(..)
        | ir::Change::ReplaceCardTypes(..)
        | ir::Change::AddCardType(..)
        | ir::Change::RemoveCardType(..)
        | ir::Change::AddSupertype(..)
        | ir::Change::RemoveSupertype(..)
        | ir::Change::Subtypes(..)
        | ir::Change::SetLandType(..)
        | ir::Change::LandTypes { .. }
        | ir::Change::AllCreatureTypes
        | ir::Change::ChosenType { .. }
        | ir::Change::AddEnchantmentType(..)
        | ir::Change::CreatureTypesOf { .. } => TYPE_LAYER,
        ir::Change::Colors { .. }
        | ir::Change::ChosenColor { .. }
        | ir::Change::ColorOfMana { .. } => COLOR,
        ir::Change::GrantKeyword(..)
        | ir::Change::LosesAbility(..)
        | ir::Change::GrantAbility(..)
        | ir::Change::GrantAbilityIfAbsent(..)
        | ir::Change::RemoveAllAbilities
        | ir::Change::GainAbilitiesOf { .. }
        | ir::Change::ChosenAbility => ABILITY,
        ir::Change::Pump { .. }
        | ir::Change::DoubleStats { .. }
        | ir::Change::SetBasePowerToughness { .. }
        | ir::Change::SwitchPowerToughness => POWER_TOUGHNESS,
        ir::Change::Rule(..)
        | ir::Change::SpellCost(..)
        | ir::Change::ActivationRule(..)
        | ir::Change::CantBeCountered
        | ir::Change::EntersWithCounters { .. }
        | ir::Change::PlayerRule(..)
        | ir::Change::ColorlessDamageSource => RULES,
        // A change of copiable values, or one that this list cannot place,
        // reads only what no layer changes.
        ir::Change::Primitive { .. }
        | ir::Change::CopyOf { .. }
        | ir::Change::Copiable(..)
        | ir::Change::Continuing { .. }
        | ir::Change::Incorporate(..) => COPIABLE,
    }
}

/// Whether each atom reads a fact of an attachment that no layer from the
/// abilities on changes: its name, types, colors and players.
fn before_abilities(predicate: &ObjectPredicate) -> bool {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            members.iter().all(before_abilities)
        }
        ObjectPredicate::Not(member) => before_abilities(member),
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Token => true,
        ObjectPredicate::Keyword(_)
        // An ability of the card states this name.
        | ObjectPredicate::CountsAsNamed(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. } => false,
    }
}

/// Whether a contribution that first applies in `layer` can read every atom.
fn readable(
    predicate: &ObjectPredicate,
    layer: u8,
    keeps_subtypes: bool,
) -> Result<(), &'static str> {
    const UNSUPPORTED: &str = "predicate in a static selector";
    let settled = match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            return members
                .iter()
                .try_for_each(|member| readable(member, layer, keeps_subtypes));
        }
        ObjectPredicate::Not(member) => return readable(member, layer, keeps_subtypes),
        ObjectPredicate::Subtype(_) if keeps_subtypes => UNCHANGED,
        ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        // The history of the turn is no characteristic of any layer.
        | ObjectPredicate::CountersPut { .. } => UNCHANGED,
        ObjectPredicate::Compare { number, .. } => match number {
            ObjectNumber::ManaValue => COPIABLE,
            ObjectNumber::ColorCount => COLOR,
            ObjectNumber::Power
            | ObjectNumber::Toughness
            | ObjectNumber::PowerPlusToughness => POWER_TOUGHNESS,
            // A selector reads inside the layers, where no base number is
            // kept.
            ObjectNumber::BasePower
            | ObjectNumber::BaseToughness
            | ObjectNumber::CommandZoneCasts | ObjectNumber::ToxicValue
            | ObjectNumber::CastPositionThisTurn
            | ObjectNumber::ControllerGraveyardCardCount => return Err(UNSUPPORTED),
        },
        ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_) | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::AttackingPlayer { .. } => CONTROL,
        ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_)
        | ObjectPredicate::HasCardNameInput(_) => TEXT,
        // The cost symbols are copiable values. No layer changes the card.
        ObjectPredicate::CardProperty(_) => COPIABLE,
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        // An Aura or an Equipment is modifying by its type.
        | ObjectPredicate::Modified => TYPE_LAYER,
        ObjectPredicate::Colors(_) | ObjectPredicate::Colorless => COLOR,
        // The other objects are read through the layers before abilities,
        // as the candidate is.
        ObjectPredicate::SharesWithPresent {
            quality, member, ..
        } => {
            readable(member, layer, keeps_subtypes)?;
            if layer < ABILITY {
                return Err(UNSUPPORTED);
            }
            match quality {
                SharedQuality::Of(ObjectQuality::Name) => TEXT,
                SharedQuality::Of(ObjectQuality::Color | ObjectQuality::ColorSet) => COLOR,
                SharedQuality::Of(
                    ObjectQuality::CardType
                    | ObjectQuality::CreatureType
                    | ObjectQuality::CardTypeSet,
                )
                | SharedQuality::CardTypeAmong(_) => TYPE_LAYER,
                SharedQuality::Of(ObjectQuality::CounterKind) => return Err(UNSUPPORTED),
            }
        }
        ObjectPredicate::ExtremeAmongPresent {
            number: ObjectNumber::ManaValue,
            member,
            ..
        } => {
            readable(member, layer, keeps_subtypes)?;
            if layer < ABILITY {
                return Err(UNSUPPORTED);
            }
            COPIABLE
        }
        ObjectPredicate::Keyword(_) => ABILITY,
        ObjectPredicate::ChosenBySource { kind, .. } => match kind {
            EntryValueKind::Color
            | EntryValueKind::ColorExceptWhite
            | EntryValueKind::ColorExceptBlue
            | EntryValueKind::ColorExceptBlack
            | EntryValueKind::ColorExceptRed
            | EntryValueKind::ColorExceptGreen => COLOR,
            EntryValueKind::CreatureType
            | EntryValueKind::BasicLandType
            | EntryValueKind::CardType => TYPE_LAYER,
            EntryValueKind::CardName(_) => TEXT,
            // Mana value is a copiable value.
            EntryValueKind::Parity => COPIABLE,
            EntryValueKind::Opponent
            | EntryValueKind::Player
            | EntryValueKind::LookedAtOpponent
            | EntryValueKind::Listed(_)
            | EntryValueKind::AnchorWords { .. }
            | EntryValueKind::ControllingOpponent
            | EntryValueKind::OtherCreature => return Err(UNSUPPORTED),
        },
        ObjectPredicate::State(fact) => {
            if !fact.settled() {
                return Err("static selector that reads a fact which a later layer sets");
            }
            TYPE_LAYER
        }
        // Identity of an attachment is no characteristic of any layer.
        ObjectPredicate::HasAttached(member)
            if matches!(**member, ObjectPredicate::SameObject(_)) =>
        {
            UNCHANGED
        }
        // The engine reads an attachment through the layers before abilities,
        // so a change of a later layer can select by what is settled there.
        ObjectPredicate::HasAttached(member) | ObjectPredicate::AttachedTo(member)
            if before_abilities(member) => COLOR,
        ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::PairedWith(_) => {
            // The other object is read through the layers, and its selectors
            // can read this one. Nothing bounds that circle.
            return Err("static selector that reads a related object");
        }
        ObjectPredicate::KeywordFamily(_) => {
            return Err("static selector that reads a keyword family");
        }
        ObjectPredicate::ManaSpentFrom { .. } => {
            return Err("static selector that reads the sources of spent mana");
        }
        // A rule reads a computed bound after every layer (rule 613.11).
        ObjectPredicate::CompareInput { .. } => POWER_TOUGHNESS,
        ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_) | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::ExtremeAmongPresent { .. } => return Err(UNSUPPORTED),
    };
    if settled < layer {
        Ok(())
    } else {
        Err("static selector that reads a fact which its own layer changes")
    }
}

/// Some rule readers of the engine derive an object without its static
/// contributions. A selector of such a rule cannot test a keyword, a power
/// or a toughness, which those contributions change.
pub(super) fn admit<N: serde::Serialize>(
    lowering: &mut Lowering,
    (form, refused): (&'static str, &N),
    node: &NodeStatic,
) -> Lowered<()> {
    let by_size = node
        .contribution
        .as_ref()
        .map(|contribution| &contribution.selector)
        .into_iter()
        .chain(node.effects.iter().filter_map(|effect| {
            if let crate::EffectSpec::StaticSelectedPermanentEffects { selector, .. } = effect {
                Some(selector)
            } else {
                None
            }
        }))
        .chain(node.grant.as_ref().map(|grant| &grant.selector))
        .any(|selector| {
            matches!(
                selector.object_filter,
                Some(StaticObjectFilter::State(
                    ObjectStateFact::PowerBelowToughness | ObjectStateFact::PowerEqualsToughness
                ))
            )
        });
    let by_no_abilities = node
        .contribution
        .as_ref()
        .map(|contribution| &contribution.selector)
        .into_iter()
        .chain(node.effects.iter().filter_map(|effect| {
            if let crate::EffectSpec::StaticSelectedPermanentEffects { selector, .. } = effect {
                Some(selector)
            } else {
                None
            }
        }))
        .chain(node.grant.as_ref().map(|grant| &grant.selector))
        .any(|selector| {
            selector.object_filter == Some(StaticObjectFilter::State(ObjectStateFact::NoAbilities))
        });
    // Power and toughness are of the last layer, so only a rule that the
    // engine reads from the whole object can select by them (rule 613.11).
    let rules_only = node.grant.is_none()
        && crate::decode_static_operations(&node.program).is_ok_and(|operations| {
            !operations.is_empty()
                && operations
                    .iter()
                    .all(vizier_content_magic::asks_guard_where_read)
        });
    // Abilities settle in layer 6, so only a rule or a layer-7 modifier can
    // select by their absence (rules 613.1f and 613.1g).
    let after_abilities = node.grant.is_none()
        && crate::decode_static_operations(&node.program).is_ok_and(|operations| {
            !operations.is_empty()
                && operations.iter().all(|operation| {
                    vizier_content_magic::asks_guard_where_read(operation)
                        || matches!(
                            operation,
                            vizier_content_magic::StaticOperation::ModifyPowerToughness {
                                keyword: None,
                                ..
                            } | vizier_content_magic::StaticOperation::SetConstantBasePowerToughness { .. }
                                | vizier_content_magic::StaticOperation::SetConstantBasePower { .. }
                                | vizier_content_magic::StaticOperation::SetConstantBaseToughness { .. }
                        )
                })
        });
    let by_counted_bound = node
        .contribution
        .as_ref()
        .and_then(|contribution| contribution.selector.predicate.as_deref())
        .into_iter()
        .chain(node.effects.iter().filter_map(|effect| {
            if let crate::EffectSpec::StaticSelectedPermanentEffects { selector, .. } = effect {
                selector.predicate.as_deref()
            } else {
                None
            }
        }))
        .any(|predicate| {
            predicate
                .inputs
                .iter()
                .any(|input| matches!(input, crate::TargetSpecPredicateInput::Counted(_)))
        });
    if ((by_size || by_counted_bound) && !rules_only) || (by_no_abilities && !after_abilities) {
        let gap = "static selector that reads a fact which a later layer sets";
        return Err(lowering.refuse(form, refused, NodeCapability::Engine(gap)));
    }
    let contributed = node
        .contribution
        .as_ref()
        .and_then(|contribution| contribution.selector.predicate.as_deref());
    let affected = node.effects.iter().find_map(|effect| {
        if let crate::EffectSpec::StaticSelectedPermanentEffects { selector, .. } = effect {
            selector.predicate.as_deref()
        } else {
            None
        }
    });
    let late = contributed
        .into_iter()
        .chain(affected)
        .any(|definition| readable(&definition.predicate, ABILITY, false).is_err());
    let read_after_layers = !late
        || crate::decode_static_operations(&node.program)
            .is_ok_and(|operations| operations.iter().all(reads_after_every_layer));
    if read_after_layers {
        return Ok(());
    }
    Err(lowering.refuse(
        form,
        refused,
        NodeCapability::Engine("rule whose reader derives an object without static contributions"),
    ))
}

/// The changes of layers 6 and 7, whose passes apply the layers before them,
/// and the rules whose readers derive the whole object (rule 613.11).
fn reads_after_every_layer(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::ModifyPowerToughness { .. }
            | StaticOperation::ModifyPowerToughnessByValue { .. }
            | StaticOperation::DefinePowerToughness { .. }
            | StaticOperation::SetConstantBasePowerToughness { .. }
            | StaticOperation::GrantSelectedKeyword(_)
            | StaticOperation::GrantAbility { .. }
            | StaticOperation::CantAttack
            | StaticOperation::CantBlock
            | StaticOperation::CanAttackAsThoughNoDefender
            | StaticOperation::AttacksEachCombatIfAble
            | StaticOperation::CantBeBlockedByMoreThanOne
            | StaticOperation::CantBeBlockedByGreaterPower
            | StaticOperation::CantBeBlockedByBlockerPowerAtLeast { .. }
            | StaticOperation::CantBeBlockedByDescribed { .. }
            | StaticOperation::CantBlockDescribed { .. }
            | StaticOperation::RequiredBlockers { .. }
            | StaticOperation::DraggedAttackers { .. }
            | StaticOperation::RequiredCompanion { .. }
            | StaticOperation::ByPlayer { .. }
            | StaticOperation::AdditionalBlockCapacity { .. }
            | StaticOperation::AssignCombatDamageUsingToughness
            | StaticOperation::CantActivateAbilities
            | StaticOperation::Prohibited(_)
            | StaticOperation::CantAttackUnlessOtherCreaturesAttack { .. }
            | StaticOperation::CantBlockUnlessOtherCreaturesBlock { .. }
            | StaticOperation::CantAttackSourceController
            | StaticOperation::CantAttackSourceControllerOrPlaneswalkers
            | StaticOperation::CantAttackSourceControllerUnlessPaid { .. }
            | StaticOperation::CantBlockSourceControllerUnlessPaid { .. }
            | StaticOperation::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent
            | StaticOperation::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand { .. }
            | StaticOperation::CantBeTargetedByPermanentTypes { .. }
            | StaticOperation::CantBeTargetedByColor { .. }
            | StaticOperation::AuraAttachmentRestriction { .. }
            | StaticOperation::Goaded
            | StaticOperation::BlocksEachCombatIfAble
    )
}
