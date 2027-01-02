//! Owner of `ir::Keyword`: a keyword that a face prints, that an effect
//! grants, that a token has or that a filter tests.

use crate::gather::Gather as _;
use std::collections::BTreeSet;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};
use vizier_content_magic::{GrantedKeyword, HexproofFromQuality, ManaColor};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, CaptureKind, CaptureSpec, ContributionKind, IR_VERSION,
    Operation, Program, ProgramKind, Register, RestrictionKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::filter as filters;
use super::frame::{NodeAbility, NodeBody, NodeTriggered};
use super::group::{GroupKind, NodeGroup, NodePart, PartRole};
use super::static_ability::NodeStatic;
use super::trigger::NodeTrigger;
use super::{activation, vocabulary};
use crate::{
    AbilityZone, EffectSpec, ManaCostExpr, ResolutionPaymentCostSpec, ResolutionPaymentOutcome,
    ResolutionPaymentRepetition, ResolutionPaymentSpec, SourceTapCondition, StaticRuleEffect,
    TargetSpecPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject,
    ZoneChangeReasonFilter,
};

#[path = "keyword/granted.rs"]
mod ability_grant;

pub(super) use ability_grant::{color_mask, color_protection, companion, has_marker, is_flanking};

const TYPE: &str = "Keyword";

/// A keyword that a face prints. The face's keyword list holds it, and the
/// engine applies its rules from the keyword (rule 702.1). It compiles to
/// no ability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeKeyword {
    /// The keyword's Oracle name, as the face's keyword list spells it.
    pub name: &'static str,
}

/// Lower a keyword that a face prints.
pub(super) fn declared(lowering: &mut Lowering, keyword: &ir::Keyword) -> Lowered<NodeAbility> {
    let abilities = |name, abilities| {
        Ok(NodeAbility::Group(Box::new(NodeGroup {
            kind: GroupKind::Keyword,
            keyword: name,
            listed: true,
            declaration: None,
            parts: abilities,
            catalog: None,
        })))
    };
    match keyword {
        ir::Keyword::WithReminder { keyword, .. } => {
            lowering.field("keyword", |lowering| declared(lowering, keyword))
        }
        ir::Keyword::Protection(quality) => {
            let statics =
                lowering.field("Protection", |lowering| protection(lowering, quality, None))?;
            abilities("Protection", statics)
        }
        // A color or "monocolored" has its own keyword below. Each other
        // quality is a targeting rule with the quality as its predicate.
        ir::Keyword::HexproofFrom(quality) if !has_keyword_quality(quality) => {
            let part = lowering.field("HexproofFrom", |lowering| {
                described_hexproof(lowering, quality)
            })?;
            abilities(
                GrantedKeyword::HexproofFromDescribed.oracle_name(),
                vec![part],
            )
        }
        ir::Keyword::Ward(cost) => {
            let payment = lowering.field("Ward", |lowering| ward_cost(lowering, cost))?;
            abilities("Ward", vec![ward(payment)])
        }
        ir::Keyword::Prowess => abilities("Prowess", vec![prowess()]),
        ir::Keyword::Flanking => abilities("Flanking", vec![flanking()]),
        ir::Keyword::Changeling => Ok(NodeAbility::Keyword(NodeKeyword { name: "Changeling" })),
        ir::Keyword::Devoid => Err(lowering.refuse(TYPE, keyword, NodeCapability::Lowering)),
        ir::Keyword::Landwalk(filter)
            if landwalk(filter).is_none()
                && !matches!(filter.as_ref(), ir::ObjectFilter::Subtype(SubType::Plains)) =>
        {
            let (kind, subtype) = super::filter::landwalk_restriction(filter).ok_or_else(|| {
                lowering.field("Landwalk", |lowering| {
                    lowering.refuse(
                        "ObjectFilter",
                        filter,
                        NodeCapability::Engine("no landwalk restriction for this quality"),
                    )
                })
            })?;
            let name = if kind == RestrictionKind::LegendaryLandwalk {
                Some("Legendary landwalk")
            } else if kind == RestrictionKind::SnowLandwalk {
                Some("Snow landwalk")
            } else if kind == RestrictionKind::NonbasicLandwalk {
                Some("Nonbasic landwalk")
            } else if kind == RestrictionKind::SnowLandwalkSubtype {
                [
                    ("Plains", "Snow plainswalk"),
                    ("Island", "Snow islandwalk"),
                    ("Swamp", "Snow swampwalk"),
                    ("Mountain", "Snow mountainwalk"),
                    ("Forest", "Snow forestwalk"),
                ]
                .into_iter()
                .find_map(|(land, name)| (subtype == Some(land)).then_some(name))
            } else if kind == RestrictionKind::LandwalkSubtype {
                [
                    ("Cave", "Cavewalk"),
                    ("Desert", "Desertwalk"),
                    ("Gate", "Gatewalk"),
                    ("Lair", "Lairwalk"),
                    ("Locus", "Locuswalk"),
                    ("Mine", "Minewalk"),
                    ("Planet", "Planetwalk"),
                    ("Power-Plant", "Power-Plantwalk"),
                    ("Sphere", "Spherewalk"),
                    ("Tower", "Towerwalk"),
                    ("Town", "Townwalk"),
                    ("Urza's", "Urza's walk"),
                ]
                .into_iter()
                .find_map(|(land, name)| (subtype == Some(land)).then_some(name))
            } else {
                None
            }
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectFilter",
                    filter,
                    NodeCapability::Engine("no landwalk keyword name for this quality"),
                )
            })?;
            let mut emitter = Emitter::default();
            let inputs = if let Some(subtype) = subtype {
                let value = emitter.register(ValueType::Subtype);
                emitter.push(Operation::ConstSubtype {
                    out: value,
                    value: subtype.to_owned(),
                });
                vec![value]
            } else {
                Vec::new()
            };
            if let Some(capability) = kind.required_capability() {
                emitter.require(capability);
            }
            emitter.push(Operation::EmitRestriction { kind, inputs });
            let (syntax, mechanic) = if kind == RestrictionKind::SnowLandwalkSubtype {
                (
                    "keyword.snow_landwalk_subtype",
                    "combat.snow_landwalk_subtype",
                )
            } else if kind == RestrictionKind::LandwalkSubtype {
                ("keyword.landwalk_subtype", "combat.landwalk_subtype")
            } else {
                (
                    "keyword.landwalk_land_quality",
                    "combat.landwalk_land_quality",
                )
            };
            let part = NodePart::new(
                NodeAbility::Static(NodeStatic {
                    contribution: None,
                    effects: Vec::new(),
                    program: emitter.finish(ProgramKind::ContinuousContribution),
                    zones: None,
                    grant: None,
                    additional_costs: Vec::new(),
                    event_body: None,
                }),
                syntax,
                mechanic,
            );
            abilities(name, vec![part])
        }
        ir::Keyword::Flash
        | ir::Keyword::HexproofFrom(..)
        | ir::Keyword::Landwalk(..)
        | ir::Keyword::Flying
        | ir::Keyword::Trample
        | ir::Keyword::Lifelink
        | ir::Keyword::Deathtouch
        | ir::Keyword::Vigilance
        | ir::Keyword::Haste
        | ir::Keyword::Reach
        | ir::Keyword::FirstStrike
        | ir::Keyword::DoubleStrike
        | ir::Keyword::Indestructible
        | ir::Keyword::Hexproof
        | ir::Keyword::Shroud
        | ir::Keyword::Menace
        | ir::Keyword::Defender
        | ir::Keyword::Fear
        | ir::Keyword::Intimidate
        | ir::Keyword::Infect
        | ir::Keyword::Wither
        | ir::Keyword::Horsemanship
        | ir::Keyword::Shadow
        | ir::Keyword::Skulk => plain(lowering, keyword).map(NodeAbility::Keyword),
    }
}

