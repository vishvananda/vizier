//! Owner of `ir::Ability::Static`: an ability whose effect applies while
//! its source is on the battlefield (rules 604.1 and 611.3).
//!
//! A static ability is a live definition. The catalog holds its affected
//! set as a permanent selector that the engine evaluates at each moment, so
//! a permanent that enters later is affected and one that stops matching is
//! not. Each change is one contribution in the ability's one program. The
//! catalog leaves a contribution's layer empty, and the engine applies
//! each contribution by its kind (rule 613): a power and toughness change
//! and a keyword grant.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::StaticObjectFilter;
use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, RestrictionKind};

use super::characteristic_changes::{self, Characteristic};
use super::context::{Host, Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::rule_change::{self, Rule};
use super::{attachment, keyword, subtype_change, vocabulary};
use crate::{
    EffectSpec, GrantedKeyword, PermanentType, StaticControllerScope, StaticObjectRelation,
    StaticPermanentSelector,
};

#[path = "static_contributions.rs"]
mod composition;

#[path = "static_rule_forms.rs"]
mod rules;
pub(super) use rules::counted_cost;
use rules::{attached_rules, battlefield_untap};

#[path = "static_host.rs"]
mod host_type;
use host_type::{quoted_without_host, split_for_host};

#[path = "group_rule.rs"]
mod group_rule;
pub(super) use group_rule::asks_guard;

#[path = "static_state_atom.rs"]
mod state_atom;

#[path = "unpreventable_damage.rs"]
pub(super) mod unpreventable;

#[path = "static_protection.rs"]
mod protection_grant;

#[path = "static_removal.rs"]
mod removal;

#[path = "static_animation.rs"]
mod animation;

#[path = "static_characteristics.rs"]
mod characteristics;

#[path = "static_zone_set.rs"]
mod zone_set;

#[path = "static_counts.rs"]
mod counts;

#[path = "static_value.rs"]
mod counted_value;

#[path = "static_replacement.rs"]
mod replacement;

#[path = "static_attached_color.rs"]
mod attached_color;
#[path = "static_combat_cost.rs"]
mod combat_cost;
#[path = "static_ignore.rs"]
mod ignore;
#[path = "static_rewrites.rs"]
mod rewrites;
#[path = "static_selection.rs"]
mod selection;
use attached_color::attached_color_changes;
pub(in crate::oracle_node) use ignore::pay_to_ignore;
use replacement::Replacement;
pub(in crate::oracle_node) use selection::described as described_prohibition;

const TYPE: &str = "Ability";

/// A static ability: the effects the catalog reads its affected set from,
/// and the one program that holds each change as a contribution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeStatic {
    /// A typed recipient of this persistent contribution, when supplied by the node.
    pub contribution: Option<NodeStaticContribution>,
    pub effects: Vec<EffectSpec>,
    pub program: Program,
    /// The zones the ability functions in (rule 113.6), or `None` for the
    /// battlefield (rule 604.1).
    pub zones: Option<Vec<crate::AbilityZone>>,
    /// The ability the static ability grants (rule 113.3). The grant is a
    /// static ability of its own beside the other changes; `effects` is
    /// empty when the grant is the only change.
    pub grant: Option<Box<attachment::StaticGrant>>,
    /// The costs that a play permission of this ability adds to a cast
    /// (rule 601.2f).
    pub additional_costs: Vec<crate::AdditionalCostSpec>,
    /// The body that runs in place of the event that the ability's rule
    /// replaces (rule 614.1a).
    pub event_body: Option<Box<super::NodeBody>>,
}

/// The affected set and keyword registered by a node contribution (rule 613.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeStaticContribution {
    pub selector: StaticPermanentSelector,
    pub condition: Option<crate::EffectCondition>,
    pub keywords: Vec<GrantedKeyword>,
    /// Whether the printed change contains only the keyword.
    pub keyword_only: bool,
    /// Collection whose exiler or crafting face must be bound (607.2).
    pub(crate) material: Option<crate::activated_ability_cards::Source>,
    /// The count program of a counted change of power and toughness.
    pub value: Option<vizier_content_magic::StaticContributionValue<Program>>,
}

/// The permanent type an `Enchant` ability names, which the affected set
/// of "enchanted creature" takes as its type.
pub(super) fn enchant_host(abilities: &[ir::Ability]) -> Option<Host> {
    let bestow = super::mechanic_cast::bestow_host();
    let mut hosts = abilities.iter().filter_map(|ability| {
        let ability = if let ir::Ability::WithPresentation { ability, .. } = ability {
            ability.as_ref()
        } else {
            ability
        };
        if let ir::Ability::Enchant { hosts } = ability {
            Some(hosts)
        } else if matches!(
            ability,
            ir::Ability::Mechanic {
                mechanic: ir::Mechanic::Bestow | ir::Mechanic::BestowX,
                cost: Some(_),
                amount: None,
                filter: None,
            }
        ) {
            Some(&bestow)
        } else {
            super::reversible_aura::host(ability)
        }
    });
    let hosts = hosts.next().filter(|_| hosts.next().is_none())?;
    match hosts {
        ir::EnchantHosts::Permanents(ir::ObjectFilter::AnyOf(filters))
            if matches!(
                filters.as_slice(),
                [
                    ir::ObjectFilter::CardType(
                        oracle_ir_grammar::model::mtg_types::CardType::Creature
                    ),
                    ir::ObjectFilter::Subtype(
                        oracle_ir_grammar::model::mtg_types::SubType::Vehicle
                    )
                ] | [
                    ir::ObjectFilter::Subtype(
                        oracle_ir_grammar::model::mtg_types::SubType::Vehicle
                    ),
                    ir::ObjectFilter::CardType(
                        oracle_ir_grammar::model::mtg_types::CardType::Creature
                    )
                ]
            ) =>
        {
            Some(Host::CreatureOrVehicle)
        }
        // The Enchant target owns the disjunction or exclusion. The ongoing
        // ability refers to the attached permanent, whatever its current type.
        ir::EnchantHosts::Permanents(
            ir::ObjectFilter::Any
            | ir::ObjectFilter::AnyOf(..)
            | ir::ObjectFilter::Not(..)
            | ir::ObjectFilter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Equipment),
        ) => Some(Host::AnyPermanent),
        ir::EnchantHosts::Permanents(ir::ObjectFilter::CardType(card_type)) => {
            vocabulary::permanent_type(card_type).map(Host::Typed)
        }
        ir::EnchantHosts::Permanents(ir::ObjectFilter::Subtype(kind))
            if vocabulary::land_subtype_name(kind).is_some() =>
        {
            Some(Host::Typed(crate::PermanentType::Land))
        }
        ir::EnchantHosts::Permanents(ir::ObjectFilter::Subtype(kind)) => {
            vocabulary::creature_type_name(kind).map(Host::CreatureSubtype)
        }
        // "Enchant creature you control": the text of the Aura's other
        // abilities still says "enchanted creature". Another type in the
        // filter makes the type of the host ambiguous.
        ir::EnchantHosts::Permanents(ir::ObjectFilter::AllOf(filters)) => {
            let mut types = filters.iter().filter_map(|filter| {
                if let ir::ObjectFilter::CardType(card_type) = filter {
                    Some(card_type)
                } else {
                    None
                }
            });
            match (types.next(), types.next()) {
                (Some(card_type), None) => vocabulary::permanent_type(card_type).map(Host::Typed),
                (None, _) | (Some(_), Some(_)) => Some(Host::AnyPermanent),
            }
        }
        ir::EnchantHosts::GraveyardCards { .. } if super::arrival::creature_card(hosts) => {
            Some(Host::GraveyardCreature)
        }
        ir::EnchantHosts::Permanents(..)
        | ir::EnchantHosts::Players(..)
        | ir::EnchantHosts::GraveyardCards { .. } => None,
    }
}

/// Whether this face has an enchant-player ability, establishing the attachment binding.
pub(super) fn enchanted_controller(abilities: &[ir::Ability]) -> Option<StaticControllerScope> {
    abilities
        .iter()
        .any(|ability| {
            let ability = if let ir::Ability::WithPresentation { ability, .. } = ability {
                ability.as_ref()
            } else {
                ability
            };
            matches!(
                ability,
                ir::Ability::Enchant {
                    hosts: ir::EnchantHosts::Players(..)
                }
            )
        })
        .then_some(StaticControllerScope::EnchantedPlayer)
}

/// The permanent type a card's attached-object text names: the type its
/// Enchant ability names, or the creature an Equipment attaches to (rule
/// 301.5) or the land a Fortification attaches to (rule 301.6).
pub(super) fn card_host(card: &ir::Card) -> Option<Host> {
    use oracle_ir_grammar::model::mtg_types::SubType;
    let subtypes = &card.characteristics.subtypes;
    if subtypes
        .iter()
        .any(|kind| matches!(kind, SubType::Equipment))
    {
        Some(Host::EquippedCreature)
    } else if subtypes
        .iter()
        .any(|kind| matches!(kind, SubType::Fortification))
    {
        Some(Host::Typed(PermanentType::Land))
    } else {
        enchant_host(&card.abilities)
    }
}

/// A static ability whose affected object is its source's attachment.
/// The granting effect supplies the source and duration independently.
pub(super) fn attached_keyword_loss(ability: &ir::Ability) -> Option<&ir::Operand> {
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(host))),
        changes,
    } = ability
    else {
        return None;
    };
    if !matches!(host.as_ref(), ir::ObjectRef::Source) {
        return None;
    }
    if let [ir::Change::LosesAbility(operand)] = changes.as_slice() {
        Some(operand)
    } else {
        None
    }
}

/// Lower a static ability. `host` is the type of permanent the card
/// enchants, when it is an Aura that names one.
pub fn lower_static(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    host: Option<PermanentType>,
) -> Lowered<super::NodeAbility> {
    if let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Players(players),
        changes,
    } = ability
        && !changes.is_empty()
        && changes
            .iter()
            .all(|change| matches!(change, ir::Change::PlayerRule(..)))
    {
        if let [
            ir::Change::PlayerRule(ir::PlayerRule::Prohibit(
                action @ ir::PlayerAction::CastSpell { .. },
            )),
        ] = changes.as_slice()
            && matches!(players, ir::PlayerSet::One(ir::PlayerRef::ControllerOf(_)))
        {
            return super::player_rule::attached_controller_prohibition(lowering, players, action)
                .map(super::NodeAbility::Static);
        }
        if let Some(node) = super::rule_change::counted_spell_cost(lowering, players, changes) {
            return node;
        }
        if let Some(node) = conspire_from_exile(lowering, ability, players, changes) {
            return node;
        }
        let rules = super::library_access::player_rules(lowering, players, changes);
        return super::spell_trigger_grant::link(lowering, ability, rules);
    }
    if let Some(node) = zone_set::targeting_ban(ability) {
        return Ok(super::NodeAbility::Static(node));
    }
    if let Some(fact) = super::chosen_color::lower(lowering, ability) {
        lowering.global_color = Some(fact);
        return Ok(super::NodeAbility::Static(super::chosen_color::pending()));
    }
    // Nested granted or conditional statics cannot complete face-level bindings.
    lowering.placement = super::chosen_color::Placement::Other;
    lower_contributions(lowering, ability, host)
}

/// The paired guard has already been established by the condition owner.
/// Combine the same changes as for any other live selector.
pub(super) fn lower_paired(
    lowering: &mut Lowering,
    ability: &ir::Ability,
) -> Lowered<super::NodeAbility> {
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected,
        changes,
    } = ability
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("paired contribution")));
    };
    let recipients = lowering.field("affected", |lowering| {
        if super::pairing::members(affected) {
            Ok(Affected::Selector(Box::new(super::pairing::selector())))
        } else {
            Err(lowering.refuse(
                "EffectSubjects",
                affected,
                NodeCapability::Slot("paired recipients"),
            ))
        }
    });
    if let Ok(Affected::Selector(selector)) = &recipients
        && protection_grant::of_source(changes)
    {
        return protection_grant::finish(lowering, ability, selector, changes);
    }
    let changes = lowering.each("changes", changes, lower_change);
    combine(lowering, ability, recipients?, &changes?).map(super::NodeAbility::Static)
}

/// The registry name of an artifact subtype. None of them gives its
/// object an ability (rule 205.3g), so a replacement is the name alone.
fn artifact_name(kind: &oracle_ir_grammar::model::mtg_types::ArtifactType) -> &'static str {
    use oracle_ir_grammar::model::mtg_types::ArtifactType;
    match kind {
        ArtifactType::Attraction => "Attraction",
        ArtifactType::Blood => "Blood",
        ArtifactType::Bobblehead => "Bobblehead",
        ArtifactType::Book => "Book",
        ArtifactType::Clue => "Clue",
        ArtifactType::Equipment => "Equipment",
        ArtifactType::Food => "Food",
        ArtifactType::Fortification => "Fortification",
        ArtifactType::Gold => "Gold",
        ArtifactType::Heartwood => "Heartwood",
        ArtifactType::Incubator => "Incubator",
        ArtifactType::Infinity => "Infinity",
        ArtifactType::Junk => "Junk",
        ArtifactType::Lander => "Lander",
        ArtifactType::Map => "Map",
        ArtifactType::Mutagen => "Mutagen",
        ArtifactType::Powerstone => "Powerstone",
        ArtifactType::Spacecraft => "Spacecraft",
        ArtifactType::Stone => "Stone",
        ArtifactType::Treasure => "Treasure",
        ArtifactType::Vehicle => "Vehicle",
        ArtifactType::Vibranium => "Vibranium",
        ArtifactType::Communicator => "Communicator",
        ArtifactType::Nail => "Nail",
        ArtifactType::Note => "Note",
    }
}

/// The power and toughness that the changes of one defining ability state.
/// An ability can state each in its own change (rule 604.3).
fn defined_axes(changes: &[ir::Change]) -> Option<[Option<&ir::Expr>; 2]> {
    let mut axes = [None, None];
    for change in changes {
        let ir::Change::SetBasePowerToughness { power, toughness } = change else {
            return None;
        };
        for (axis, value) in axes.iter_mut().zip([power, toughness]) {
            if let Some(value) = value
                && axis.replace(value).is_some()
            {
                return None;
            }
        }
    }
    (!changes.is_empty()).then_some(axes)
}