/// The printed keyword is the catalog's all-zone representation. Require
/// its defining characteristic as well as its label (rules 702.73, 702.114).
pub(crate) fn characteristic(ability: &ir::Ability) -> Option<NodeKeyword> {
    let ir::Ability::Static {
        kind:
            ir::StaticKind::CharacteristicDefining {
                keyword: Some(keyword),
                contributes_to_color_identity: true,
            },
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        changes,
    } = ability
    else {
        return None;
    };
    let mut current = keyword;
    while let ir::Keyword::WithReminder { keyword, .. } = current {
        current = keyword.as_ref();
    }
    if matches!(current, ir::Keyword::Changeling)
        && matches!(changes.as_slice(), [ir::Change::AllCreatureTypes])
    {
        return Some(NodeKeyword { name: "Changeling" });
    }
    if matches!(current, ir::Keyword::Devoid)
        && matches!(changes.as_slice(), [ir::Change::Colors { mode: ir::ChangeMode::Set, colors }] if colors.is_empty())
    {
        return Some(NodeKeyword { name: "Devoid" });
    }
    None
}

/// A keyword the engine applies from the face's keyword list, which
/// compiles to no ability.
fn plain(lowering: &mut Lowering, keyword: &ir::Keyword) -> Lowered<NodeKeyword> {
    let name = match keyword {
        ir::Keyword::Landwalk(filter)
            if matches!(filter.as_ref(), ir::ObjectFilter::Subtype(SubType::Plains)) =>
        {
            "Plainswalk"
        }
        ir::Keyword::WithReminder { .. }
        | ir::Keyword::Devoid
        | ir::Keyword::Changeling
        | ir::Keyword::Protection(..)
        | ir::Keyword::Ward(..)
        | ir::Keyword::Prowess
        | ir::Keyword::Flanking => {
            return Err(lowering.refuse(
                TYPE,
                keyword,
                NodeCapability::Slot("keyword with no granted marker"),
            ));
        }
        // Keep the quality in the printed name for face metadata.
        ir::Keyword::Flash
        | ir::Keyword::HexproofFrom(..)
        | ir::Keyword::Landwalk(..)
        | ir::Keyword::Flying
        | ir::Keyword::Trample
        | ir::Keyword::Lifelink
        | ir::Keyword::Deathtouch
        | ir::Keyword::Vigilance
        | ir::Keyword::Haste
        | ir::Keyword::Reach
        | ir::Keyword::FirstStrike
        | ir::Keyword::DoubleStrike
        | ir::Keyword::Indestructible
        | ir::Keyword::Hexproof
        | ir::Keyword::Shroud
        | ir::Keyword::Menace
        | ir::Keyword::Defender
        | ir::Keyword::Fear
        | ir::Keyword::Intimidate
        | ir::Keyword::Infect
        | ir::Keyword::Wither
        | ir::Keyword::Horsemanship
        | ir::Keyword::Shadow
        | ir::Keyword::Skulk => granted(lowering, keyword)?.oracle_name(),
    };
    Ok(NodeKeyword { name })
}

/// The protection quality reads the source's recorded color.
pub(super) fn source_chosen_color(quality: &ir::Protection) -> bool {
    matches!(
        quality,
        ir::Protection::Objects {
            kind: ir::ObjectKind::Any,
            filter: ir::ObjectFilter::Chosen(ir::ValueKind::Color),
        }
    )
}

/// A protection keyword whose quality is not a set of colors and is not the
/// color an ability records. A grant of it gives its contribution; a grant
/// of colors is stated as those colors.
pub(super) fn granted_quality(keyword: &ir::Keyword) -> Option<&ir::Protection> {
    if let ir::Keyword::WithReminder { keyword, .. } = keyword {
        granted_quality(keyword)
    } else if let ir::Keyword::Protection(quality) = keyword
        && color_protection(keyword).is_none()
        && !source_chosen_color(quality)
    {
        Some(quality)
    } else {
        None
    }
}

/// The quality of protection from the color that the source records.
pub(super) fn chosen_color_quality(keyword: &ir::Keyword) -> Option<&ir::Protection> {
    if let ir::Keyword::WithReminder { keyword, .. } = keyword {
        chosen_color_quality(keyword)
    } else if let ir::Keyword::Protection(quality) = keyword
        && source_chosen_color(quality)
    {
        Some(quality)
    } else {
        None
    }
}

/// Protection from a quality (rule 702.16a): a static ability for each
/// quality (rule 702.16g), each with one contribution. A color and the
/// printed multicolored keyword have their own contributions, and the
/// printed artifacts and instants give a restriction. Each other quality is
/// one contribution over the shared object predicate.
pub(super) fn protection(
    lowering: &mut Lowering,
    quality: &ir::Protection,
    recipient: Option<&crate::StaticPermanentSelector>,
) -> Lowered<Vec<NodePart>> {
    match quality {
        ir::Protection::Objects {
            kind: ir::ObjectKind::Any,
            filter,
        } => {
            if recipient.is_none() && multicolored_protection(quality) {
                return Ok(vec![printed_multicolored()]);
            }
            let single = lowering.field("filter", |lowering| {
                protection_from(lowering, filter, recipient)
            })?;
            Ok(vec![single])
        }
        ir::Protection::Each(qualities) => {
            if qualities.is_empty() {
                return Err(lowering.refuse(
                    "Protection",
                    quality,
                    NodeCapability::Engine("protection from an empty list of qualities"),
                ));
            }
            let lowered = lowering.each("Each", qualities, |lowering, quality| {
                protection(lowering, quality, recipient)
            })?;
            Ok(lowered.into_iter().flatten().gather())
        }
        ir::Protection::Objects {
            kind: ir::ObjectKind::Permanent,
            filter,
        } => {
            let single = lowering.field("filter", |lowering| {
                object_protection(lowering, filter, Sources::Permanents)
            })?;
            Ok(vec![quality_part(recipient, single)])
        }
        ir::Protection::Objects {
            kind: ir::ObjectKind::Spell,
            filter,
        } => {
            let single = lowering.field("filter", |lowering| {
                object_protection(lowering, filter, Sources::Spells)
            })?;
            Ok(vec![quality_part(recipient, single)])
        }
        ir::Protection::Objects { .. } => Err(lowering.refuse(
            "Protection",
            quality,
            NodeCapability::Engine("protection from one kind of source object"),
        )),
        ir::Protection::Players(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)) => {
            Ok(vec![quality_part(recipient, opponent_protection())])
        }
        ir::Protection::Players(ir::PlayerSet::One(ir::PlayerRef::Chosen)) => {
            let program = chosen_player_protection(lowering)?;
            Ok(vec![quality_part(recipient, program)])
        }
        ir::Protection::Players(..) => Err(lowering.refuse(
            "Protection",
            quality,
            NodeCapability::Engine("protection from a player"),
        )),
        ir::Protection::EachNotedCreatureType => Err(lowering.refuse(
            "Protection",
            quality,
            NodeCapability::Engine("protection from each noted creature type"),
        )),
        ir::Protection::EachWinningColor => Err(lowering.refuse(
            "Protection",
            quality,
            NodeCapability::Engine("protection from each color that won a vote"),
        )),
    }
}