/// A base value that is not one printed number.
fn computed_base_value(change: &ir::Change) -> bool {
    matches!(change, ir::Change::SetBasePowerToughness { power, toughness }
        if [power, toughness]
            .into_iter()
            .flatten()
            .any(|value| !matches!(value, ir::Expr::Constant(_))))
}

fn check_graveyard_grants(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: &Affected,
    changes: &[Change],
) -> Lowered<()> {
    let graveyard = matches!(affected, Affected::Selector(selector) if selector.object_relation == StaticObjectRelation::CardsInSourceControllerGraveyard);
    if graveyard && characteristics::owns(changes) {
        // A static contribution reaches no characteristic of a card.
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("characteristic of a card outside the battlefield"),
        ));
    }
    if matches!(affected, Affected::Selector(selector) if selector.object_relation == StaticObjectRelation::CardsInSourceControllerGraveyard)
        && !changes
            .iter()
            .all(|change| matches!(change, Change::Grant(_)))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("graveyard card contribution"),
        ));
    }
    Ok(())
}

// A granted ability's source is the recipient. Do not inherit the
// granting permanent's attachment or type.
fn recipient_creature(affected: Option<&Affected>) -> Option<bool> {
    let Some(Affected::Selector(selector) | Affected::CastSpell(selector)) = affected else {
        return None;
    };
    (!matches!(
        selector.object_relation,
        StaticObjectRelation::AttachedToSource | StaticObjectRelation::PairedWithSource
    ))
    .then(|| selector.permanent_types == [PermanentType::Creature])
}

fn restriction_width(remaining: &[Change]) -> usize {
    match remaining {
        [
            Change::Rule(Rule::BlockersMustBeCreatures),
            Change::Rule(Rule::AtLeastThreeBlockers),
            ..,
        ]
        | [
            Change::Rule(Rule::AtLeastThreeBlockers),
            Change::Rule(Rule::BlockersMustBeCreatures),
            ..,
        ] => 2,
        _ => 1,
    }
}

/// Lower each change of one ability as a contribution of its own, where one
/// program cannot hold them together. They keep the timestamp of their one
/// source (rule 613.7).
fn each_change_apart(
    lowering: &mut Lowering,
    kind: &ir::StaticKind,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
    host: Option<PermanentType>,
) -> Lowered<super::NodeAbility> {
    use super::group::{PartRole, part, printed_abilities, printed_parts};
    let nodes = lowering.each("changes", changes, |lowering, change| {
        let alone = ir::Ability::Static {
            kind: kind.clone(),
            affected: affected.clone(),
            changes: vec![change.clone()],
        };
        lower_contributions(lowering, &alone, host)
    })?;
    Ok(printed_parts(
        nodes
            .into_iter()
            .flat_map(printed_abilities)
            .map(|node| part(node, PartRole::Printed))
            .gather(),
    ))
}

/// Nonbasic lands take only one basic land type (rule 305.7).
fn nonbasic_land_change(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    changes: &[ir::Change],
) -> Lowered<super::NodeAbility> {
    let changes = lowering.each("changes", changes, lower_change)?;
    if let [Change::Subtypes(subtype_change::Edit::Land(lands))] = changes.as_slice()
        && let [land_type] = lands.as_slice()
    {
        return Ok(super::NodeAbility::Static(NodeStatic {
            contribution: None,
            effects: vec![EffectSpec::StaticBasicLandType {
                land_type: *land_type,
                selector: crate::compiler_static::land_selector(Vec::new(), false),
                nonbasic_only: true,
            }],
            program: crate::compiler_static::static_set_nonbasic_land_type_program(*land_type),
            zones: None,
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }));
    }
    Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("nonbasic land change")))
}

fn lower_contributions(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    host: Option<PermanentType>,
) -> Lowered<super::NodeAbility> {
    let ir::Ability::Static {
        kind,
        affected,
        changes,
    } = ability
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Lowering));
    };
    if let Some(split) = split_for_host(lowering, ability, host) {
        return split;
    }
    if matches!(kind, ir::StaticKind::Ordinary) && combat_cost::counted(changes) {
        return combat_cost::lower(lowering, ability, affected, changes, host);
    }
    let merged = counted_value::one_base_change(changes);
    let changes = merged.as_ref().unwrap_or(changes);
    if counted_value::apart(changes) {
        return each_change_apart(lowering, kind, affected, changes, host);
    }
    if let Some(lowered) = rewrites::spending(lowering, ability, host) {
        return lowered;
    }
    if let Some(swapped) = rewrites::attacker_side(ability) {
        return lower_contributions(lowering, &swapped, host);
    }
    if matches!(kind, ir::StaticKind::Ordinary)
        && let Some(rule) = rule_change::spell_set_abilities(lowering, affected, changes)
    {
        let rule = rule.map(super::library_access::restriction);
        return super::spell_trigger_grant::link(lowering, ability, rule);
    }
    if let Some(node) = rules::form(lowering, kind, affected, changes, host) {
        return node;
    }
    if let Some(node) =
        super::conditional_stats::combat_characteristic(lowering, kind, affected, changes)
    {
        return Ok(super::NodeAbility::Static(node));
    }
    if let Some(node) = super::characteristic::lower(lowering, kind, affected, changes) {
        return Ok(super::NodeAbility::Static(node));
    }
    // A value outside the earlier named counts is one number program of the
    // object (rule 604.3).
    if matches!(
        kind,
        ir::StaticKind::CharacteristicDefining { keyword: None, .. }
    ) && matches!(
        affected,
        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) && let Some([power, toughness]) = defined_axes(changes)
        && changes.iter().any(computed_base_value)
    {
        let mut nodes = lowering.field("changes", |lowering| {
            counted_value::defined(lowering, power, toughness)
        })?;
        if nodes.len() == 1
            && let Some(node) = nodes.pop()
        {
            return Ok(super::NodeAbility::Static(node));
        }
        let parts = nodes
            .into_iter()
            .map(|node| {
                super::group::part(
                    super::NodeAbility::Static(node),
                    super::group::PartRole::Printed,
                )
            })
            .gather();
        return Ok(super::group::printed_parts(parts));
    }
    // Colors and subtypes of the object itself apply to its base
    // characteristics in every zone.
    if matches!(
        kind,
        ir::StaticKind::CharacteristicDefining { keyword: None, .. }
    ) && matches!(
        affected,
        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) && let [change] = changes.as_slice()
        && let Some(node) = lowering.field("changes", |lowering| {
            super::defined_characteristics::lower(lowering, change)
        })
    {
        return Ok(super::NodeAbility::Static(node?));
    }
    // Every other computed value of a defining ability has no engine part.
    if matches!(kind, ir::StaticKind::CharacteristicDefining { .. })
        && changes.iter().any(computed_base_value)
    {
        return Err(lowering.refuse(
            "StaticKind",
            kind,
            NodeCapability::Slot("characteristic-defining value"),
        ));
    }
    if let ir::StaticKind::ContinuesAfterLeaving(ir::Duration::EndOfTurn) = kind
        && let ir::EffectSubjects::Objects(objects) = affected
        && super::conditional_stats::lingering(objects, changes)
    {
        use super::group::{PartRole, part};
        // Preserve both layer contributions after departure. Each object
        // supplies its own mana value, never the enchantment's value.
        let parts = [
            crate::compiler_static::static_animate_noncreature_artifact_mana_value_program(true),
            crate::compiler_static::static_remove_all_abilities_program(true),
        ]
        .into_iter()
        .map(|program| {
            part(
                super::NodeAbility::Static(selected_contribution(
                    crate::compiler_artifact_animation::all_artifacts(),
                    program,
                    Vec::new(),
                    false,
                )),
                PartRole::Printed,
            )
        })
        .gather();
        return Ok(super::group::printed_parts(parts));
    }
    if let Some(untap) = battlefield_untap(lowering, kind, affected, changes) {
        return untap.map(super::NodeAbility::Static);
    }
    // A characteristic-defining ability applies in every zone and before
    // the other effects of its layer (rule 604.3), and an effect that goes
    // on after its source leaves outlasts rule 611.3.
    let kind = match kind {
        ir::StaticKind::Ordinary => Ok(()),
        ir::StaticKind::CharacteristicDefining { .. } => Err(lowering.field("kind", |lowering| {
            lowering.refuse(
                "StaticKind",
                kind,
                NodeCapability::Slot("characteristic-defining ability"),
            )
        })),
        ir::StaticKind::ContinuesAfterLeaving(..) => Err(lowering.field("kind", |lowering| {
            lowering.refuse(
                "StaticKind",
                kind,
                NodeCapability::Slot("effect that outlasts its source"),
            )
        })),
    };
    // The catalog's nonbasic predicate belongs to the land-type operation,
    // not its selector. Other negated supertypes cannot use that operation.
    if nonbasic_lands(affected) {
        kind?;
        return nonbasic_land_change(lowering, ability, changes);
    }
    let mirrored =
        super::static_mirror::rewrite(lowering, affected, changes, |lowering, set, changes| {
            let described = affected_with_host(lowering, set, changes, host)?;
            // The set of the creatures below the source's power states one
            // block rule alone, the one about the source.
            if matches!(described, Affected::CreaturePowerBelowSource)
                && !matches!(
                    changes,
                    [ir::Change::Rule(ir::RuleChange::Prohibit(
                        ir::ObjectAction::Block(ir::ObjectFilter::SameObject(
                            ir::ObjectRef::Source
                        ))
                    ))]
                )
            {
                return Err(lowering.refuse(
                    "EffectSubjects",
                    set,
                    NodeCapability::Engine("no block rule about described attackers for this set"),
                ));
            }
            Ok(())
        });
    let (affected, changes) = mirrored
        .as_ref()
        .map_or((affected, changes), |(set, changes)| (set, changes));
    let written = affected;
    let affected = lowering.field("affected", |lowering| {
        affected_with_host(lowering, affected, changes, host)
    });
    if let Ok(Affected::Selector(selector)) = &affected
        && selector.attached_to_source()
        && selector.permanent_types == [PermanentType::Creature]
        && let [
            prefix @ ..,
            ir::Change::GrantKeyword(ir::Keyword::Protection(quality)),
        ] = changes.as_slice()
        && !keyword::multicolored_protection(quality)
        && matches!(prefix, [] | [ir::Change::Pump { .. }])
    {
        kind?;
        return protection_grant::attached(lowering, ability, selector, (prefix, quality));
    }
    // Protection is one static ability for each quality, so it does not
    // share a contribution with the other changes (rule 702.16g).
    if let Ok(Affected::Selector(selector)) = &affected
        && !matches!(
            selector.object_relation,
            StaticObjectRelation::CardsInSourceControllerGraveyard
                | StaticObjectRelation::SpellsCastBySourceController(_)
        )
        && changes
            .iter()
            .any(|change| protection_grant::protection_quality(change).is_some())
        && !changes
            .iter()
            .any(|change| matches!(change, ir::Change::GrantAbility(..)))
    {
        kind?;
        return protection_grant::finish(lowering, ability, selector, changes);
    }
    if matches!(&affected, Ok(Affected::Source)) && protection_grant::of_source(changes) {
        kind?;
        return protection_grant::finish_source(lowering, ability, changes);
    }
    let grant_source = recipient_creature(affected.as_ref().ok());
    let group = matches!(&affected, Ok(Affected::Selector(selector))
        if group_rule::describes_group(selector.object_relation));
    let changes = lowering.each("changes", changes, |lowering, change| {
        if group
            && let ir::Change::Rule(rule) = change
            && let Some(program) =
                lowering.field("Rule", |lowering| selection::group_block(lowering, rule))?
        {
            return Ok(Change::BlockedBy(Box::new(program)));
        }
        if let Some(rule) = super::untap_share::rule(written, change) {
            Ok(Change::Rule(rule))
        } else if matches!(&affected, Ok(Affected::Source))
            && let ir::Change::GrantAbility(granted) = change
            && vocabulary::same_name_bands(lowering, granted)
        {
            Ok(Change::Keyword(GrantedKeyword::BandsWithOther))
        } else if let Some(creature) = grant_source
            && matches!(change, ir::Change::GrantAbility(..))
        {
            lower_recipient_change(lowering, change, creature)
        } else if let Some(change) = super::other_members::rewrite(written, change) {
            lower_change(lowering, &change)
        } else {
            lower_change(lowering, change)
        }
    });
    kind?;
    let (affected, changes) = (affected?, changes?);
    composition::finish(lowering, ability, affected, changes)
}

fn nonbasic_lands(affected: &ir::EffectSubjects) -> bool {
    use oracle_ir_grammar::model::mtg_types::{CardType, SuperType};
    let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    }) = affected
    else {
        return false;
    };
    if let [a, b] = filters.as_slice() {
        let land = |f: &ir::ObjectFilter| matches!(f, ir::ObjectFilter::CardType(CardType::Land));
        let nonbasic = |f: &ir::ObjectFilter| matches!(f, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Supertype(SuperType::Basic)));
        (land(a) && nonbasic(b)) || (nonbasic(a) && land(b))
    } else {
        false
    }
}

/// The objects a static ability affects.
#[derive(Clone)]
enum Affected {
    /// The source itself, for a rule about how it attacks or blocks.
    Source,
    /// The source while it is a spell on the stack.
    SourceSpell,
    PreviousAttack,
    FirstLandType,
    CreaturePowerBelowSource,
    LandwalkCreatures,
    Selector(Box<StaticPermanentSelector>),
    /// A spell selected by its caster for an optional casting election.
    CastSpell(Box<StaticPermanentSelector>),
}

#[derive(Clone, Copy)]
enum ColorChange {
    Set(u8),
    Add(u8),
}

impl ColorChange {
    fn contribution(self) -> (ContributionKind, u8) {
        match self {
            Self::Set(mask) => (ContributionKind::SetColorSet, mask),
            Self::Add(mask) => (ContributionKind::AddColorSet, mask),
        }
    }
}

/// A change that only gives the object an ability.
fn grants_an_ability(change: &ir::Change) -> bool {
    matches!(change, ir::Change::GrantAbility(..))
        || matches!(change, ir::Change::GrantKeyword(keyword)
            if !matches!(keyword, ir::Keyword::Protection(..)))
}

/// One change of a static ability.
#[derive(Clone)]
enum Change {
    Replace(Replacement),
    /// The card type, subtype or supertype contributions of one change.
    Characteristic(Vec<Characteristic>),
    Pump(i64, i64),
    CountPump(counted_value::Counted),
    /// A base power and toughness that one value of the source supplies.
    CountBase(Box<counted_value::Scaled>),
    /// Each affected object's own mana value is its base power and toughness.
    ManaValueBase,
    /// Each affected object's own counters of one kind are its base power
    /// and toughness.
    CounterBase(vizier_content_magic::CounterKind),
    Colors(ColorChange),
    EntryLandType,
    SecondLandType,
    EntryColor,
    Keyword(GrantedKeyword),
    RemoveKeyword(GrantedKeyword),
    Subtypes(subtype_change::Edit),
    /// The attachment's controller and the monarch can both change.
    Control(ContributionKind),
    Gain(super::acquired::Collection),
    /// A rule about how the affected object untaps, attacks, blocks or is
    /// blocked.
    Rule(Rule),
    /// "Can't be blocked by" the creatures that the predicate of this
    /// contribution describes.
    BlockedBy(Box<vizier_rules::Program>),
    /// An ability the affected objects have.
    Grant(Box<attachment::GrantedAbility>),
    ExemptProtection(vizier_content_magic::PermanentSetColor),
    ProtectionMulticolored,
}

fn affected_with_host(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
    host: Option<PermanentType>,
) -> Lowered<Affected> {
    // Power and toughness only matter while the attached permanent is a
    // creature. The attach rule independently keeps it attached when it
    // stops being one (rules 208.3a and 303.4c).
    let quoted = quoted_without_host(lowering, host);
    if (lowering.host.is_some_and(Host::admits_noncreature) || quoted)
        && matches!(changes, [ir::Change::Pump { .. }])
        && matches!(affected, ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(source))) if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        return Ok(Affected::Selector(Box::new(selector(
            vec![PermanentType::Creature],
            Atoms {
                relation: Some(StaticObjectRelation::AttachedToSource),
                ..Atoms::default()
            },
        ))));
    }
    if host.is_none()
        && (quoted
            || matches!(
                lowering.host,
                Some(Host::AnyPermanent | Host::CreatureOrVehicle)
            ))
        && !changes.is_empty()
        && (changes.iter().any(|change| {
            matches!(
                change,
                ir::Change::SetCardTypes(..)
                    | ir::Change::AddCardType(..)
                    | ir::Change::AddSupertype(..)
                    | ir::Change::RemoveSupertype(..)
                    | ir::Change::RemoveCardType(..)
            )
        }) || changes.iter().all(|change| {
            matches!(
                change,
                ir::Change::SetController(ir::PlayerRef::AbilityController)
                    | ir::Change::GrantKeyword(..)
                    | ir::Change::GrantAbility(..)
                    | ir::Change::RemoveAllAbilities
                    | ir::Change::Rule(..)
            )
        }))
        && matches!(affected, ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(source))) if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        // A rule alone names no type. A loss of abilities needs them all.
        return Ok(Affected::Selector(Box::new(selector(
            if matches!(changes[0], ir::Change::Rule(..))
                && !changes
                    .iter()
                    .any(|change| matches!(change, ir::Change::RemoveAllAbilities))
            {
                Vec::new()
            } else {
                PermanentType::ALL.to_vec()
            },
            Atoms {
                relation: Some(StaticObjectRelation::AttachedToSource),
                ..Atoms::default()
            },
        ))));
    }
    selection::or_predicate(lowering, affected, changes, |lowering| {
        lower_affected(lowering, affected, host, changes)
    })
}

/// The deployed spell selector follows the current spell controller. Its
/// type union is evaluated against the current characteristics on the stack.
fn controlled_instant_or_sorcery(filter: &ir::ObjectFilter) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return false;
    };
    if parts.len() != 2 {
        return false;
    }
    let controlled = |part: &ir::ObjectFilter| {
        matches!(
            part,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    let domain = |part: &ir::ObjectFilter| {
        matches!(part,
        ir::ObjectFilter::AnyOf(types) if matches!(types.as_slice(),
            [ir::ObjectFilter::CardType(CardType::Instant), ir::ObjectFilter::CardType(CardType::Sorcery)]
            | [ir::ObjectFilter::CardType(CardType::Sorcery), ir::ObjectFilter::CardType(CardType::Instant)]))
    };
    (controlled(&parts[0]) && domain(&parts[1])) || (domain(&parts[0]) && controlled(&parts[1]))
}

fn bind_spell_grant(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: Affected,
    changes: &[Change],
) -> Lowered<Affected> {
    // A casting election and an ongoing spell-control selector share an IR
    // relation, but only the conspire consumer uses the former contract.
    let affected = if let Affected::CastSpell(selector) = affected {
        if !matches!(changes, [Change::Grant(granted)]
            if conspire_companion(granted))
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("ability given to spells other than conspire"),
            ));
        }
        Affected::Selector(selector)
    } else {
        if matches!(&affected, Affected::Selector(selector)
            if matches!(selector.object_relation, StaticObjectRelation::SpellsCastBySourceController(_)))
            && changes.iter().any(|change| {
                matches!(change, Change::Grant(granted)
                if conspire_companion(granted))
            })
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Slot("spell controller grant"),
            ));
        }
        affected
    };
    Ok(affected)
}

/// "Each noncreature spell you cast from exile has conspire" lowers through
/// the same `GrantAbility` + `ConspirePaid` companion contract as other
/// static conspire grants.
fn conspire_from_exile(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    players: &ir::PlayerSet,
    changes: &[ir::Change],
) -> Option<Lowered<super::NodeAbility>> {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let [
        ir::Change::PlayerRule(ir::PlayerRule::SpellsHaveAbilities {
            spells,
            from,
            nth_each_turn: None,
            abilities,
        }),
    ] = changes
    else {
        return None;
    };
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        return None;
    }
    let ir::Operand::List(items) = abilities.as_ref() else {
        return None;
    };
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = items.as_slice()
    else {
        return None;
    };
    if family != "SpellEffect" || form != "Conspire" || !operands.is_empty() {
        return None;
    }
    let (rest, Some(vizier_rules::CastOrigin::Exile)) =
        rule_change::split_origin(players, spells, from.as_ref())?
    else {
        return None;
    };
    if !matches!(
        rest,
        ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::CardType(CardType::Creature))
    ) {
        return None;
    }
    Some((|| {
        let conspire = ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Conspire,
            cost: None,
            amount: None,
            filter: None,
        };
        let granted = lowering.field("changes", |lowering| {
            attachment::lower_granted_rules(lowering, &conspire)
        })?;
        let selector = Box::new(selector(
            Vec::new(),
            Atoms {
                relation: Some(StaticObjectRelation::SpellsCastBySourceController(
                    vizier_content_magic::SpellGrantFilter::NoncreatureFromExile,
                )),
                ..Atoms::default()
            },
        ));
        let affected = bind_spell_grant(
            lowering,
            ability,
            Affected::CastSpell(selector),
            &[Change::Grant(Box::new(granted.clone()))],
        )?;
        let node = combine_grant(
            lowering,
            ability,
            affected,
            &[Change::Grant(Box::new(granted))],
        )?;
        Ok(super::NodeAbility::Static(node))
    })())
}

/// The cast election requires the companion that reads conspire payments.
fn conspire_companion(granted: &attachment::GrantedAbility) -> bool {
    let super::NodeAbility::Group(group) = &granted.ability else {
        return false;
    };
    let [part] = group.parts.as_slice() else {
        return false;
    };
    let super::NodeAbility::Triggered(trigger) = &part.ability else {
        return false;
    };
    trigger.trigger.captures.as_deref() == Some(&[crate::TriggerCapture::ConspirePaid])
}

/// A cast-election selector is evaluated for the player casting the spell.
fn cast_spell_filter(filter: &ir::ObjectFilter) -> Option<vizier_content_magic::SpellGrantFilter> {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::CardType;
    use vizier_content_magic::SpellGrantFilter;
    let is_cast = |part: &F| {
        matches!(
            part,
            F::Cast {
                by: Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
                from: None
            }
        )
    };
    let is_instant_or_sorcery = |part: &F| {
        matches!(
            part,
            F::AnyOf(types) if matches!(
                types.as_slice(),
                [
                    F::CardType(CardType::Instant),
                    F::CardType(CardType::Sorcery)
                ] | [
                    F::CardType(CardType::Sorcery),
                    F::CardType(CardType::Instant)
                ]
            )
        )
    };
    if is_cast(filter) {
        return Some(SpellGrantFilter::All);
    }
    let mut parts = Vec::new();
    let mut stack = vec![filter];
    while let Some(next) = stack.pop() {
        if let F::AllOf(members) = next {
            stack.extend(members.iter().rev());
        } else {
            parts.push(next);
        }
    }
    let mut saw_cast = false;
    let mut noncreature = false;
    let mut instant_or_sorcery = false;
    let mut colors = 0_u8;
    for part in parts {
        if is_cast(part) && !saw_cast {
            saw_cast = true;
        } else if let F::Not(inner) = part
            && matches!(inner.as_ref(), F::CardType(CardType::Creature))
            && !noncreature
        {
            noncreature = true;
        } else if is_instant_or_sorcery(part) && !instant_or_sorcery {
            instant_or_sorcery = true;
        } else if let F::Color(_) | F::AnyOf(_) = part
            && colors == 0
        {
            let alternatives = if let F::AnyOf(members) = part {
                members.as_slice()
            } else {
                std::slice::from_ref(part)
            };
            let list = super::vocabulary::color_alternatives(alternatives)?;
            for color in list {
                colors |= color.runtime_bit();
            }
        } else {
            return None;
        }
    }
    if !saw_cast {
        return None;
    }
    match (noncreature, instant_or_sorcery, colors) {
        (true, false, 0) => Some(SpellGrantFilter::Noncreature),
        (false, true, 0) => Some(SpellGrantFilter::InstantOrSorcery),
        (false, true, mask) if mask != 0 && (mask & !0b1_1111) == 0 => {
            Some(SpellGrantFilter::InstantOrSorceryOfColors(mask))
        }
        _ => None,
    }
}