fn protection_from(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    recipient: Option<&crate::StaticPermanentSelector>,
) -> Lowered<NodePart> {
    if let ir::ObjectFilter::Color(color) = filter
        && let Some(color) = vocabulary::color(lowering, color)?
    {
        return Ok(fixed_color_protection(color, recipient));
    }
    if matches!(filter, ir::ObjectFilter::Chosen(ir::ValueKind::Color)) {
        return chosen_color_protection(lowering, filter, recipient);
    }
    if let Some(among_controlled) = shared_colors(filter, recipient.is_some()) {
        return Ok(shared_color_protection(among_controlled, recipient));
    }
    let artifacts = matches!(filter, ir::ObjectFilter::CardType(CardType::Artifact));
    let instants = matches!(filter, ir::ObjectFilter::CardType(CardType::Instant));
    if recipient.is_none() && (artifacts || instants) {
        return Ok(printed_type_restriction(artifacts));
    }
    // "Everything" tests nothing: every source has the quality (702.16j).
    let program = if matches!(filter, ir::ObjectFilter::Any) {
        let mut emitter = Emitter::default();
        emitter.push(Operation::EmitProtection {
            quality: vizier_rules::ObjectPredicate::All(Vec::new()),
            inputs: Vec::new(),
        });
        emitter.finish(ProgramKind::ContinuousContribution)
    } else {
        object_protection(lowering, filter, Sources::Any)?
    };
    Ok(quality_part(recipient, program))
}

fn quality_part(recipient: Option<&crate::StaticPermanentSelector>, program: Program) -> NodePart {
    match recipient {
        Some(selector) => granted_protection(selector, program),
        None => printed_protection(
            program,
            Vec::new(),
            "keyword.protection_from_quality",
            "protection.from_quality",
        ),
    }
}

/// The kind of source that a quality names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Sources {
    Any,
    Permanents,
    Spells,
}

/// The contribution of a quality the fixed forms cannot state: protection
/// from each source that satisfies the shared object predicate. The quality
/// reads the source's characteristics, so an atom that reads a controller,
/// an ability or a battlefield state refuses.
pub(super) fn object_protection(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    sources: Sources,
) -> Lowered<Program> {
    let mut scope = Scope::default();
    scope.bindings.source = super::bindings::SourceBinding::Available;
    let reads = filters::Reads {
        source: true,
        card_subtypes: true,
        ..filters::Reads::default()
    };
    let lowered = filters::lower_reading(lowering, &mut scope, reads, filter)?;
    let admitted = lowered.inputs.iter().all(|input| {
        matches!(
            input,
            filters::Input::Subtype(_) | filters::Input::Source | filters::Input::Controller
        )
    });
    let has_source = lowered
        .inputs
        .iter()
        .any(|input| matches!(input, filters::Input::Source));
    // The program has one parameter: the source, or "you", who is the
    // controller of the object with the protection (rule 109.5).
    let reads_you = lowered
        .inputs
        .iter()
        .any(|input| matches!(input, filters::Input::Controller));
    let Some(quality) = lowered.predicate.filter(|quality| {
        admitted
            && !(has_source && reads_you)
            // "Permanents with ..." must leave out each spell and card that
            // a characteristic would describe.
            && (sources != Sources::Permanents
                || reads_you
                || held_by_permanents_alone(quality))
            && if has_source {
                vizier_content_magic::protection_quality_is_supported_with_source(quality)
            } else {
                vizier_content_magic::protection_quality_is_supported(quality)
            }
    }) else {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine(
                "a protection quality reads only the characteristics of its source",
            ),
        ));
    };
    let inputs = filters::registers(lowering, &mut scope, lowered.inputs)?;
    let quality = if sources == Sources::Spells {
        vizier_rules::ObjectPredicate::All(vec![
            vizier_rules::ObjectPredicate::OnStack(vizier_rules::StackFact::Spell),
            quality,
        ])
    } else if sources == Sources::Permanents && reads_you && !held_by_permanents_alone(&quality) {
        // "Creatures your opponents control" are permanents, not cards or
        // spells that have an owner (rule 109.2).
        vizier_rules::ObjectPredicate::All(vec![
            vizier_rules::ObjectPredicate::State(vizier_rules::ObjectStateFact::OnBattlefield),
            quality,
        ])
    } else {
        quality
    };
    scope
        .emitter
        .push(Operation::EmitProtection { quality, inputs });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// Protection from the player chosen for the object that has the ability