fn lower_affected(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
    host: Option<PermanentType>,
    changes: &[ir::Change],
) -> Lowered<Affected> {
    let set = match affected {
        ir::EffectSubjects::Objects(set) => set,
        ir::EffectSubjects::Players(..) => {
            return Err(lowering.refuse(
                "EffectSubjects",
                affected,
                NodeCapability::Slot("affected players"),
            ));
        }
    };
    if let Some(affected) = lowering.field("Objects", |lowering| {
        zone_set::lower(lowering, set, changes).transpose()
    })? {
        return Ok(affected);
    }
    lowering.field("Objects", |lowering| match set {
        ir::ObjectSet::One(ir::ObjectRef::Source) => Ok(Affected::Source),
        ir::ObjectSet::One(ir::ObjectRef::AttachedTo(object))
            if matches!(object.as_ref(), ir::ObjectRef::Source) =>
        {
            // The text names the host's type; the card's Enchant ability
            // holds it.
            let Some(host) = host else {
                return Err(lowering.refuse(
                    "ObjectSet",
                    set,
                    NodeCapability::Engine(
                        "host of an attachment that no ability of the face states",
                    ),
                ));
            };
            Ok(Affected::Selector(Box::new(selector(
                vec![host],
                Atoms {
                    relation: Some(StaticObjectRelation::AttachedToSource),
                    ..Atoms::default()
                },
            ))))
        }
        ir::ObjectSet::Zone {
            scope:
                ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    zone: ir::EventZone::Graveyard,
                },
            kind: ir::ObjectKind::Card,
            filter:
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
        } => Ok(Affected::Selector(Box::new(selector(
            vec![PermanentType::Creature],
            Atoms {
                relation: Some(StaticObjectRelation::CardsInSourceControllerGraveyard),
                ..Atoms::default()
            },
        )))),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent | ir::ObjectKind::Any,
            filter,
        } => lowering.field("Zone", |lowering| {
            if lowering.entry_value == Some(super::replacement::EntryChoice::LandPair)
                && let ir::ObjectFilter::AllOf(parts) = filter
                && super::chosen::first_basic_lands(parts)
            {
                return Ok(Affected::FirstLandType);
            }
            if matches!(
                set,
                ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    ..
                }
            ) && super::filter::creature_power_below_source(filter)
            {
                return Ok(Affected::CreaturePowerBelowSource);
            }
            if super::object_history::previous_attack(filter) {
                return Ok(Affected::PreviousAttack);
            }
            let mut atoms = Atoms::default();
            lowering.field("filter", |lowering| atoms.add(lowering, filter, false))?;
            // The filter is resolved in the layer of the contribution. A
            // keyword test must follow grants and removals, never grant itself.
            let permitted = match atoms.object_filter {
                // A grant of layer 6 waits for the keywords that the layer
                // leaves each object.
                Some(StaticObjectFilter::HasKeyword(_)) => {
                    changes.iter().all(grants_an_ability)
                        || (atoms.types == [PermanentType::Creature]
                            && matches!(
                                changes,
                                [ir::Change::Pump {
                                    power: ir::Expr::Constant(_),
                                    toughness: ir::Expr::Constant(_)
                                }]
                            ))
                }
                Some(StaticObjectFilter::Modified) => {
                    atoms.types == [PermanentType::Creature]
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
                    | StaticObjectFilter::Counter(_)
                    | StaticObjectFilter::State(_),
                ) => true,
            };
            if !permitted {
                return Err(lowering.refuse(
                    "ObjectFilter",
                    filter,
                    NodeCapability::Engine(
                        "static selector that reads a fact which its own layer changes",
                    ),
                ));
            }
            if atoms.landwalk_family {
                let valid = atoms.types == [PermanentType::Creature]
                    && !atoms.type_union
                    && atoms.excluded_types.is_empty()
                    && atoms.subtypes.is_empty()
                    && atoms.supertype.is_none()
                    && atoms.color.is_none()
                    && atoms.controller.is_none()
                    && atoms.tapped.is_none()
                    && atoms.object_filter.is_none()
                    && !atoms.attacking
                    && !atoms.blocking
                    && !atoms.other
                    && !atoms.nontoken
                    && !atoms.token
                    && atoms.relation.is_none();
                return if valid {
                    Ok(Affected::LandwalkCreatures)
                } else {
                    Err(lowering.refuse(
                        "ObjectFilter",
                        filter,
                        NodeCapability::Slot("landwalk restriction recipients"),
                    ))
                };
            }
            let types = std::mem::take(&mut atoms.types);
            if let Some(relation) = atoms.relation {
                if (matches!(
                    relation,
                    StaticObjectRelation::ChosenCreatureType | StaticObjectRelation::ChosenColor
                ) && types != [PermanentType::Creature])
                    || atoms.source_relation() != StaticObjectRelation::Any
                {
                    return Err(lowering.refuse(
                        "ObjectFilter",
                        filter,
                        NodeCapability::Engine("predicate in a static selector"),
                    ));
                }
            } else {
                atoms.relation = Some(atoms.source_relation());
            }
            Ok(Affected::Selector(Box::new(selector(types, atoms))))
        }),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
            kind: ir::ObjectKind::Spell,
            filter: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        } => Ok(Affected::SourceSpell),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
            kind: ir::ObjectKind::Spell,
            filter,
        } if controlled_instant_or_sorcery(filter) => Ok(Affected::Selector(Box::new(selector(
            Vec::new(),
            Atoms {
                relation: Some(StaticObjectRelation::SpellsCastBySourceController(
                    vizier_content_magic::SpellGrantFilter::InstantOrSorcery,
                )),
                ..Atoms::default()
            },
        )))),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
            kind: ir::ObjectKind::Spell,
            filter,
        } if cast_spell_filter(filter).is_some() => Ok(Affected::CastSpell(Box::new(selector(
            Vec::new(),
            Atoms {
                relation: Some(StaticObjectRelation::SpellsCastBySourceController(
                    cast_spell_filter(filter).expect("validated cast filter"),
                )),
                ..Atoms::default()
            },
        )))),
        ir::ObjectSet::Zone { .. } => zone_set::lower_granted(lowering, set, changes)
            .unwrap_or_else(|| Err(lowering.refuse("ObjectSet", set, static_zone_gap(set)))),
        ir::ObjectSet::One(..) => Err(lowering.refuse(
            "ObjectSet",
            set,
            NodeCapability::Engine("contribution to a referenced object"),
        )),
        ir::ObjectSet::Observed(..)
        | ir::ObjectSet::Matching { .. }
        | ir::ObjectSet::Difference { .. }
        | ir::ObjectSet::Damage(..)
        | ir::ObjectSet::Union(..)
        | ir::ObjectSet::Take { .. }
        | ir::ObjectSet::Transition { .. }
        | ir::ObjectSet::Targets(..)
        | ir::ObjectSet::InZone { .. }
        | ir::ObjectSet::Selected(..)
        | ir::ObjectSet::Created(..)
        | ir::ObjectSet::CostObjects { .. }
        | ir::ObjectSet::DamageSources(..)
        | ir::ObjectSet::Affected(..)
        | ir::ObjectSet::EventGroup
        | ir::ObjectSet::LibraryTops(..)
        | ir::ObjectSet::Unselected(..)
        | ir::ObjectSet::MovedBy { .. }
        | ir::ObjectSet::Copies(..)
        | ir::ObjectSet::Unpaid(..)
        | ir::ObjectSet::Primitive { .. }
        | ir::ObjectSet::Recorded(..)
        | ir::ObjectSet::AnyZone(..)
        | ir::ObjectSet::OutsideTheGame(..)
        | ir::ObjectSet::Earlier { .. }
        | ir::ObjectSet::Scoped
        | ir::ObjectSet::SplicedOnto(..)
        | ir::ObjectSet::TargetsOf(..)
        | ir::ObjectSet::FromHistory { .. }
        | ir::ObjectSet::Prepared(..)
        | ir::ObjectSet::CreationLinkedCards(..)
        | ir::ObjectSet::FromHistoryDestinations { .. }
        | ir::ObjectSet::SacrificedAsEntered(..)
        | ir::ObjectSet::TransitionWhere { .. }
        | ir::ObjectSet::FightParticipants(..)
        | ir::ObjectSet::TargetsFor { .. }
        | ir::ObjectSet::EventGroupDeparture
        | ir::ObjectSet::ExileUntilMatches(..)
        | ir::ObjectSet::ChosenModeTargets
        | ir::ObjectSet::EventDepartureAuras
        | ir::ObjectSet::OracleCopies(..)
        | ir::ObjectSet::CounterRecipients(..)
        | ir::ObjectSet::Blighted(..)
        | ir::ObjectSet::ClashWinningCard
        | ir::ObjectSet::OutsideGiftedCard
        | ir::ObjectSet::PhysicalContacts { .. }
        | ir::ObjectSet::EntryPhysicalContacts => {
            Err(lowering.refuse("ObjectSet", set, super::object_domain::gap(set)))
        }
    })
}

/// The rule that a zone of recipients lacks. A contribution selects
/// permanents, the source spell, the controller's creature cards in a
/// graveyard and the spells that one grant owner reads.
fn static_zone_gap(set: &ir::ObjectSet) -> NodeCapability {
    match super::object_domain::domain(set) {
        super::object_domain::Domain::PublicCards | super::object_domain::Domain::HiddenCards => {
            NodeCapability::Engine("contribution to cards outside the battlefield")
        }
        super::object_domain::Domain::Stack => {
            NodeCapability::Engine("contribution to a set of spells")
        }
        super::object_domain::Domain::Permanents
        | super::object_domain::Domain::Receipt
        | super::object_domain::Domain::Recorded
        | super::object_domain::Domain::Named
        | super::object_domain::Domain::Elsewhere
        | super::object_domain::Domain::Mixed => NodeCapability::Slot("static zone"),
    }
}

/// The properties a filter tests, found once each. A subtype atom can be
/// one subtype or one disjunction; repeating it would mean conjunction.
#[derive(Clone, Default, PartialEq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is one atom of the catalog selector"
)]
struct Atoms {
    type_match: crate::StaticTypeMatch,
    types: Vec<PermanentType>,
    type_union: bool,
    landwalk_family: bool,
    excluded_types: Vec<PermanentType>,
    subtypes: Vec<&'static str>,
    supertype: Option<vizier_content_magic::Supertype>,
    color: Option<(crate::ManaColor, bool)>,
    controller: Option<StaticControllerScope>,
    tapped: Option<bool>,
    object_filter: Option<StaticObjectFilter>,
    attacking: bool,
    blocking: bool,
    /// "Other than the source."
    other: bool,
    /// "Nontoken."
    nontoken: bool,
    /// "Token."
    token: bool,
    relation: Option<StaticObjectRelation>,
}

impl Atoms {
    /// The relation to the source that "other" and "nontoken" make
    /// together.
    fn source_relation(&self) -> StaticObjectRelation {
        if self.token {
            return if self.other {
                StaticObjectRelation::OtherTokenThanSource
            } else {
                StaticObjectRelation::Token
            };
        }
        match (self.other, self.nontoken) {
            (false, false) => StaticObjectRelation::Any,
            (true, false) => StaticObjectRelation::OtherThanSource,
            (false, true) => StaticObjectRelation::Nontoken,
            (true, true) => StaticObjectRelation::OtherNontokenThanSource,
        }
    }

    fn add_union(
        &mut self,
        lowering: &mut Lowering,
        filter: &ir::ObjectFilter,
        filters: &[ir::ObjectFilter],
    ) -> Lowered<()> {
        let repeated = |lowering: &mut Lowering| {
            lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("static selector with two atoms of one kind"),
            )
        };
        if filters
            .iter()
            .all(|part| matches!(part, ir::ObjectFilter::CardType(_)))
        {
            if !self.types.is_empty() {
                return Err(repeated(lowering));
            }
            let types = lowering.each("AnyOf", filters, |lowering, part| {
                let ir::ObjectFilter::CardType(card_type) = part else {
                    unreachable!()
                };
                vocabulary::permanent_type(card_type).ok_or_else(|| {
                    lowering.refuse("CardType", card_type, NodeCapability::Slot("card type"))
                })
            })?;
            for kind in types {
                if self.excluded_types.contains(&kind) {
                    return Err(repeated(lowering));
                }
                if !self.types.contains(&kind) {
                    self.types.push(kind);
                }
            }
            self.type_union = self.types.len() > 1;
            return Ok(());
        }
        if !self.subtypes.is_empty() {
            return Err(repeated(lowering));
        }
        if filters
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::AllOf(_)))
        {
            return self.add_distributed_union(lowering, filter, filters);
        }
        let names = lowering.each("AnyOf", filters, |lowering, part| {
            let ir::ObjectFilter::Subtype(subtype) = part else {
                return Err(lowering.refuse(
                    "ObjectFilter",
                    part,
                    NodeCapability::Engine("static selector union of these parts"),
                ));
            };
            vocabulary::permanent_subtype_name(subtype).ok_or_else(|| {
                lowering.refuse(
                    "SubType",
                    subtype,
                    NodeCapability::Slot("permanent subtype"),
                )
            })
        })?;
        let mut seen = std::collections::BTreeSet::new();
        self.subtypes = names;
        self.subtypes.retain(|name| seen.insert(*name));
        Ok(())
    }

    /// Record the atoms of `filter`; `negated` is set beneath a "not".
    fn add(
        &mut self,
        lowering: &mut Lowering,
        filter: &ir::ObjectFilter,
        negated: bool,
    ) -> Lowered<()> {
        let repeated = |lowering: &mut Lowering| {
            lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("static selector with two atoms of one kind"),
            )
        };
        match filter {
            ir::ObjectFilter::Any if !negated => Ok(()),
            ir::ObjectFilter::AllOf(filters) if !negated => {
                let lowered = lowering.each("AllOf", filters, |lowering, filter| {
                    self.add(lowering, filter, false)
                });
                lowered.map(|_| ())
            }
            ir::ObjectFilter::Not(inner) if !negated => {
                lowering.field("Not", |lowering| self.add(lowering, inner, true))
            }
            ir::ObjectFilter::CardType(card_type) => {
                let Some(kind) = vocabulary::permanent_type(card_type) else {
                    return Err(lowering.refuse(
                        "CardType",
                        card_type,
                        NodeCapability::Slot("card type"),
                    ));
                };
                // Each positive atom in AllOf is required. A negative atom
                // excludes its type even if another listed type is present.
                if negated {
                    if self.types.contains(&kind) {
                        return Err(repeated(lowering));
                    }
                    if !self.excluded_types.contains(&kind) {
                        self.excluded_types.push(kind);
                    }
                } else {
                    if self.type_union {
                        return Err(repeated(lowering));
                    }
                    if self.excluded_types.contains(&kind) {
                        return Err(repeated(lowering));
                    }
                    if !self.types.contains(&kind) {
                        self.types.push(kind);
                    }
                    if self.types.len() > 1 {
                        self.type_match = crate::StaticTypeMatch::All;
                    }
                }
                Ok(())
            }
            ir::ObjectFilter::Subtype(subtype) if !negated => {
                let name = lowering.field("Subtype", |lowering| {
                    vocabulary::permanent_subtype_name(subtype).ok_or_else(|| {
                        lowering.refuse("SubType", subtype, vocabulary::unnamed_subtype(subtype))
                    })
                })?;
                if !self.subtypes.is_empty() {
                    return Err(repeated(lowering));
                }
                self.subtypes.push(name);
                Ok(())
            }
            ir::ObjectFilter::AnyOf(filters) if !negated && !filters.is_empty() => {
                self.add_union(lowering, filter, filters)
            }
            ir::ObjectFilter::Supertype(supertype) if !negated => {
                if self
                    .supertype
                    .replace(vocabulary::supertype(supertype))
                    .is_some()
                {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::Color(color) => {
                let Some(color) =
                    lowering.field("Color", |lowering| vocabulary::color(lowering, color))?
                else {
                    return Err(lowering.refuse(
                        "ObjectFilter",
                        filter,
                        NodeCapability::Engine("colorless as an atom of a static selector"),
                    ));
                };
                if self.color.replace((color, negated)).is_some() {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::ControlledBy(players) if !negated => {
                let scope = composition::controller(lowering, players)?;
                if self.controller.replace(scope).is_some() {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::Modified if !negated => {
                if self
                    .object_filter
                    .replace(StaticObjectFilter::Modified)
                    .is_some()
                {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::HasKeyword(keyword) if !negated => {
                let keyword = lowering.field("HasKeyword", |lowering| {
                    super::keyword::granted(lowering, keyword)
                })?;
                if self
                    .object_filter
                    .replace(StaticObjectFilter::HasKeyword(keyword))
                    .is_some()
                {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            // Both named and unqualified counters require positive presence.
            ir::ObjectFilter::Counters {
                kind,
                comparison,
                value: ir::Expr::Constant(value),
            } if !negated
                && matches!(
                    (comparison, value),
                    (ir::Comparison::Greater | ir::Comparison::NotEqual, 0)
                        | (ir::Comparison::GreaterOrEqual, 1)
                ) =>
            {
                let counter = match kind {
                    Some(kind) => StaticObjectFilter::Counter(
                        lowering
                            .field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?,
                    ),
                    None => StaticObjectFilter::AnyCounter,
                };
                if self.object_filter.replace(counter).is_some() {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::HasKeywordFamily(ir::KeywordFamily::Landwalk) if !negated => {
                if std::mem::replace(&mut self.landwalk_family, true) {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::Tapped => {
                if self.tapped.replace(!negated).is_some() {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::Attacking if !negated => {
                if std::mem::replace(&mut self.attacking, true) {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::Blocking if !negated => {
                if std::mem::replace(&mut self.blocking, true) {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::State(state) if !negated => self.add_state(lowering, filter, *state),
            ir::ObjectFilter::Chosen(ir::ValueKind::CreatureType) if !negated => {
                if lowering.single_entry_value() != Some(crate::EntryValueKind::CreatureType)
                    && lowering.entry_value
                        != Some(super::replacement::EntryChoice::CreatureTypeAndColor)
                {
                    return Err(lowering.refuse(
                        "ObjectFilter",
                        filter,
                        NodeCapability::Binding("entry creature type"),
                    ));
                }
                if self
                    .relation
                    .replace(StaticObjectRelation::ChosenCreatureType)
                    .is_some()
                {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::Chosen(ir::ValueKind::Color) if !negated => {
                if !super::chosen_filter::declared(lowering, crate::EntryValueKind::Color) {
                    return Err(lowering.refuse(
                        "ObjectFilter",
                        filter,
                        NodeCapability::Binding("entry color"),
                    ));
                }
                if self
                    .relation
                    .replace(StaticObjectRelation::ChosenColor)
                    .is_some()
                {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::SameObject(ir::ObjectRef::Source) if negated => {
                if std::mem::replace(&mut self.other, true) {
                    return Err(repeated(lowering));
                }
                Ok(())
            }
            ir::ObjectFilter::Token => {
                if self.nontoken || self.token {
                    return Err(repeated(lowering));
                }
                if negated {
                    self.nontoken = true;
                } else {
                    self.token = true;
                }
                Ok(())
            }
            ir::ObjectFilter::Any
            | ir::ObjectFilter::AllOf(..)
            | ir::ObjectFilter::Not(..)
            | ir::ObjectFilter::Subtype(..)
            | ir::ObjectFilter::Supertype(..)
            | ir::ObjectFilter::ControlledBy(..)
            | ir::ObjectFilter::Attacking
            | ir::ObjectFilter::Blocking
            | ir::ObjectFilter::SameObject(..)
            | ir::ObjectFilter::AnyOf(..)
            | ir::ObjectFilter::Colorless
            | ir::ObjectFilter::HasKeyword(..)
            | ir::ObjectFilter::OwnedBy(..)
            | ir::ObjectFilter::ExiledWith(..)
            | ir::ObjectFilter::Primitive { .. }
            | ir::ObjectFilter::Condition(..)
            | ir::ObjectFilter::Cast { .. }
            | ir::ObjectFilter::EnteredFrom(..)
            | ir::ObjectFilter::HasKeywordFamily(..)
            | ir::ObjectFilter::TargetsAny(..)
            | ir::ObjectFilter::OnStack(..)
            | ir::ObjectFilter::AbilityOf(..)
            | ir::ObjectFilter::HasActivatedAbility(..)
            | ir::ObjectFilter::InSet(..)
            | ir::ObjectFilter::Name(..)
            | ir::ObjectFilter::InZone(..)
            | ir::ObjectFilter::BlockedByObject(..)
            | ir::ObjectFilter::AttackingDefender(..)
            | ir::ObjectFilter::Chosen(..)
            | ir::ObjectFilter::IsCard
            | ir::ObjectFilter::SharesNameWith(..)
            | ir::ObjectFilter::Property { .. }
            | ir::ObjectFilter::Counters { .. }
            | ir::ObjectFilter::Modified
            | ir::ObjectFilter::DamagedBy(..)
            | ir::ObjectFilter::Shares { .. }
            | ir::ObjectFilter::SharesNameWithAny(..)
            | ir::ObjectFilter::SharesNameWithAnother(..)
            | ir::ObjectFilter::DealtExcessBy(..)
            | ir::ObjectFilter::ArrivedThisTurn { .. }
            | ir::ObjectFilter::MadeBy(..)
            | ir::ObjectFilter::SharesWithAny { .. }
            | ir::ObjectFilter::SharesWithEach { .. }
            | ir::ObjectFilter::WasAttachedTo(..)
            | ir::ObjectFilter::State(..)
            | ir::ObjectFilter::AttachedTo(..)
            | ir::ObjectFilter::BlockingObject(..)
            | ir::ObjectFilter::NthCast { .. }
            | ir::ObjectFilter::KickedWith(..)
            | ir::ObjectFilter::HasAttached(..)
            | ir::ObjectFilter::AttachedToPlayer(..)
            | ir::ObjectFilter::Extreme { .. }
            | ir::ObjectFilter::ManaSpentFrom(..)
            | ir::ObjectFilter::SharesColorWith(..)
            | ir::ObjectFilter::ChosenFilter
            | ir::ObjectFilter::SharesColorWithAny(..)
            | ir::ObjectFilter::History { .. }
            | ir::ObjectFilter::ManaSpent { .. }
            | ir::ObjectFilter::AlternateCostPaid(..)
            | ir::ObjectFilter::ManaCostIs(..)
            | ir::ObjectFilter::ManaSymbolInCost(..)
            | ir::ObjectFilter::BlockingAny(..)
            | ir::ObjectFilter::BlockedByAny(..)
            | ir::ObjectFilter::PairedWith(..)
            | ir::ObjectFilter::BandedWith(..)
            | ir::ObjectFilter::AttachedCount { .. }
            | ir::ObjectFilter::ProtectedBy(..)
            | ir::ObjectFilter::NameFirstPrintedIn(..)
            | ir::ObjectFilter::InStartingDeck(..)
            | ir::ObjectFilter::CanTargetOnly(..)
            | ir::ObjectFilter::WouldDestroy(..)
            | ir::ObjectFilter::TargetableBy(..)
            | ir::ObjectFilter::CouldEnchant(..)
            | ir::ObjectFilter::CouldProduce(..)
            | ir::ObjectFilter::CouldProduceManaOf(..)
            | ir::ObjectFilter::ExiledBy { .. }
            | ir::ObjectFilter::Noted(..)
            | ir::ObjectFilter::ChosenBy { .. }
            | ir::ObjectFilter::ChosenOn { .. }
            | ir::ObjectFilter::DraftNoted(..)
            | ir::ObjectFilter::InPile(..)
            | ir::ObjectFilter::InSector(..)
            | ir::ObjectFilter::NthChosen(..)
            | ir::ObjectFilter::AttackingSame(..)
            | ir::ObjectFilter::CastFromAmong(..)
            | ir::ObjectFilter::SharesTypeFrom { .. }
            | ir::ObjectFilter::SharesMostCommonColor(..)
            | ir::ObjectFilter::TargetCount(..)
            | ir::ObjectFilter::MostCommonCreatureTypeIn(..)
            | ir::ObjectFilter::SharesColorWithMana(..)
            | ir::ObjectFilter::ManaCostPayableWith(..)
            | ir::ObjectFilter::TargetedBy(..)
            | ir::ObjectFilter::ColorOutsideCommanderIdentity(..)
            | ir::ObjectFilter::CouldBeEnchantedBy(..)
            | ir::ObjectFilter::CreatedWith(..)
            | ir::ObjectFilter::AssimilatedWith(..)
            | ir::ObjectFilter::CommanderOf(..)
            | ir::ObjectFilter::NameMatches(..)
            | ir::ObjectFilter::RepresentsCharacter(..)
            | ir::ObjectFilter::PrintingHas(..)
            | ir::ObjectFilter::CastPaymentParticipant { .. }
            | ir::ObjectFilter::HasUnsharedCreatureTypeFrom { .. }
            | ir::ObjectFilter::RepresentsAnimal(..)
            | ir::ObjectFilter::RepresentsCharacterTrait(..)
            | ir::ObjectFilter::NameFromChoice(..)
            | ir::ObjectFilter::IllustratedByChoice(..)
            | ir::ObjectFilter::SharesPlaneAffiliationColor { .. }
            | ir::ObjectFilter::HasReminderText
            | ir::ObjectFilter::MatchesAnyCreatureType { .. }
            | ir::ObjectFilter::ControlledContinuouslySince { .. }
            | ir::ObjectFilter::HasDefinedCharacteristics
            | ir::ObjectFilter::HasBasicLandType => Err(lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("predicate in a static selector"),
            )),
        }
    }
}

/// The catalog's permanent selector for the atoms of a filter.
pub(super) fn global_color_selector() -> StaticPermanentSelector {
    selector(Vec::new(), Atoms::default())
}

fn selector(types: Vec<PermanentType>, atoms: Atoms) -> StaticPermanentSelector {
    let (color, color_negated) = atoms
        .color
        .map_or((None, false), |(color, negated)| (Some(color), negated));
    StaticPermanentSelector {
        permanent_types: types,
        type_match: atoms.type_match,
        excluded_permanent_types: atoms.excluded_types,
        subtypes: atoms.subtypes.into_iter().map(str::to_owned).gather(),
        supertype: atoms.supertype,
        color,
        color_negated,
        controller: atoms.controller.unwrap_or(StaticControllerScope::Any),
        tapped: atoms.tapped,
        source_tapped: None,
        object_filter: atoms.object_filter,
        attacking: atoms.attacking,
        blocking: atoms.blocking,
        object_relation: atoms.relation.unwrap_or(StaticObjectRelation::Any),
        predicate: None,
    }
}

/// Rule 105.2. The empty set is colorless. A chosen color has a
/// separate binding and cannot be represented by a fixed bit mask.
pub(crate) fn color_mask(colors: &[ir::ManaColor]) -> Option<u8> {
    let mut mask = 0;
    for color in colors {
        let bit = vocabulary::fixed_color(color)?.runtime_bit();
        if bit == 0 || mask & bit != 0 {
            return None;
        }
        mask |= bit;
    }
    Some(mask)
}

pub(super) fn color_set(mask: u8) -> NodeStatic {
    color_contribution(ColorChange::Set(mask))
}

fn color_contribution(color: ColorChange) -> NodeStatic {
    let (kind, mask) = color.contribution();
    let mut emitter = Emitter::default();
    let input = emitter.constant(i64::from(mask));
    emitter.push(Operation::EmitContribution {
        kind,
        inputs: vec![input],
    });
    source_contribution(
        emitter.finish(ProgramKind::ContinuousContribution),
        Vec::new(),
        false,
    )
}

fn lower_recipient_change(
    lowering: &mut Lowering,
    change: &ir::Change,
    creature: bool,
) -> Lowered<Change> {
    let host = std::mem::take(&mut lowering.host);
    let enchanted_controller = std::mem::take(&mut lowering.enchanted_controller);
    let enchanted_land = std::mem::take(&mut lowering.enchanted_land);
    let source_creature = std::mem::replace(&mut lowering.source_creature, creature);
    let spell_x = std::mem::take(&mut lowering.spell_x);
    let entry_value = std::mem::take(&mut lowering.entry_value);
    let casting_input = std::mem::take(&mut lowering.casting_input);
    let counted_part = std::mem::take(&mut lowering.counted_part);
    let zones = std::mem::take(&mut lowering.zones);
    let result = lower_change(lowering, change);
    lowering.host = host;
    lowering.enchanted_controller = enchanted_controller;
    lowering.enchanted_land = enchanted_land;
    lowering.source_creature = source_creature;
    lowering.spell_x = spell_x;
    lowering.entry_value = entry_value;
    lowering.casting_input = casting_input;
    lowering.counted_part = counted_part;
    lowering.zones = zones;
    result
}

/// One change of the ability. Fixed and count-scaled stat operands retain
/// their separate contribution contracts.
fn lower_change(lowering: &mut Lowering, change: &ir::Change) -> Lowered<Change> {
    if let Some(contributions) = characteristic_changes::lower(lowering, change) {
        return contributions.map(Change::Characteristic);
    }
    match change {
        ir::Change::Pump { power, toughness } => {
            if let (ir::Expr::Constant(power), ir::Expr::Constant(toughness)) = (power, toughness) {
                Ok(Change::Pump(*power, *toughness))
            } else {
                counted_value::lower(lowering, power, toughness).map(Change::CountPump)
            }
        }
        ir::Change::Colors {
            mode: ir::ChangeMode::Set,
            colors,
        } => color_mask(colors)
            .map(|mask| Change::Colors(ColorChange::Set(mask)))
            .ok_or_else(|| {
                lowering.refuse("Change", change, NodeCapability::Slot("static color set"))
            }),
        ir::Change::Colors {
            mode: ir::ChangeMode::Add,
            colors,
        } => color_mask(colors)
            .filter(|mask| *mask != 0)
            .map(|mask| Change::Colors(ColorChange::Add(mask)))
            .ok_or_else(|| {
                lowering.refuse(
                    "Change",
                    change,
                    NodeCapability::Slot("static color addition"),
                )
            }),
        ir::Change::ChosenType {
            mode: ir::ChangeMode::Set,
            kind: ir::ValueKind::LandType,
        } if lowering.single_entry_value() == Some(crate::EntryValueKind::BasicLandType) => {
            Ok(Change::EntryLandType)
        }
        ir::Change::ChosenColor {
            mode: ir::ChangeMode::Set,
        } if lowering.single_entry_value() == Some(crate::EntryValueKind::Color) => {
            Ok(Change::EntryColor)
        }
        ir::Change::SetLandType(value)
            if lowering.entry_value == Some(super::replacement::EntryChoice::LandPair)
                && super::chosen::second_land_type(value) =>
        {
            Ok(Change::SecondLandType)
        }
        // Rule 201.5. The new name is a semantic literal. Self-references
        // in other abilities continue to identify their original source.
        ir::Change::SetName(name) if !name.trim().is_empty() => {
            lowering.card_names.insert(name.clone());
            Ok(Change::Replace(Replacement::Name(
                vizier_content_magic::semantic_descriptor_hash(
                    vizier_rules::SemanticNamespace::CardName,
                    name,
                ),
            )))
        }
        ir::Change::SetCardTypes(types) => {
            characteristic_changes::set_card_types(lowering, change, types, false)
                .map(card_types_change)
        }
        ir::Change::ReplaceCardTypes(types) => {
            characteristic_changes::set_card_types(lowering, change, types, true)
                .map(card_types_change)
        }
        ir::Change::AddCardType(kind) => vocabulary::permanent_type(kind)
            .map(|kind| Change::Replace(Replacement::AddCardType(kind)))
            .ok_or_else(|| {
                lowering.refuse(
                    "Change",
                    change,
                    NodeCapability::Slot("added permanent type"),
                )
            }),
        ir::Change::RemoveAllAbilities => Ok(Change::Replace(Replacement::Abilities)),
        ir::Change::SetBasePowerToughness {
            power: Some(ir::Expr::Constant(power)),
            toughness: Some(ir::Expr::Constant(toughness)),
        } => Ok(Change::Replace(Replacement::Base(*power, *toughness))),
        ir::Change::SetBasePowerToughness {
            power: Some(ir::Expr::Constant(power)),
            toughness: None,
        } => Ok(Change::Replace(Replacement::BasePower(*power))),
        ir::Change::SetBasePowerToughness {
            power: None,
            toughness: Some(ir::Expr::Constant(toughness)),
        } => Ok(Change::Replace(Replacement::BaseToughness(*toughness))),
        // The value of each recipient, which the engine reads in layer 7b.
        ir::Change::SetBasePowerToughness {
            power: Some(power),
            toughness: Some(toughness),
        } if counted_value::own_mana_value(power) && counted_value::own_mana_value(toughness) => {
            Ok(Change::ManaValueBase)
        }
        ir::Change::SetBasePowerToughness {
            power: Some(power),
            toughness: Some(toughness),
        } if let Some(kind) = counted_value::own_counters(power, toughness) => lowering
            .field("kind", |lowering| {
                super::vocabulary::counter_kind(lowering, kind)
            })
            .map(Change::CounterBase),
        // Any other static base value is a constant of its program or one
        // value of the source.
        ir::Change::SetBasePowerToughness {
            power: Some(power),
            toughness: Some(toughness),
        } if let Some(scaled) =
            lowering.trial(|lowering| counted_value::base(lowering, power, toughness)) =>
        {
            Ok(Change::CountBase(Box::new(scaled)))
        }
        ir::Change::SetBasePowerToughness { power, toughness }
            if let Some(scaled) = lowering.trial(|lowering| {
                counted_value::one_axis(lowering, power.as_ref(), toughness.as_ref())
            }) =>
        {
            Ok(Change::CountBase(Box::new(scaled)))
        }
        ir::Change::CreatureTypesOf { object, mode } => {
            lowering.field("CreatureTypesOf", |lowering| {
                let set = counted_value::named_card(lowering, object)?;
                Ok(Change::Gain(super::acquired::Collection::CreatureTypes {
                    add: matches!(mode, ir::ChangeMode::Add),
                    set: Box::new(set),
                }))
            })
        }
        ir::Change::SetBasePowerToughness { .. } => Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("base value that a static ability computes"),
        )),
        ir::Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Artifact(types))) => {
            let [kind] = types.as_slice() else {
                return Err(lowering.refuse(
                    "Change",
                    change,
                    NodeCapability::Slot("artifact subtype replacement"),
                ));
            };
            Ok(Change::Replace(Replacement::Artifact(artifact_name(kind))))
        }
        ir::Change::Subtypes(edit) => lowering
            .field("Subtypes", |lowering| subtype_change::lower(lowering, edit))
            .map(Change::Subtypes),
        ir::Change::SetController(ir::PlayerRef::AbilityController) => {
            Ok(Change::Control(ContributionKind::SetController))
        }
        ir::Change::SetController(ir::PlayerRef::Holder(ir::Designation::Monarch)) => {
            Ok(Change::Control(ContributionKind::SetControllerToMonarch))
        }
        ir::Change::GrantKeyword(ir::Keyword::Protection(quality))
            if keyword::multicolored_protection(quality) =>
        {
            Ok(Change::ProtectionMulticolored)
        }
        ir::Change::GrantKeyword(granted) => lowering.field("GrantKeyword", |lowering| {
            if let Some(ward) = keyword::granted_ward(lowering, granted) {
                ward.map(|granted| Change::Grant(Box::new(granted)))
            } else if let Some(companion) = keyword::companion(granted) {
                Ok(Change::Grant(Box::new(companion)))
            } else {
                keyword::marker(lowering, granted).map(Change::Keyword)
            }
        }),
        ir::Change::LosesAbility(operand) => lowering
            .field("LosesAbility", |lowering| {
                keyword::removed(lowering, operand)
            })
            .map(Change::RemoveKeyword),
        ir::Change::Rule(rule) => lowering.field("Rule", |lowering| {
            if let Some(program) = selection::static_block(lowering, rule)? {
                return Ok(Change::BlockedBy(Box::new(program)));
            }
            rule_change::lower(lowering, rule).map(Change::Rule)
        }),
        ir::Change::GrantAbility(granted) if vocabulary::legendary_bands(granted) => Ok(
            Change::Keyword(crate::GrantedKeyword::BandsWithOtherLegendary),
        ),
        ir::Change::GrantAbility(granted)
            if matches!(
                granted.as_ref(),
                ir::Ability::Mechanic {
                    mechanic: ir::Mechanic::Banding | ir::Mechanic::Phasing,
                    ..
                }
            ) =>
        {
            lowering.field("GrantAbility", |lowering| {
                super::continuous::granted_keyword_ability(lowering, granted).map(Change::Keyword)
            })
        }
        ir::Change::GrantAbility(granted) => lowering.field("GrantAbility", |lowering| {
            if let Some(color) = super::vocabulary::protection_except_source(
                granted,
                lowering.single_entry_value() == Some(crate::EntryValueKind::Color),
            ) {
                return Ok(Change::ExemptProtection(color));
            }
            attachment::lower_granted_rules(lowering, granted)
                .map(|granted| Change::Grant(Box::new(granted)))
        }),
        ir::Change::GainAbilitiesOf { .. } => {
            if let Some(collection) = super::acquired::collection(change) {
                Ok(Change::Gain(collection))
            } else if let Some((families, objects)) = super::acquired::keywords_of(change) {
                lowering.field("GainAbilitiesOf", |lowering| {
                    counted_value::selected_set(lowering, objects).map(|set| {
                        Change::Gain(super::acquired::Collection::Keywords {
                            families,
                            set: Box::new(set),
                        })
                    })
                })
            } else if let Some(refused) = super::acquired::hidden_top(lowering, change) {
                Err(refused)
            } else if let Some(described) = super::acquired::described(change) {
                lowering.field("GainAbilitiesOf", |lowering| {
                    counted_value::selected_set(lowering, described.objects).map(|set| {
                        Change::Gain(super::acquired::Collection::Selected {
                            except_mana: described.except_mana,
                            once_each_turn: described.once_each_turn,
                            set: Box::new(set),
                        })
                    })
                })
            } else {
                Err(super::acquired::refusal(lowering, change))
            }
        }
        ir::Change::Primitive { .. }
        | ir::Change::PlayerRule(..)
        | ir::Change::AllCreatureTypes
        | ir::Change::ChosenAbility
        | ir::Change::ChosenColor { .. }
        | ir::Change::ChosenType { .. }
        | ir::Change::RemoveCardType(..)
        | ir::Change::AddSupertype(..)
        | ir::Change::SetController(..)
        | ir::Change::RemoveSupertype(..)
        | ir::Change::SwitchPowerToughness
        | ir::Change::EntersWithCounters { .. }
        | ir::Change::SpellCost(..)
        | ir::Change::CantBeCountered
        | ir::Change::ActivationRule(..)
        | ir::Change::SetLandType(..)
        | ir::Change::CopyOf { .. }
        | ir::Change::AddEnchantmentType(..)
        | ir::Change::SetName(..)
        | ir::Change::ReplaceWord { .. }
        | ir::Change::Continuing { .. }
        | ir::Change::Copiable(..)
        | ir::Change::LandTypes { .. }
        | ir::Change::GrantAbilityIfAbsent(..)
        | ir::Change::AddNames(..)
        | ir::Change::ColorlessDamageSource
        | ir::Change::TextOf { .. }
        | ir::Change::Incorporate(..)
        | ir::Change::ColorOfMana { .. }
        | ir::Change::ChosenName => {
            Err(lowering.refuse("Change", change, super::acquired::unread(change)))
        }
    }
}

/// A replacement of card types has its own program. Types that stay beside
/// the new ones are a type-layer contribution.
fn card_types_change((mask, mode): (u8, crate::CardTypeChangeMode)) -> Change {
    if mode == crate::CardTypeChangeMode::Replace {
        Change::Replace(Replacement::CardTypes(mask))
    } else {
        Change::Characteristic(vec![Characteristic::Types {
            mask,
            mode,
            subtype: None,
        }])
    }
}

pub(super) fn contributions(
    emitter: &mut Emitter,
    pump: Option<(i64, i64)>,
    keywords: &[GrantedKeyword],
) {
    if let Some((power, toughness)) = pump {
        let inputs = vec![emitter.constant(power), emitter.constant(toughness)];
        emitter.push(Operation::EmitContribution {
            kind: ContributionKind::ModifyPowerToughness,
            inputs,
        });
    }
    for keyword in keywords {
        let tag = emitter.constant(keyword.runtime_tag());
        emitter.push(Operation::EmitContribution {
            kind: ContributionKind::GrantKeyword,
            inputs: vec![tag],
        });
    }
}

fn attached_subtypes(
    selector: StaticPermanentSelector,
    pump: Option<(i64, i64)>,
    keywords: &[GrantedKeyword],
    edit: &subtype_change::Edit,
) -> Option<NodeStatic> {
    if selector.object_relation != StaticObjectRelation::AttachedToSource {
        return None;
    }
    let [host] = selector.permanent_types.as_slice() else {
        return None;
    };
    let mut emitter = Emitter::default();
    let effect = if let subtype_change::Edit::Land(lands) = edit
        && let [land_type] = lands.as_slice()
    {
        if *host != PermanentType::Land || pump.is_some() || !keywords.is_empty() {
            return None;
        }
        let bit = emitter.constant(i64::from(land_type.runtime_bit()));
        emitter.push(Operation::EmitContribution {
            kind: ContributionKind::SetBasicLandType,
            inputs: vec![bit],
        });
        EffectSpec::StaticBasicLandType {
            land_type: *land_type,
            selector,
            nonbasic_only: false,
        }
    } else {
        use crate::StaticPermanentEffect;
        let mut effects = Vec::new();
        contributions(&mut emitter, pump, keywords);
        if let Some((power, toughness)) = pump {
            effects.push(StaticPermanentEffect::ModifyPowerToughness { power, toughness });
        }
        effects.extend(
            keywords
                .iter()
                .copied()
                .map(StaticPermanentEffect::GrantKeyword),
        );
        edit.append(*host, &mut emitter, &mut effects)?;
        if effects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return None;
        }
        EffectSpec::StaticSelectedPermanentEffects { selector, effects }
    };
    Some(NodeStatic {
        contribution: None,
        effects: vec![effect],
        program: emitter.finish(ProgramKind::ContinuousContribution),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    })
}

fn changes_power(change: &Change) -> bool {
    matches!(change, Change::Pump(..) | Change::CountPump(..))
}

/// The catalog spec and the program for the changes of one static ability.
fn combine(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: Affected,
    changes: &[Change],
) -> Lowered<NodeStatic> {
    let node = combine_changes(lowering, ability, affected, changes)?;
    selection::admit(lowering, (TYPE, ability), &node)?;
    Ok(node)
}

/// One color change applies to the source or to the objects that a selector names.
fn single_color_change(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: Affected,
    color: ColorChange,
) -> Lowered<NodeStatic> {
    match affected {
        Affected::Source if matches!(color, ColorChange::Set(_)) => Ok(color_contribution(color)),
        Affected::Selector(selector)
            if selector.attached_to_source() || matches!(color, ColorChange::Set(_)) =>
        {
            let mut node = color_contribution(color);
            node.contribution.as_mut().expect("typed colors").selector = *selector;
            Ok(node)
        }
        Affected::Selector(_)
        | Affected::Source
        | Affected::SourceSpell
        | Affected::CastSpell(_)
        | Affected::PreviousAttack
        | Affected::FirstLandType
        | Affected::CreaturePowerBelowSource
        | Affected::LandwalkCreatures => Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("static color recipient"),
        )),
    }
}

fn combine_changes(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: Affected,
    changes: &[Change],
) -> Lowered<NodeStatic> {
    // Each change of a zone domain applies in its own layer to every object
    // of the domain.
    if let Some(node) = zone_set::combine(lowering, ability, &affected, changes) {
        return node;
    }
    // A granted ability has a definition of its own, so the grant owner
    // takes it and returns here with the other changes.
    let grants = changes
        .iter()
        .any(|change| matches!(change, Change::Grant(..)));
    if characteristics::owns(changes) && !grants {
        let source_creature = lowering.source_creature;
        return characteristics::combine(affected, changes, source_creature).ok_or_else(|| {
            lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Slot("static characteristic combination"),
            )
        });
    }
    if let [Change::CountBase(scaled)] = changes {
        return counted_value::combine_base(lowering, ability, affected, scaled);
    }
    if let [Change::BlockedBy(program)] = changes {
        let program = (**program).clone();
        return match affected {
            Affected::Source => Ok(source_contribution(program, Vec::new(), false)),
            Affected::Selector(selector) => {
                Ok(selected_contribution(*selector, program, Vec::new(), false))
            }
            Affected::SourceSpell
            | Affected::CastSpell(_)
            | Affected::PreviousAttack
            | Affected::FirstLandType
            | Affected::CreaturePowerBelowSource
            | Affected::LandwalkCreatures => Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("no block rule about described attackers for this set"),
            )),
        };
    }
    // The condition owner supplies the live defending-player relation. The
    // restriction consumes it only for an attached creature's block prohibition.
    if lowering.guards.owner_evasion
        && let Affected::Selector(selector) = &affected
        && selector.attached_to_source()
        && selector.permanent_types == [PermanentType::Creature]
        && matches!(changes, [Change::Rule(Rule::CantBeBlocked)])
    {
        return Ok(selected_contribution(
            (**selector).clone(),
            crate::compiler_effects::constant_restriction_program(
                Vec::new(),
                RestrictionKind::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent,
            ),
            Vec::new(),
            false,
        ));
    }
    // Apply the restriction to the enchanted creature using its live
    // attachment selector. The source of the rule stays the Aura.
    if let [Change::Rule(rule @ (Rule::CantBlock | Rule::CantBeBlocked))] = changes
        && let Affected::Selector(selector) = &affected
        && selector.attached_to_source()
        && selector.permanent_types == [PermanentType::Creature]
    {
        let mut emitter = Emitter::default();
        // The selected-permanent decoder uses an inclusive power bound.
        // Its minimum covers every blocker, including negative power.
        if *rule == Rule::CantBeBlocked {
            Rule::CantBeBlockedByPowerAtLeast(i64::MIN).emit(&mut emitter);
        } else {
            rule.emit(&mut emitter);
        }
        return Ok(selected_contribution(
            (**selector).clone(),
            emitter.finish(ProgramKind::ContinuousContribution),
            Vec::new(),
            false,
        ));
    }
    if changes
        .iter()
        .any(|change| matches!(change, Change::ProtectionMulticolored))
    {
        if let [Change::ProtectionMulticolored] = changes
            && let Affected::Selector(selector) = affected
            && selector.attached_to_source()
            && selector.permanent_types == [PermanentType::Creature]
        {
            let effects = [crate::StaticPermanentEffect::ProtectionFromMulticolored {
                source_attachment_exempt: false,
            }];
            let program =
                crate::compiler_static_selected::static_selected_permanent_effects_program(
                    &effects,
                );
            return Ok(selected_contribution(*selector, program, Vec::new(), false));
        }
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("multicolored protection recipient or combination"),
        ));
    }
    // This deployed contribution program admits a power/toughness change
    // and a blocking restriction on the same source, under one live guard.
    if matches!(affected, Affected::Source)
        && let [
            Change::Pump(power, toughness),
            Change::Rule(Rule::CantBeBlockedByMoreThanOne),
        ] = changes
    {
        let mut emitter = Emitter::default();
        contributions(&mut emitter, Some((*power, *toughness)), &[]);
        Rule::CantBeBlockedByMoreThanOne.emit(&mut emitter);
        return Ok(source_contribution(
            emitter.finish(ProgramKind::ContinuousContribution),
            Vec::new(),
            false,
        ));
    }
    if let Some((counted, keywords)) = counted_value::with_keywords(changes) {
        return counted_value::combine(lowering, ability, affected, counted, keywords);
    }
    if changes
        .iter()
        .any(|change| matches!(change, Change::ExemptProtection(_)))
    {
        if let [Change::ExemptProtection(color)] = changes
            && let Affected::Selector(selector) = affected
            && selector.attached_to_source()
            && lowering.host == Some(Host::Typed(PermanentType::Creature))
            && let Some(program) = crate::compiler_static::protection_from_color(*color, true)
        {
            return Ok(selected_contribution(*selector, program, Vec::new(), false));
        }
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("protection exemption")));
    }
    if changes
        .iter()
        .any(|change| matches!(change, Change::Control(_)))
        && !matches!(changes, [Change::Control(_)])
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("control change combination"),
        ));
    }
    if changes
        .iter()
        .any(|change| matches!(change, Change::Grant(..)))
    {
        return combine_grant(lowering, ability, affected, changes);
    }
    // The existing catalog represents this restriction as an ability of
    // the attached creature, so its source remains the blocking creature.
    if let Affected::Selector(selector) = &affected
        && selector.attached_to_source()
        && selector.permanent_types == [PermanentType::Creature]
        && let [prefix @ .., Change::Rule(Rule::CanBlockOnlyFlying)] = changes
        && prefix
            .iter()
            .all(|change| matches!(change, Change::Keyword(_)))
    {
        let mut emitter = Emitter::default();
        Rule::CanBlockOnlyFlying.emit(&mut emitter);
        let granted = attachment::GrantedAbility {
            ability: super::NodeAbility::Static(NodeStatic {
                contribution: None,
                effects: Vec::new(),
                program: emitter.finish(ProgramKind::ContinuousContribution),
                zones: None,
                grant: None,
                additional_costs: Vec::new(),
                event_body: None,
            }),
            display: None,
            keyword: false,
            joined: false,
        };
        let mut combined = prefix.to_vec();
        combined.push(Change::Grant(Box::new(granted)));
        return combine_grant(lowering, ability, affected, &combined);
    }
    if let Some(node) = animation::subtype_changes(lowering, ability, &affected, changes) {
        return node;
    }
    if changes
        .iter()
        .any(|change| matches!(change, Change::Replace(_)))
    {
        return replacement::combine(affected, changes).ok_or_else(|| {
            lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("characteristic replacement of this recipient"),
            )
        });
    }
    if changes
        .iter()
        .any(|change| matches!(change, Change::RemoveKeyword(_)))
    {
        return removal::combine(affected, changes).ok_or_else(|| {
            lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("keyword removal beside this other change"),
            )
        });
    }
    if let [Change::Colors(color)] = changes {
        return single_color_change(lowering, ability, affected, *color);
    }
    if changes
        .iter()
        .any(|change| matches!(change, Change::Colors(_)))
        && let Affected::Selector(selector) = affected
    {
        return attached_color_changes(*selector, changes).ok_or_else(|| {
            lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("color change beside another change"),
            )
        });
    }
    combine_contributions(lowering, ability, affected, changes)
}

fn selects_lands(selector: &StaticPermanentSelector) -> bool {
    !selector.attached_to_source()
        && (selector.permanent_types == [PermanentType::Land]
            || (!selector.subtypes.is_empty()
                && selector.permanent_types.is_empty()
                && selector.subtypes.iter().all(|name| {
                    crate::BasicLandType::ALL
                        .iter()
                        .any(|land| land.oracle_name() == name)
                })))
}

fn lower_power_restriction() -> NodeStatic {
    NodeStatic {
        contribution: None,
        effects: Vec::new(),
        program: crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            RestrictionKind::CantBeBlockedByLowerPower,
        ),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }
}