/// (rules 702.16k and 607.2d).
fn chosen_player_protection(lowering: &mut Lowering) -> Lowered<Program> {
    let mut scope = Scope::default();
    scope.bindings.source = super::bindings::SourceBinding::Available;
    let chosen = super::players::lower_player(lowering, &mut scope, &ir::PlayerRef::Chosen)?;
    scope.emitter.push(Operation::EmitProtection {
        quality: vizier_rules::ObjectPredicate::ControlledBy(0),
        inputs: vec![chosen],
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// Protection from each opponent (rules 702.16i and 702.16k): the sources
/// that a player controls, or owns where no player controls them. "Your" is
/// the controller of the object that has the ability (rule 109.5).
fn opponent_protection() -> Program {
    let mut scope = Scope::default();
    let controller = scope.controller();
    scope.emitter.push(Operation::EmitProtection {
        quality: vizier_rules::ObjectPredicate::ControlledByOpponentOf(0),
        inputs: vec![controller],
    });
    scope.emitter.finish(ProgramKind::ContinuousContribution)
}

/// Whether only a permanent can satisfy the quality: it has the Ring-bearer
/// designation (rule 701.54a) or counters of one kind.
fn held_by_permanents_alone(quality: &vizier_rules::ObjectPredicate) -> bool {
    matches!(
        quality,
        vizier_rules::ObjectPredicate::State(vizier_rules::ObjectStateFact::RingBearer)
    ) || matches!(
        quality,
        vizier_rules::ObjectPredicate::CounterCount {
            kind: Some(_),
            comparison,
            value,
        } if !comparison.holds(0, *value)
    )
}

fn granted_protection(selector: &crate::StaticPermanentSelector, program: Program) -> NodePart {
    let node =
        super::static_ability::selected_contribution(selector.clone(), program, Vec::new(), false);
    super::group::part(NodeAbility::Static(node), PartRole::Printed)
}

/// A static ability of the permanent that has the keyword.
fn printed_protection(
    program: Program,
    effects: Vec<EffectSpec>,
    syntax_form: &'static str,
    mechanic_id: &'static str,
) -> NodePart {
    NodePart {
        role: PartRole::Printed,
        effects: Vec::new(),
        duration: None,
        preparation: None,
        condition: None,
        ability: NodeAbility::Static(NodeStatic {
            contribution: None,
            effects,
            program,
            zones: None,
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }),
        syntax_form: Some(syntax_form),
        mechanic_id: Some(mechanic_id),
        depth: 0,
    }
}

pub(super) fn fixed_color_protection(
    color: ManaColor,
    recipient: Option<&crate::StaticPermanentSelector>,
) -> NodePart {
    let mut emitter = Emitter::default();
    let color_register = emitter.constant(color as i64);
    let exemption = emitter.register(ValueType::Bool);
    emitter.push(Operation::ConstBool {
        out: exemption,
        value: false,
    });
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::ProtectionFromColor,
        inputs: vec![color_register, exemption],
    });
    let program = emitter.finish(ProgramKind::ContinuousContribution);
    if let Some(selector) = recipient {
        return granted_protection(selector, program);
    }
    printed_protection(
        program,
        vec![EffectSpec::StaticProtectionFromColor(
            vizier_content_magic::PermanentSetColor::Constant(color),
        )],
        "keyword.protection_from_color",
        "protection.from_color",
    )
}

/// "Protection from each of its colors", or from "each color among
/// permanents you control", which each read finds anew. `granted` says that
/// a static ability gives the protection to other objects, for which "it" is
/// the recipient. The result says whether the permanents are read.
fn shared_colors(filter: &ir::ObjectFilter, granted: bool) -> Option<bool> {
    if let ir::ObjectFilter::SharesColorWith(object) = filter {
        let own = if granted {
            matches!(object, ir::ObjectRef::Affected)
        } else {
            matches!(object, ir::ObjectRef::Affected | ir::ObjectRef::Source)
        };
        return own.then_some(false);
    }
    let ir::ObjectFilter::SharesColorWithAny(set) = filter else {
        return None;
    };
    matches!(
        set.as_ref(),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                ir::PlayerRef::AbilityController
            )),
        }
    )
    .then_some(true)
}

fn shared_color_protection(
    among_controlled: bool,
    recipient: Option<&crate::StaticPermanentSelector>,
) -> NodePart {
    let mut emitter = Emitter::default();
    let among = emitter.register(ValueType::Bool);
    emitter.push(Operation::ConstBool {
        out: among,
        value: among_controlled,
    });
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::ProtectionFromSharedColors,
        inputs: vec![among],
    });
    let program = emitter.finish(ProgramKind::ContinuousContribution);
    match recipient {
        Some(selector) => granted_protection(selector, program),
        None => printed_protection(
            program,
            Vec::new(),
            "keyword.protection_from_shared_colors",
            "protection.from_shared_colors",
        ),
    }
}

/// The object whose colors a protection that a resolution gives names.
pub(super) fn colors_of_object(keyword: &ir::Keyword) -> Option<&ir::ObjectRef> {
    if let ir::Keyword::WithReminder { keyword, .. } = keyword {
        return colors_of_object(keyword);
    }
    let ir::Keyword::Protection(quality) = keyword else {
        return None;
    };
    let ir::Protection::Objects {
        kind: ir::ObjectKind::Any,
        filter: ir::ObjectFilter::SharesColorWith(object),
    } = quality.as_ref()
    else {
        return None;
    };
    (!matches!(object, ir::ObjectRef::Affected | ir::ObjectRef::Candidate)).then_some(object)
}

fn printed_multicolored() -> NodePart {
    let program = crate::compiler_static_selected::static_selected_permanent_effects_program(&[
        crate::StaticPermanentEffect::ProtectionFromMulticolored {
            source_attachment_exempt: false,
        },
    ]);
    printed_protection(
        program,
        Vec::new(),
        "keyword.protection_from_multicolored",
        "protection.from_multicolored",
    )
}

/// Protection from the color chosen as the source entered. The contribution
/// reads that choice of its own source (rule 702.16a).
fn chosen_color_protection(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    recipient: Option<&crate::StaticPermanentSelector>,
) -> Lowered<NodePart> {
    let chosen = vizier_content_magic::PermanentSetColor::SourceChosenColor { slot: 0 };
    let program = (lowering.single_entry_value() == Some(crate::EntryValueKind::Color))
        .then(|| crate::compiler_static::protection_from_color(chosen, false))
        .flatten();
    let Some(program) = program else {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("a chosen color that no entry choice of this face records"),
        ));
    };
    Ok(match recipient {
        Some(selector) => granted_protection(selector, program),
        None => printed_protection(
            program,
            vec![EffectSpec::StaticProtectionFromColor(chosen)],
            "keyword.protection_from_color",
            "protection.from_color",
        ),
    })
}

/// The printed restriction for artifacts, or for instants.
fn printed_type_restriction(artifacts: bool) -> NodePart {
    let (effect, restriction, (syntax_form, mechanic_id)) = if artifacts {
        (
            StaticRuleEffect::ProtectionFromArtifacts,
            RestrictionKind::ProtectionFromArtifacts,
            (
                "keyword.protection_from_artifacts",
                "protection.from_artifacts",
            ),
        )
    } else {
        (
            StaticRuleEffect::ProtectionFromInstants,
            RestrictionKind::ProtectionFromInstants,
            (
                "keyword.protection_from_instants",
                "protection.from_instants",
            ),
        )
    };
    let mut emitter = Emitter::default();
    if let Some(capability) = restriction.required_capability() {
        emitter.require(capability);
    }
    emitter.push(Operation::EmitRestriction {
        kind: restriction,
        inputs: Vec::new(),
    });
    printed_protection(
        emitter.finish(ProgramKind::ContinuousContribution),
        vec![EffectSpec::StaticEffectDiscardMayTopdeck(effect)],
        syntax_form,
        mechanic_id,
    )
}

/// The cost a ward trigger asks of the targeting player (702.21a). One
/// mana cost, life amount, evidence or discarded card has its own payment;
/// every other cost is a list of mana and cost parts that the player pays as
/// one.
fn ward_cost(lowering: &mut Lowering, cost: &ir::Cost) -> Lowered<ResolutionPaymentCostSpec> {
    let refuse =
        |lowering: &mut Lowering| lowering.refuse("Cost", cost, NodeCapability::Slot("ward cost"));
    let positive = |amount: i64| u16::try_from(amount).ok().filter(|amount| *amount > 0);
    match cost.parts.as_slice() {
        [ir::CostPart::Life(ir::Expr::Constant(amount))] => positive(*amount)
            .map(|amount| ResolutionPaymentCostSpec::Life { amount })
            .ok_or_else(|| refuse(lowering)),
        [
            ir::CostPart::Discard {
                count: ir::Expr::Constant(1),
                filter: ir::ObjectFilter::Any,
                random: false,
            },
        ] => Ok(ResolutionPaymentCostSpec::DiscardCards { count: 1 }),
        [
            ir::CostPart::Keyword {
                action: ir::CostKeyword::CollectEvidence,
                amount: Some(ir::Expr::Constant(amount)),
            },
        ] => positive(*amount)
            .map(
                |minimum_mana_value| ResolutionPaymentCostSpec::CollectEvidence {
                    exile_event_card: false,
                    minimum_mana_value,
                    reflexive: None,
                },
            )
            .ok_or_else(|| refuse(lowering)),
        [ir::CostPart::Mana(symbols)] => {
            let symbols = ward_mana(lowering, symbols)?;
            if symbols.is_empty() {
                return Err(refuse(lowering));
            }
            Ok(ResolutionPaymentCostSpec::Fixed(ManaCostExpr { symbols }))
        }
        // "Ward—Pay life equal to this creature's power."
        [
            ir::CostPart::Life(ir::Expr::ObjectProperty {
                information: ir::Information::CurrentOrLastKnown,
                object: ir::ObjectRef::AbilityHolder,
                property: ir::Property::Power,
            }),
        ] => Ok(ResolutionPaymentCostSpec::SourcePowerLife),
        parts => ward_cost_list(lowering, cost, parts),
    }
}

fn ward_mana(
    lowering: &mut Lowering,
    symbols: &[ir::ManaSymbol],
) -> Lowered<Vec<crate::ManaSymbol>> {
    let symbols = lowering.field("Mana", |lowering| {
        lowering.each("Mana", symbols, activation::lower_symbol)
    })?;
    Ok(symbols.into_iter().flatten().gather())
}

/// Each part lowers by itself, with the readers that spell costs use.
fn ward_cost_list(
    lowering: &mut Lowering,
    cost: &ir::Cost,
    parts: &[ir::CostPart],
) -> Lowered<ResolutionPaymentCostSpec> {
    let mut mana = Vec::new();
    let mut costs = Vec::new();
    for part in parts {
        if let ir::CostPart::Mana(symbols) = part {
            mana.extend(ward_mana(lowering, symbols)?);
        } else if let ir::CostPart::Discard {
            count,
            filter,
            random: true,
        } = part
        {
            costs.push(super::cost::lower_discard(
                lowering, part, count, filter, true,
            )?);
        } else if let ir::CostPart::Keyword {
            action: ir::CostKeyword::Blight,
            amount: Some(ir::Expr::Constant(amount)),
        } = part
        {
            let Some(amount) = u16::try_from(*amount).ok().filter(|amount| *amount > 0) else {
                return Err(missing(lowering, cost, "a blight of no counters as a cost"));
            };
            costs.push(crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::Blight(amount),
            ));
        } else if let ir::CostPart::PutCounters(placements) = part
            && placements
                .iter()
                .any(|placement| matches!(placement.recipients, ir::Recipients::Players(_)))
        {
            // A player pays counters that the player has; no cost part gives
            // the payer counters.
            return Err(missing(
                lowering,
                cost,
                "a cost part that gives the payer counters",
            ));
        } else if let ir::CostPart::Life(ir::Expr::Constant(_)) = part {
            costs.extend(ward_component(lowering, cost, part)?);
        } else if let ir::CostPart::Life(_) = part {
            return Err(missing(
                lowering,
                cost,
                "a cost amount that reads the source's power",
            ));
        } else if let ir::CostPart::Choice(..) = part {
            return Err(missing(
                lowering,
                cost,
                "a choice between cost parts in one payment",
            ));
        } else if let ir::CostPart::ManaWithX { .. } = part {
            return Err(missing(
                lowering,
                cost,
                "a resolution mana amount that counts the payer's counters",
            ));
        } else if let ir::CostPart::Waterbend(..) = part {
            return Err(missing(
                lowering,
                cost,
                "waterbend assistance in a resolution payment",
            ));
        } else {
            costs.extend(ward_component(lowering, cost, part)?);
        }
    }
    if !super::casting::components::payable_at_resolution(&costs) {
        return Err(lowering.refuse("Cost", cost, super::casting::components::UNPAYABLE_LIST));
    }
    Ok(ResolutionPaymentCostSpec::CostList {
        mana: (!mana.is_empty()).then_some(ManaCostExpr { symbols: mana }),
        parts: costs,
    })
}

fn ward_component(
    lowering: &mut Lowering,
    cost: &ir::Cost,
    part: &ir::CostPart,
) -> Lowered<Vec<crate::AdditionalCostSpec>> {
    super::casting::components::lower(lowering, part)?
        .ok_or_else(|| lowering.refuse("Cost", cost, super::cost_gaps::printed(part)))
}

fn missing(lowering: &mut Lowering, cost: &ir::Cost, gap: &'static str) -> super::context::Refused {
    lowering.refuse("Cost", cost, NodeCapability::Engine(gap))
}