fn combine_contributions(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: Affected,
    changes: &[Change],
) -> Lowered<NodeStatic> {
    let mut emitter = Emitter::default();
    let refuse = |lowering: &mut Lowering, slot: &'static str| {
        lowering.refuse(TYPE, ability, NodeCapability::Slot(slot))
    };
    match (affected, changes) {
        (Affected::LandwalkCreatures, [Change::Rule(Rule::LandwalkDoesNotApply)]) => {
            Rule::LandwalkDoesNotApply.emit(&mut emitter);
            Ok(NodeStatic {
                contribution: None,
                effects: Vec::new(),
                program: emitter.finish(ProgramKind::ContinuousContribution),
                zones: None,
                grant: None,
                additional_costs: Vec::new(),
                event_body: None,
            })
        }
        (Affected::LandwalkCreatures, _) => Err(refuse(lowering, "landwalk restriction change")),
        (Affected::CreaturePowerBelowSource, [Change::Rule(Rule::CantBlockSource)]) => {
            Ok(lower_power_restriction())
        }
        (Affected::CreaturePowerBelowSource, _) => Err(refuse(lowering, "relative blocker rule")),
        (Affected::Selector(selector), [Change::Subtypes(subtype_change::Edit::Land(lands))])
            if let [land_type] = lands.as_slice()
                && selects_lands(&selector) =>
        {
            let mut selector = *selector;
            if selector.permanent_types.is_empty() {
                selector.permanent_types.push(PermanentType::Land);
            }
            Ok(selected_contribution(
                selector,
                crate::compiler_static::static_set_basic_land_type_program(*land_type),
                Vec::new(),
                false,
            ))
        }
        // The engine tests the first choice against basic lands and
        // applies the second from the same source (rules 305.7, 607.2d).
        (Affected::FirstLandType, [Change::SecondLandType]) => Ok(selected_contribution(
            crate::compiler_static::land_selector(Vec::new(), false),
            crate::compiler_static::static_attached_chosen_basic_land_type_program(),
            Vec::new(),
            false,
        )),
        (Affected::FirstLandType, _) => Err(refuse(lowering, "chosen land type substitution")),
        (Affected::Selector(selector), [Change::EntryLandType])
            if selector.attached_to_source()
                && selector.permanent_types == [PermanentType::Land] =>
        {
            let program = crate::compiler_static::static_attached_chosen_basic_land_type_program();
            Ok(selected_contribution(*selector, program, Vec::new(), false))
        }
        // Layer 5 reads what earlier layers settled of each object, so any
        // described set can take the source's chosen color (rule 613.1e).
        (Affected::Selector(selector), [Change::EntryColor]) => {
            emitter.push(Operation::EmitContribution {
                kind: ContributionKind::SetSourceChosenColor,
                inputs: Vec::new(),
            });
            let program = emitter.finish(ProgramKind::ContinuousContribution);
            Ok(selected_contribution(*selector, program, Vec::new(), false))
        }
        // These deployed restrictions apply to each selected object. The
        // attack restriction resolves the attached object's controller at
        // declaration time; it must retain the contribution source.
        (
            Affected::Source,
            [
                Change::Rule(
                    rule @ (Rule::AttacksAttachedController
                    | Rule::MustBeBlockedByAllFlying
                    | Rule::BlockableOnlyByWalls
                    | Rule::CantAttackUnlessControllerPays(..)
                    | Rule::CantBlockUnlessControllerPays(..)),
                ),
            ],
        ) => {
            rule.emit(&mut emitter);
            Ok(source_contribution(
                emitter.finish(ProgramKind::ContinuousContribution),
                Vec::new(),
                false,
            ))
        }
        (
            Affected::Selector(selector),
            [
                Change::Rule(
                    rule @ (Rule::AttacksAttachedController | Rule::MustBeBlockedByAllFlying),
                ),
            ],
        ) => {
            rule.emit(&mut emitter);
            Ok(selected_contribution(
                *selector,
                emitter.finish(ProgramKind::ContinuousContribution),
                Vec::new(),
                false,
            ))
        }
        (Affected::Source, [Change::Gain(collection)]) => Ok(collection.contribution()),
        // Each permanent of a group gains the abilities of one set that the
        // source selects. A whole-collection gain has no group spelling.
        (
            Affected::Selector(selector),
            [
                Change::Gain(
                    collection @ (super::acquired::Collection::Selected { .. }
                    | super::acquired::Collection::Keywords { .. }),
                ),
            ],
        ) => {
            let mut node = collection.contribution();
            if let Some(contribution) = node.contribution.as_mut() {
                contribution.selector = *selector;
            }
            Ok(node)
        }
        (Affected::Source, changes)
            if !changes.is_empty()
                && changes
                    .iter()
                    .all(|change| matches!(change, Change::Rule(Rule::TargetingByColor(..)))) =>
        {
            for change in changes {
                if let Change::Rule(rule) = change {
                    rule.emit(&mut emitter);
                }
            }
            Ok(source_contribution(
                emitter.finish(ProgramKind::ContinuousContribution),
                Vec::new(),
                false,
            ))
        }

        // Filtered blocking and attachment restrictions use the same selected
        // program for a source as for an attached permanent.
        (Affected::Source, changes @ [Change::Rule(Rule::BlockableOnlyByArtifactOrColor(_))]) => {
            attached_rules(
                lowering,
                ability,
                source_selector(vec![PermanentType::Creature]),
                changes,
            )
        }
        (Affected::Source, changes @ [Change::Rule(Rule::AuraAttachment { .. })]) => {
            let source = source_selector(Vec::new());
            attached_rules(lowering, ability, source, changes)
        }
        // The engine reads each of these from a contribution.
        (
            Affected::Source,
            [
                Change::Rule(
                    rule @ (Rule::AttackDespiteDefender | Rule::BlocksEachCombat | Rule::Goaded),
                ),
            ],
        ) => {
            rule.emit(&mut emitter);
            Ok(source_contribution(
                emitter.finish(ProgramKind::ContinuousContribution),
                Vec::new(),
                false,
            ))
        }
        // The catalog reads a rule from one effect, so a rule beside a
        // change of another kind is refused.
        (Affected::Source, changes)
            if !changes.is_empty()
                && changes
                    .iter()
                    .all(|change| matches!(change, Change::Rule(..))) =>
        {
            let rules: Vec<Rule> = changes
                .iter()
                .filter_map(|change| match change {
                    Change::Rule(rule) => Some(*rule),
                    Change::Pump(..)
                    | Change::CountPump(..)
                    | Change::CountBase(_)
                    | Change::ManaValueBase
                    | Change::CounterBase(_)
                    | Change::Keyword(..)
                    | Change::RemoveKeyword(..)
                    | Change::ExemptProtection(..)
                    | Change::ProtectionMulticolored
                    | Change::Characteristic(_)
                    | Change::Grant(..)
                    | Change::Subtypes(..)
                    | Change::EntryColor
                    | Change::SecondLandType
                    | Change::EntryLandType
                    | Change::Colors(_)
                    | Change::Replace(_)
                    | Change::Gain(_)
                    | Change::Control(_)
                    | Change::BlockedBy(_) => None,
                })
                .collect();
            let creature = source_selector(vec![PermanentType::Creature]);
            let bare = source_selector(Vec::new());
            let effects = if matches!(
                rules.as_slice(),
                [Rule::AdditionalBlockCapacity(..)
                    | Rule::CantBeBlockedByColor(_)
                    | Rule::CantAttack
                    | Rule::TapPowerBonus { .. }
                    | Rule::CantBlockPowerUnlessPaid(..)
                    | Rule::IgnoreSummoningSickness
                    | Rule::UnlimitedBlockCapacity
                    | Rule::MayAssignAsUnblocked
                    | Rule::CombatDamageUsingToughness
                    | Rule::Prohibit(..)]
            ) {
                Vec::new()
            } else {
                let Some(effects) = rule_change::source_effects(&rules, &creature, &bare) else {
                    return Err(refuse(lowering, "static source rule"));
                };
                effects
            };
            rule_change::emit_all(&rules, &mut emitter);
            // With no catalog effect, a prohibition of the permanent itself
            // is read as a contribution to the permanent.
            if effects.is_empty() && rules.iter().any(rule_change::Rule::is_of_recipient) {
                return Ok(source_contribution(
                    emitter.finish(ProgramKind::ContinuousContribution),
                    Vec::new(),
                    false,
                ));
            }
            Ok(NodeStatic {
                contribution: None,
                effects,
                program: emitter.finish(ProgramKind::ContinuousContribution),
                zones: None,
                grant: None,
                additional_costs: Vec::new(),
                event_body: None,
            })
        }
        // A spell that can't be countered has the rule while it is on the
        // stack (rule 101.2). The catalog reads it from one restriction.
        (Affected::SourceSpell, [Change::Rule(Rule::Uncounterable)]) => {
            Rule::Uncounterable.emit(&mut emitter);
            Ok(NodeStatic {
                contribution: None,
                effects: vec![EffectSpec::StaticEffectDiscardMayTopdeck(
                    crate::StaticRuleEffect::SpellCantBeCountered,
                )],
                program: emitter.finish(ProgramKind::ContinuousContribution),
                zones: None,
                grant: None,
                additional_costs: Vec::new(),
                event_body: None,
            })
        }
        (Affected::SourceSpell | Affected::CastSpell(_), _) => {
            Err(refuse(lowering, "static spell change"))
        }
        (Affected::PreviousAttack, [Change::Rule(Rule::CantAttack)]) => {
            emitter.push(Operation::EmitRestriction {
                kind: RestrictionKind::CantAttackIfAttackedDuringControllersLastTurn,
                inputs: Vec::new(),
            });
            Ok(NodeStatic {
                contribution: None,
                effects: vec![EffectSpec::StaticSelectedPermanentEffects {
                    selector: bare_creatures(StaticControllerScope::Any),
                    effects: vec![crate::StaticPermanentEffect::RestrictAttackIfAttackedDuringControllersLastTurn],
                }],
                program: emitter.finish(ProgramKind::ContinuousContribution),
                zones: None,
                grant: None,
                additional_costs: Vec::new(),
                event_body: None,
            })
        }
        (Affected::PreviousAttack, _) => Err(refuse(lowering, "previous attack restriction")),
        // A change to the source itself is a change to the permanent: the
        // catalog's selector names the source relation (rule 613). Power
        // and toughness apply while it is a creature.
        (Affected::Source, changes)
            if !changes
                .iter()
                .any(|change| matches!(change, Change::Rule(..)))
                && (lowering.source_creature
                    || lowering.source_has_power
                    || !changes.iter().any(changes_power)) =>
        {
            let types = if lowering.source_creature || changes.iter().any(changes_power) {
                vec![PermanentType::Creature]
            } else {
                Vec::new()
            };
            combine(
                lowering,
                ability,
                Affected::Selector(Box::new(source_selector(types))),
                changes,
            )
        }
        (Affected::Source, _) => Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("change that this source cannot hold"),
        )),
        (Affected::Selector(selector), [Change::Control(kind)])
            if selector.object_relation == StaticObjectRelation::AttachedToSource =>
        {
            emitter.push(Operation::EmitContribution {
                kind: *kind,
                inputs: Vec::new(),
            });
            Ok(selected_contribution(
                *selector,
                emitter.finish(ProgramKind::ContinuousContribution),
                Vec::new(),
                false,
            ))
        }
        (Affected::Selector(selector), changes)
            if selector.object_relation == StaticObjectRelation::AttachedToSource
                && changes
                    .iter()
                    .any(|change| matches!(change, Change::Rule(..))) =>
        {
            attached_rules(lowering, ability, *selector, changes)
        }
        (Affected::Selector(selector), changes)
            if changes
                .iter()
                .any(|change| matches!(change, Change::Rule(_)))
                && changes.iter().all(|change| {
                    matches!(
                        change,
                        Change::Rule(Rule::AuraAttachment { .. } | Rule::CantGainControlByOthers)
                            | Change::Keyword(_)
                    )
                }) =>
        {
            attached_rules(lowering, ability, *selector, changes)
        }
        (Affected::Selector(selector), changes) => {
            composition::selected(lowering, ability, *selector, changes)
        }
    }
}