/// A trigger on one event with no further condition.
fn trigger_spec(event: TriggerEventKind, subject: TriggerSubject) -> TriggerSpec {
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

fn triggered(trigger: TriggerSpec, reads_source: bool, body: NodeBody) -> NodeAbility {
    NodeAbility::Triggered(Box::new(NodeTriggered {
        condition: None,
        trigger: NodeTrigger {
            spec: trigger,
            alternatives: Vec::new(),
            captures: None,
            optional_resolution: false,
            reads_source,
            damage_subject: None,
            attacker_is_active: false,
        },
        body,
        zones: None::<Vec<AbilityZone>>,
    }))
}

fn body(program: Program, continuous: Vec<Program>) -> NodeBody {
    NodeBody {
        additional_costs: Vec::new(),
        continuous,
        ..NodeBody::from_program(program)
    }
}

/// Ward (rule 702.21a): whenever the source becomes the target of a spell
/// or ability an opponent controls, counter it unless that player pays the
/// cost. The payment is part of the trigger's resolution.
fn ward(cost: ResolutionPaymentCostSpec) -> NodePart {
    let mut spec = trigger_spec(TriggerEventKind::BecomesTarget, TriggerSubject::Source);
    spec.controller_scope = TriggerControllerScope::OpponentOfSourceController;
    spec.resolution_payment = Some(ResolutionPaymentSpec {
        cost,
        payer: TriggerPlayer::SubjectController,
        effect_on: ResolutionPaymentOutcome::Declined,
        repetition: ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    let mut scope = super::bindings::Scope::default();
    let stack_object = scope.emitter.parameter(ValueType::Object);
    let target = scope.emitter.register(ValueType::Target);
    scope.emitter.push(Operation::AsTarget {
        out: target,
        input: stack_object,
    });
    super::operation::apply(&mut scope, ActionKind::CounterStackObject, vec![target], 1);
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    NodePart {
        role: PartRole::Printed,
        effects: Vec::new(),
        duration: None,
        preparation: None,
        condition: None,
        ability: triggered(spec, false, body(program, Vec::new())),
        syntax_form: Some("keyword.ward"),
        mechanic_id: Some("ward.counter_unless_paid"),
        depth: 0,
    }
}

/// A costed ward grant gives the recipient the same trigger as a printed ward.
pub(super) fn granted_ward(
    lowering: &mut Lowering,
    keyword: &ir::Keyword,
) -> Option<Lowered<super::attachment::GrantedAbility>> {
    match keyword {
        ir::Keyword::WithReminder { keyword, .. } => granted_ward(lowering, keyword),
        ir::Keyword::Ward(cost) => {
            Some(
                ward_cost(lowering, cost).map(|cost| super::attachment::GrantedAbility {
                    ability: ward(cost).ability,
                    display: None,
                    keyword: true,
                    joined: false,
                }),
            )
        }
        ir::Keyword::Flash
        | ir::Keyword::HexproofFrom(..)
        | ir::Keyword::Landwalk(..)
        | ir::Keyword::Flying
        | ir::Keyword::Trample
        | ir::Keyword::Lifelink
        | ir::Keyword::Deathtouch
        | ir::Keyword::Vigilance
        | ir::Keyword::Haste
        | ir::Keyword::Reach
        | ir::Keyword::FirstStrike
        | ir::Keyword::DoubleStrike
        | ir::Keyword::Indestructible
        | ir::Keyword::Hexproof
        | ir::Keyword::Shroud
        | ir::Keyword::Menace
        | ir::Keyword::Defender
        | ir::Keyword::Fear
        | ir::Keyword::Intimidate
        | ir::Keyword::Infect
        | ir::Keyword::Wither
        | ir::Keyword::Horsemanship
        | ir::Keyword::Shadow
        | ir::Keyword::Skulk
        | ir::Keyword::Protection(..)
        | ir::Keyword::Prowess
        | ir::Keyword::Flanking
        | ir::Keyword::Changeling
        | ir::Keyword::Devoid => None,
    }
}

/// The pump the keyword triggers create until end of turn: the affected
/// object is captured first, then each amount (rule 611.2c).
fn pump_until_end_of_turn(
    scope: &mut super::bindings::Scope,
    affected: CaptureSpec,
    affected_value: Register,
    amount: i64,
) -> Vec<Program> {
    let ability = scope.ability();
    let power = scope.emitter.constant(amount);
    let toughness = scope.emitter.constant(amount);
    let captures = [
        affected,
        CaptureSpec {
            tag: 1,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
        CaptureSpec {
            tag: 2,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
    ];
    for spec in captures {
        scope.emitter.capture(spec);
    }
    scope.emitter.push(Operation::Capture {
        capture_tag: 0,
        value: affected_value,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: 1,
        value: power,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: 2,
        value: toughness,
    });
    let duration = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration,
        value: vizier_rules::DurationKind::UntilEndOfTurn,
    });
    super::operation::apply(
        scope,
        ActionKind::CreateContinuousEffect,
        vec![ability, duration],
        1,
    );
    let (first, second) = (
        Register::new(0, ValueType::Int),
        Register::new(1, ValueType::Int),
    );
    vec![Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: captures.to_vec(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: first,
                capture_tag: 1,
            },
            Operation::LoadCapture {
                out: second,
                capture_tag: 2,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                inputs: vec![first, second],
            },
            Operation::Return,
        ],
    }]
}

/// Prowess (rule 702.108a): whenever the controller casts a noncreature
/// spell, the source gets +1/+1 until end of turn.
fn prowess() -> NodePart {
    let mut spec = trigger_spec(TriggerEventKind::SpellCast, TriggerSubject::Any);
    spec.object_filter = Some(TargetSpecPredicate::SpellNoncreature);
    spec.controller_scope = TriggerControllerScope::SourceController;
    let mut scope = super::bindings::Scope::default();
    let source = scope.emitter.parameter(ValueType::Object);
    let affected = CaptureSpec {
        tag: 0,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    };
    let continuous = pump_until_end_of_turn(&mut scope, affected, source, 1);
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    NodePart {
        role: PartRole::Printed,
        effects: Vec::new(),
        duration: None,
        preparation: None,
        condition: None,
        ability: triggered(spec, true, body(program, continuous)),
        syntax_form: Some("keyword.prowess"),
        mechanic_id: Some("keyword.prowess"),
        depth: 0,
    }
}

/// Flanking (rule 702.25a): whenever a creature without flanking blocks
/// the source, the blocking creature gets -1/-1 until end of turn.
fn flanking() -> NodePart {
    let mut spec = trigger_spec(
        TriggerEventKind::CreatureBlocks,
        TriggerSubject::CombatAttacker,
    );
    spec.object_filter = Some(TargetSpecPredicate::PermanentWithoutKeyword {
        required_types: vec![crate::PermanentType::Creature],
        keyword: GrantedKeyword::Flanking,
    });
    let mut scope = super::bindings::Scope::default();
    let blocker = scope.emitter.register(ValueType::Target);
    let affected = CaptureSpec {
        tag: 0,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    };
    // The event's object is the program's one announced parameter. It
    // follows the registers the body reads.
    let event_object = Register::new(5, ValueType::Object);
    scope.emitter.push(Operation::AsTarget {
        out: blocker,
        input: event_object,
    });
    let continuous = pump_until_end_of_turn(&mut scope, affected, blocker, -1);
    let declared = scope.emitter.target(ValueType::Object);
    assert_eq!(declared, event_object, "the event object is register 5");
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    NodePart {
        role: PartRole::Printed,
        effects: Vec::new(),
        duration: None,
        preparation: None,
        condition: None,
        ability: triggered(spec, false, body(program, continuous)),
        syntax_form: Some("keyword.flanking"),
        mechanic_id: Some("keyword.flanking"),
        depth: 0,
    }
}

/// Lower a keyword that an effect or a token gives as a runtime marker
/// alone. A keyword whose marker is not its whole rule refuses.
pub(crate) fn marker(lowering: &mut Lowering, keyword: &ir::Keyword) -> Lowered<GrantedKeyword> {
    let tag = granted(lowering, keyword)?;
    if !ability_grant::marker_is_whole(tag) {
        let gap = "keyword whose marker is not its whole rule";
        return Err(lowering.refuse(TYPE, keyword, NodeCapability::Engine(gap)));
    }
    Ok(tag)
}

/// The runtime marker of a keyword, as a filter or condition tests it. A
/// lowering that gives the keyword uses [`marker`] or [`companion`].
pub(crate) fn granted(lowering: &mut Lowering, keyword: &ir::Keyword) -> Lowered<GrantedKeyword> {
    Ok(match keyword {
        ir::Keyword::WithReminder { keyword, .. } => {
            return lowering.field("keyword", |lowering| granted(lowering, keyword));
        }
        ir::Keyword::Flying => GrantedKeyword::Flying,
        ir::Keyword::Trample => GrantedKeyword::Trample,
        ir::Keyword::Lifelink => GrantedKeyword::Lifelink,
        ir::Keyword::Deathtouch => GrantedKeyword::Deathtouch,
        ir::Keyword::Vigilance => GrantedKeyword::Vigilance,
        ir::Keyword::Haste => GrantedKeyword::Haste,
        ir::Keyword::Reach => GrantedKeyword::Reach,
        ir::Keyword::FirstStrike => GrantedKeyword::FirstStrike,
        ir::Keyword::DoubleStrike => GrantedKeyword::DoubleStrike,
        ir::Keyword::Indestructible => GrantedKeyword::Indestructible,
        ir::Keyword::Hexproof => GrantedKeyword::Hexproof,
        ir::Keyword::Shroud => GrantedKeyword::Shroud,
        ir::Keyword::Menace => GrantedKeyword::Menace,
        ir::Keyword::Defender => GrantedKeyword::Defender,
        ir::Keyword::Fear => GrantedKeyword::Fear,
        ir::Keyword::Intimidate => GrantedKeyword::Intimidate,
        ir::Keyword::Infect => GrantedKeyword::Infect,
        ir::Keyword::Wither => GrantedKeyword::Wither,
        ir::Keyword::Horsemanship => GrantedKeyword::Horsemanship,
        ir::Keyword::Shadow => GrantedKeyword::Shadow,
        ir::Keyword::Skulk => GrantedKeyword::Skulk,
        ir::Keyword::Flanking => GrantedKeyword::Flanking,
        ir::Keyword::HexproofFrom(quality) => {
            return lowering
                .field("HexproofFrom", |lowering| {
                    hexproof_quality(lowering, quality)
                })
                .map(GrantedKeyword::HexproofFrom);
        }
        ir::Keyword::Landwalk(filter) => {
            return landwalk(filter).ok_or_else(|| {
                lowering.field("Landwalk", |lowering| {
                    lowering.refuse(
                        "ObjectFilter",
                        filter,
                        NodeCapability::Engine("landwalk over this kind of land quality"),
                    )
                })
            });
        }
        ir::Keyword::Flash => GrantedKeyword::Flash,
        // A changeling that an effect gives is not a characteristic-defining
        // ability (rule 604.3a), so it changes no types: the marker is all of
        // it.
        ir::Keyword::Changeling => GrantedKeyword::Changeling,
        ir::Keyword::Devoid
        | ir::Keyword::Protection(..)
        | ir::Keyword::Ward(..)
        | ir::Keyword::Prowess => {
            let gap = "keyword with no runtime marker";
            return Err(lowering.refuse(TYPE, keyword, NodeCapability::Engine(gap)));
        }
    })
}

/// The unparameterized keyword leaves of the `CheckHasable` vocabulary.
/// `LosesAbility` still carries these as an operand rather than `ir::Keyword`.
pub(super) fn removed(lowering: &mut Lowering, operand: &ir::Operand) -> Lowered<GrantedKeyword> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
    else {
        let gap = "removal of an ability that no keyword names";
        return Err(lowering.refuse("Operand", operand, NodeCapability::Engine(gap)));
    };
    if family == "CheckHasable" && form == "Landwalk" {
        if let [
            ir::Operand::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            }),
        ] = operands.as_slice()
        {
            return landwalk(filter).ok_or_else(|| {
                lowering.refuse(
                    "Operand",
                    operand,
                    NodeCapability::Engine("no landwalk keyword to remove for this quality"),
                )
            });
        }
        return Err(lowering.refuse(
            "Operand",
            operand,
            NodeCapability::Engine("no landwalk keyword to remove for this quality"),
        ));
    }
    if family != "CheckHasable" || !operands.is_empty() {
        let gap = "removal of one quality or of a chosen ability";
        return Err(lowering.refuse("Operand", operand, NodeCapability::Engine(gap)));
    }
    let keyword = match form.as_str() {
        "Banding" => return Ok(GrantedKeyword::Banding),
        "Flying" => ir::Keyword::Flying,
        "Trample" => ir::Keyword::Trample,
        "Lifelink" => ir::Keyword::Lifelink,
        "Deathtouch" => ir::Keyword::Deathtouch,
        "Vigilance" => ir::Keyword::Vigilance,
        "Haste" => ir::Keyword::Haste,
        "Reach" => ir::Keyword::Reach,
        "FirstStrike" => ir::Keyword::FirstStrike,
        "DoubleStrike" => ir::Keyword::DoubleStrike,
        "Indestructible" => ir::Keyword::Indestructible,
        "Hexproof" => ir::Keyword::Hexproof,
        "Shroud" => ir::Keyword::Shroud,
        "Menace" => ir::Keyword::Menace,
        "Defender" => ir::Keyword::Defender,
        "Fear" => ir::Keyword::Fear,
        "Intimidate" => ir::Keyword::Intimidate,
        "Infect" => ir::Keyword::Infect,
        "Wither" => ir::Keyword::Wither,
        "Horsemanship" => ir::Keyword::Horsemanship,
        "Shadow" => ir::Keyword::Shadow,
        "Skulk" => ir::Keyword::Skulk,
        "Flanking" => ir::Keyword::Flanking,
        _ => {
            return Err(lowering.refuse(
                "Operand",
                operand,
                NodeCapability::Engine("removal of a keyword family or of an unmarked keyword"),
            ));
        }
    };
    granted(lowering, &keyword)
}

/// Expand a quantified loss into each runtime keyword represented by it.
pub(super) fn removed_set(
    lowering: &mut Lowering,
    operand: &ir::Operand,
) -> Lowered<Vec<GrantedKeyword>> {
    if let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
        && family == "CheckHasable"
        && operands.is_empty()
    {
        if form == "AnyBandsWithOthers" {
            return Ok(vec![
                GrantedKeyword::BandsWithOther,
                GrantedKeyword::BandsWithOtherLegendary,
            ]);
        }
        if form == "AnyLandwalk" {
            return Ok(vec![GrantedKeyword::Landwalk]);
        }
        // Losing hexproof loses every "hexproof from" ability too (rule
        // 702.11e).
        if form == "AnyHexproof" {
            return Ok([
                GrantedKeyword::Hexproof,
                GrantedKeyword::HexproofFromDescribed,
            ]
            .into_iter()
            .chain(HexproofFromQuality::ALL.map(GrantedKeyword::HexproofFrom))
            .collect());
        }
    }
    removed(lowering, operand).map(|keyword| vec![keyword])
}

/// The representative keyword of a prohibition on having or gaining an
/// ability. The engine expands `Hexproof` to every "hexproof from" variant
/// (rule 702.11e).
pub(super) fn removed_family(
    lowering: &mut Lowering,
    operand: &ir::Operand,
) -> Lowered<GrantedKeyword> {
    if let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
        && family == "CheckHasable"
        && operands.is_empty()
        && form == "AnyHexproof"
    {
        return Ok(GrantedKeyword::Hexproof);
    }
    removed(lowering, operand)
}

/// The runtime has a dedicated protection-from-multicolored contribution.
pub(super) fn multicolored_protection(quality: &ir::Protection) -> bool {
    matches!(
        quality,
        ir::Protection::Objects {
            kind: ir::ObjectKind::Any,
            filter: ir::ObjectFilter::Property {
                property: ir::Property::ColorCount,
                test: ir::NumberTest::Compare {
                    comparison: ir::Comparison::Greater,
                    value: ir::Expr::Constant(1),
                },
            },
        }
    )
}