/// A static ability that grants an ability (rule 113.3). Other changes
/// form one static ability; the grant forms another, whose companion is
/// the granted ability.
fn combine_grant(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: Affected,
    changes: &[Change],
) -> Lowered<NodeStatic> {
    let refuse = |lowering: &mut Lowering, slot: &'static str| {
        lowering.refuse(TYPE, ability, NodeCapability::Slot(slot))
    };
    // A permanent can give itself an ability (rule 113.3). A described
    // group gets it through its selector.
    let (selector, own) = match affected {
        Affected::Selector(selector) => (selector, false),
        Affected::Source => (Box::new(source_selector(Vec::new())), true),
        Affected::SourceSpell
        | Affected::PreviousAttack
        | Affected::FirstLandType
        | Affected::CreaturePowerBelowSource
        | Affected::LandwalkCreatures
        | Affected::CastSpell(_) => {
            let gap = "ability given to a spell or to a computed group";
            return Err(lowering.refuse(TYPE, ability, NodeCapability::Engine(gap)));
        }
    };
    let grants = changes.iter().filter_map(|change| match change {
        Change::Grant(granted) => Some(granted.as_ref().clone()),
        Change::ExemptProtection(..)
        | Change::ProtectionMulticolored
        | Change::Characteristic(_)
        | Change::Pump(..)
        | Change::CountPump(..)
        | Change::CountBase(_)
        | Change::ManaValueBase
        | Change::CounterBase(_)
        | Change::Keyword(..)
        | Change::RemoveKeyword(..)
        | Change::Rule(..)
        | Change::Subtypes(..)
        | Change::EntryColor
        | Change::SecondLandType
        | Change::EntryLandType
        | Change::Colors(_)
        | Change::Replace(_)
        | Change::Gain(_)
        | Change::Control(_)
        | Change::BlockedBy(_) => None,
    });
    // Layer 6 adds each granted ability, so their order among themselves
    // changes nothing (rule 613.1f).
    let mut preceding: Vec<attachment::GrantedAbility> =
        grants.flat_map(attachment::separate).gather();
    if preceding.len() > crate::compiler_ability_grant::MAXIMUM_GRANTS {
        let gap = "more granted abilities than one ability holds";
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Engine(gap)));
    }
    let Some(granted) = preceding.pop() else {
        return Err(refuse(lowering, "several granted abilities"));
    };
    // Spell selectors have a grant-only catalog contract. The recipient
    // owner has checked the casting election or controlled-spell domain.
    if matches!(
        selector.object_relation,
        StaticObjectRelation::SpellsCastBySourceController(_)
    ) && (changes.len() != 1
        || !granted.keyword
        || !matches!(&granted.ability, super::NodeAbility::Group(group)
                if matches!(group.keyword, "Rebound" | "Conspire" | "Split second")
                    && group.parts.len() == 1))
    {
        return Err(refuse(lowering, "spell grant companion"));
    }
    let mut rest: Vec<Change> = changes
        .iter()
        .filter(|change| !matches!(change, Change::Grant(..)))
        .cloned()
        .collect();
    // A permanent that gains flanking also has flanking for the abilities
    // that test it (rule 702.25a).
    if std::iter::once(&granted)
        .chain(preceding.iter())
        .any(keyword::is_flanking)
        && !rest
            .iter()
            .any(|change| matches!(change, Change::Keyword(GrantedKeyword::Flanking)))
    {
        rest.push(Change::Keyword(GrantedKeyword::Flanking));
    }
    let mut node = if rest.is_empty() {
        NodeStatic {
            contribution: None,
            effects: Vec::new(),
            program: Emitter::default().finish(ProgramKind::ContinuousContribution),
            zones: None,
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }
    } else {
        let affected = if own {
            Affected::Source
        } else {
            Affected::Selector(selector.clone())
        };
        combine(lowering, ability, affected, &rest)?
    };
    // A static ability without a contribution or an effect compiles to its
    // grant alone, so a rule kept only in its program would be lost.
    if !rest.is_empty() && node.contribution.is_none() && node.effects.is_empty() {
        return Err(refuse(lowering, "rule beside grant"));
    }
    // A permanent reads its triggered and activated abilities from its
    // current abilities, whatever selector gave them to it. The engine
    // gives a card in a graveyard only an ability that it activates there
    // (rule 113.6). The spell recipients are checked above.
    if selector.object_relation == StaticObjectRelation::CardsInSourceControllerGraveyard {
        let in_graveyard = |grant: &attachment::GrantedAbility| {
            let primary = attachment::printed_part(&grant.ability).unwrap_or(&grant.ability);
            super::casting_grant::is_casting(primary)
                || matches!(primary, super::NodeAbility::Activated(activation)
                    if activation.activation.zones.as_deref()
                        == Some(&[crate::AbilityZone::Graveyard]))
        };
        if !std::iter::once(&granted)
            .chain(&preceding)
            .all(in_graveyard)
        {
            return Err(refuse(lowering, "graveyard ability grant"));
        }
    }
    // The same holds for the cards of a zone domain.
    if let Some(domain) = selector.object_relation.zone_domain()
        && (!rest.is_empty()
            || !preceding.is_empty()
            || !zone_set::takes_grant(domain, &granted.ability))
    {
        return Err(refuse(
            lowering,
            "ability grant to cards outside the battlefield",
        ));
    }
    // The two contributions of one ability have no order between them, so a
    // group cannot lose its abilities and gain one.
    if !selector.attached_to_source()
        && rest
            .iter()
            .any(|change| matches!(change, Change::Replace(Replacement::Abilities)))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("group that loses its abilities and gains one"),
        ));
    }
    let mut selector = *selector;
    // Untyped "other" selectors are reserved for selected keywords.
    // An ordinary grant must explicitly identify its permanent recipients.
    if selector.permanent_types.is_empty()
        && selector.subtypes.is_empty()
        && matches!(
            selector.object_relation,
            StaticObjectRelation::OtherThanSource | StaticObjectRelation::Any
        )
    {
        selector.permanent_types = PermanentType::ALL
            .into_iter()
            .filter(|ty| !selector.excluded_permanent_types.contains(ty))
            .gather();
        if selector.permanent_types.is_empty() {
            return Err(refuse(lowering, "empty grant recipient set"));
        }
    }
    node.grant = Some(Box::new(attachment::StaticGrant {
        selector,
        preceding,
        granted,
        condition: None,
    }));
    Ok(node)
}