/// The landwalk of a basic land type with a runtime keyword. Plainswalk
/// has none.
fn landwalk(filter: &ir::ObjectFilter) -> Option<GrantedKeyword> {
    let ir::ObjectFilter::Subtype(land) = filter else {
        return None;
    };
    [
        (matches!(land, SubType::Forest), GrantedKeyword::Forestwalk),
        (matches!(land, SubType::Plains), GrantedKeyword::Plainswalk),
        (matches!(land, SubType::Island), GrantedKeyword::Islandwalk),
        (
            matches!(land, SubType::Mountain),
            GrantedKeyword::Mountainwalk,
        ),
        (matches!(land, SubType::Swamp), GrantedKeyword::Swampwalk),
    ]
    .into_iter()
    .find_map(|(printed, keyword)| printed.then_some(keyword))
}

/// Whether one hexproof keyword names the quality: a color or
/// "monocolored".
fn has_keyword_quality(quality: &ir::Protection) -> bool {
    hexproof_quality(&mut Lowering::default(), quality).is_ok()
}

/// Hexproof from a described quality (rule 702.11d): spells with the quality
/// that an opponent controls, and abilities that an opponent controls from
/// sources with it, cannot target the object. The quality reads only the
/// characteristics of that source, as a protection quality does. A list of
/// qualities is each of them (rule 702.11d), so one rule holds them all.
///
/// The rule applies while the object has the marker keyword, so an effect
/// that removes hexproof removes it too (rule 702.11e).
fn described_hexproof(lowering: &mut Lowering, quality: &ir::Protection) -> Lowered<NodePart> {
    let mut scope = Scope::default();
    let listed: Vec<&ir::Protection> = if let ir::Protection::Each(each) = quality {
        each.iter().gather()
    } else {
        vec![quality]
    };
    let mut qualities = Vec::with_capacity(listed.len());
    // "Hexproof from activated and triggered abilities" names no quality of a
    // source, and keeps out abilities only.
    let abilities_only = matches!(
        quality,
        ir::Protection::Objects {
            kind: ir::ObjectKind::Ability,
            filter: ir::ObjectFilter::Any,
        }
    ) || matches!(
        quality,
        ir::Protection::Objects {
            kind: ir::ObjectKind::Any,
            filter: ir::ObjectFilter::AnyOf(parts),
        } if matches!(
            parts.as_slice(),
            [
                ir::ObjectFilter::OnStack(ir::StackTrait::Activated),
                ir::ObjectFilter::OnStack(ir::StackTrait::Triggered),
            ]
        )
    );
    for listed in listed.into_iter().filter(|_| !abilities_only) {
        let ir::Protection::Objects {
            kind: ir::ObjectKind::Any,
            filter,
        } = listed
        else {
            return Err(lowering.refuse(
                "Protection",
                listed,
                NodeCapability::Engine("hexproof from this quality"),
            ));
        };
        let lowered = lowering.field("filter", |lowering| {
            filters::lower_reading(lowering, &mut scope, filters::Reads::default(), filter)
        })?;
        let Some(predicate) = lowered.predicate.filter(|predicate| {
            lowered.inputs.is_empty()
                && vizier_content_magic::protection_quality_is_supported(predicate)
        }) else {
            return Err(lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine(
                    "a hexproof quality reads only the characteristics of its source",
                ),
            ));
        };
        qualities.push(predicate);
    }
    let predicate = match qualities.len() {
        0 if abilities_only => None,
        0 => {
            return Err(lowering.refuse(
                "Protection",
                quality,
                NodeCapability::Engine("hexproof from an empty list of qualities"),
            ));
        }
        1 => qualities.pop(),
        _ => Some(vizier_rules::ObjectPredicate::Any(qualities)),
    };
    scope.emitter.push(Operation::EmitProhibition {
        act: vizier_rules::ProhibitedAct::BeTargeted(vizier_rules::TargetedBy {
            spells: !abilities_only,
            abilities: true,
            opponents: true,
        }),
        predicate,
        inputs: Vec::new(),
    });
    let program = scope.emitter.finish(ProgramKind::ContinuousContribution);
    Ok(super::group::part(
        NodeAbility::Static(super::static_ability::source_contribution_with_keyword(
            GrantedKeyword::HexproofFromDescribed,
            program,
        )),
        PartRole::Printed,
    ))
}

/// The quality of hexproof from: a color, or monocolored.
fn hexproof_quality(
    lowering: &mut Lowering,
    quality: &ir::Protection,
) -> Lowered<HexproofFromQuality> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Protection",
            quality,
            NodeCapability::Engine("hexproof from this quality"),
        )
    };
    let ir::Protection::Objects {
        kind: ir::ObjectKind::Any,
        filter,
    } = quality
    else {
        return Err(refuse(lowering));
    };
    if let ir::ObjectFilter::Color(color) = filter {
        return Ok(
            match lowering.field("filter", |lowering| vocabulary::color(lowering, color))? {
                Some(ManaColor::White) => HexproofFromQuality::White,
                Some(ManaColor::Blue) => HexproofFromQuality::Blue,
                Some(ManaColor::Black) => HexproofFromQuality::Black,
                Some(ManaColor::Red) => HexproofFromQuality::Red,
                Some(ManaColor::Green) => HexproofFromQuality::Green,
                Some(ManaColor::Colorless) | None => return Err(refuse(lowering)),
            },
        );
    }
    let monocolored = matches!(
        filter,
        ir::ObjectFilter::Property {
            property: ir::Property::ColorCount,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(1),
            },
        }
    );
    if monocolored {
        Ok(HexproofFromQuality::Monocolored)
    } else {
        Err(refuse(lowering))
    }
}

#[cfg(test)]
mod ward_discard_tests {
    use super::*;

    #[test]
    fn ward_discard_takes_one_card_or_a_list_of_discards() {
        let discard = |count, filter, random| ir::CostPart::Discard {
            count,
            filter,
            random,
        };
        let lower = |part| ward_cost(&mut Lowering::default(), &ir::Cost { parts: vec![part] });
        let one = ir::Expr::Constant(1);
        assert!(matches!(
            lower(discard(one.clone(), ir::ObjectFilter::Any, false)),
            Ok(ResolutionPaymentCostSpec::DiscardCards { count: 1 })
        ));
        // Two cards, a card at random and a card of one type are lists
        // (rules 701.9 and 702.21a).
        let land = ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land);
        for (part, components) in [
            (
                discard(ir::Expr::Constant(2), ir::ObjectFilter::Any, false),
                2,
            ),
            (discard(one.clone(), ir::ObjectFilter::Any, true), 1),
            (discard(one, land, false), 1),
        ] {
            assert!(matches!(
                lower(part),
                Ok(ResolutionPaymentCostSpec::CostList { mana: None, parts })
                    if parts.len() == components
            ));
        }
        for count in [
            ir::Expr::Constant(0),
            ir::Expr::Constant(3),
            ir::Expr::AnnouncedX,
        ] {
            assert!(lower(discard(count, ir::ObjectFilter::Any, false)).is_err());
        }
    }
}