/// The selector of every creature, of those a player controls or of those
/// anyone controls.
fn bare_creatures(controller: StaticControllerScope) -> StaticPermanentSelector {
    selector(
        vec![PermanentType::Creature],
        Atoms {
            controller: Some(controller),
            relation: Some(StaticObjectRelation::Any),
            ..Atoms::default()
        },
    )
}

/// A level range gates these source contributions in the catalog.
pub(super) fn level_contribution(
    stats: Option<(i32, i32)>,
    keywords: Vec<GrantedKeyword>,
) -> NodeStatic {
    let mut emitter = Emitter::default();
    if let Some((power, toughness)) = stats {
        let inputs = vec![
            emitter.constant(i64::from(power)),
            emitter.constant(i64::from(toughness)),
        ];
        emitter.push(Operation::EmitContribution {
            kind: ContributionKind::SetBasePowerToughness,
            inputs,
        });
    }
    for keyword in &keywords {
        let tag = emitter.constant(keyword.runtime_tag());
        emitter.push(Operation::EmitContribution {
            kind: ContributionKind::GrantKeyword,
            inputs: vec![tag],
        });
    }
    source_contribution(
        emitter.finish(ProgramKind::ContinuousContribution),
        keywords,
        stats.is_none(),
    )
}

/// A permanent contributes to its own characteristics only.
pub(super) fn source_contribution(
    program: Program,
    keywords: Vec<GrantedKeyword>,
    keyword_only: bool,
) -> NodeStatic {
    selected_contribution(source_selector(Vec::new()), program, keywords, keyword_only)
}

pub(super) fn selected_contribution(
    selector: StaticPermanentSelector,
    program: Program,
    keywords: Vec<GrantedKeyword>,
    keyword_only: bool,
) -> NodeStatic {
    NodeStatic {
        contribution: Some(NodeStaticContribution {
            value: None,
            material: None,
            selector,
            condition: None,
            keywords,
            keyword_only,
        }),
        effects: Vec::new(),
        program,
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }
}

#[cfg(test)]
#[path = "static_subtype_union_tests.rs"]
mod subtype_union_tests;

#[cfg(test)]
#[path = "static_ability_tests.rs"]
mod static_ability_tests;

/// A contribution of the source to itself while it has the keyword.
pub(super) fn source_contribution_with_keyword(
    keyword: GrantedKeyword,
    program: Program,
) -> NodeStatic {
    let selector = selector(
        Vec::new(),
        Atoms {
            relation: Some(StaticObjectRelation::Source),
            object_filter: Some(StaticObjectFilter::HasKeyword(keyword)),
            ..Atoms::default()
        },
    );
    selected_contribution(selector, program, Vec::new(), false)
}

pub(super) fn source_selector(types: Vec<PermanentType>) -> StaticPermanentSelector {
    selector(
        types,
        Atoms {
            relation: Some(StaticObjectRelation::Source),
            ..Atoms::default()
        },
    )
}
