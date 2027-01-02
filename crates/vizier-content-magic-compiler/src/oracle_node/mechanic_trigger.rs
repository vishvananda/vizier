//! Owner of the mechanics that add a triggered, static or replacement
//! ability to a card: the abilities the rules define for a keyword.
//!
//! Node lowering emits the trigger, catalog effect and program from the
//! corresponding node owners.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, ContributionKind,
    DurationKind, IR_VERSION, IntegerComparison, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, RegionKind, Register, RestrictionKind, ValueType,
};

use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::frame::NodeAbility;
use super::frame::{NodeBody, NodeTriggered};
use super::group::{GroupKind, NodeGroup, NodePart};
use super::mechanic::Parameters;
use super::replacement::{NodeReplacement, entry_counters};
use super::static_ability::{NodeStatic, source_contribution};
use super::trigger::{NodeTrigger, spec};
use crate::{
    AbilityZone, CounterKind, EffectDuration, EffectSpec, TargetSpec, TriggerConditionSpec,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

#[path = "mechanic_amount.rs"]
mod amount;
#[path = "upkeep_action.rs"]
mod upkeep_action;

#[path = "mechanic_combat.rs"]
mod combat;

#[path = "mechanic_attack.rs"]
mod attack;

#[path = "mechanic_payment.rs"]
mod payment;
pub(super) use payment::granted_casualty;

#[path = "mechanic_zones.rs"]
mod zones;

#[path = "mechanic_observers.rs"]
mod observers;

const TYPE: &str = "Ability";

/// Lower a printed mechanic that declares abilities, or `None` when the
/// mechanic is another owner's.
pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    kind: ir::Mechanic,
    parameters: Parameters<'_>,
) -> Option<Lowered<NodeAbility>> {
    let lowered = match kind {
        ir::Mechanic::Training => observers::counter(
            lowering,
            ability,
            parameters,
            "Training",
            "keyword.training",
            TriggerSubject::SourceWithGreaterPowerAttacker,
        ),
        ir::Mechanic::Dethrone => observers::counter(
            lowering,
            ability,
            parameters,
            "Dethrone",
            "keyword.dethrone",
            TriggerSubject::SourceAttackingMostLifePlayer,
        ),
        ir::Mechanic::Provoke => observers::provoke(lowering, ability, parameters),
        ir::Mechanic::Firebending => observers::firebending(lowering, ability, parameters),
        ir::Mechanic::Afflict => observers::afflict(lowering, ability, parameters),
        ir::Mechanic::Annihilator => observers::annihilator(lowering, ability, parameters),
        ir::Mechanic::Embalm => zones::copy(lowering, ability, parameters, zones::Copy::Embalm),
        ir::Mechanic::Eternalize => {
            zones::copy(lowering, ability, parameters, zones::Copy::Eternalize)
        }
        ir::Mechanic::Encore => zones::encore(lowering, ability, parameters),
        ir::Mechanic::Recover => zones::recover(lowering, ability, parameters),
        ir::Mechanic::Champion => zones::champion(lowering, ability, parameters),
        ir::Mechanic::Transmute => zones::transmute(lowering, ability, parameters),
        ir::Mechanic::Transfigure => zones::transfigure(lowering, ability, parameters),
        ir::Mechanic::Fortify => zones::fortify(lowering, ability, parameters),
        ir::Mechanic::Melee => zones::melee(lowering, ability, parameters),
        ir::Mechanic::BattleCry => attack::battle_cry(lowering, ability, parameters),
        ir::Mechanic::Myriad => attack::myriad(lowering, ability, parameters),
        ir::Mechanic::Mobilize => attack::mobilize(lowering, ability, parameters),
        ir::Mechanic::Extort => attack::extort(lowering, ability, parameters),
        ir::Mechanic::Reinforce => attack::reinforce(lowering, ability, parameters),
        ir::Mechanic::Outlast => combat::outlast(lowering, ability, parameters),
        ir::Mechanic::Frenzy => combat::frenzy(lowering, ability, parameters),
        ir::Mechanic::Poisonous => combat::poisonous(lowering, ability, parameters),
        ir::Mechanic::Saddle => combat::saddle(lowering, ability, parameters),
        ir::Mechanic::Enlist => combat::enlist(lowering, ability, parameters),
        ir::Mechanic::Mentor => combat::mentor(lowering, ability, parameters),
        ir::Mechanic::Decayed => bare(lowering, ability, parameters).map(|()| combat::decayed()),
        ir::Mechanic::LivingWeapon => {
            combat::equipment(lowering, ability, parameters, combat::Bearer::Germ)
        }
        ir::Mechanic::ForMirrodin => {
            combat::equipment(lowering, ability, parameters, combat::Bearer::Rebel)
        }
        ir::Mechanic::JobSelect => {
            combat::equipment(lowering, ability, parameters, combat::Bearer::Hero)
        }
        ir::Mechanic::Haunt => bare(lowering, ability, parameters).map(|()| haunt()),
        ir::Mechanic::Ravenous => bare(lowering, ability, parameters).map(|()| ravenous()),
        ir::Mechanic::Increment => bare(lowering, ability, parameters).map(|()| increment()),
        ir::Mechanic::Afterlife => afterlife(lowering, ability, parameters),
        ir::Mechanic::Hideaway => {
            constant_amount(lowering, ability, parameters).and_then(|amount| {
                let count = u16::try_from(amount).map_err(|_| {
                    lowering.refuse(TYPE, ability, NodeCapability::Slot("hideaway amount"))
                })?;
                lowering.exile.record_hideaway();
                let mut event = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
                event.to_zone = Some(AbilityZone::Battlefield);
                let mut node = triggered(
                    event,
                    Vec::new(),
                    super::linked_exile::hideaway_program(
                        vizier_rules::HideawayProcedureKind::Inspect,
                        count,
                    ),
                    Vec::new(),
                    None,
                );
                if let NodeAbility::Triggered(trigger) = &mut node {
                    trigger.trigger.reads_source = true;
                }
                Ok(mechanic(
                    Some("Hideaway"),
                    vec![NodePart::new(node, "keyword.hideaway", "hideaway")],
                ))
            })
        }
        ir::Mechanic::Toxic => toxic(lowering, ability, parameters),
        ir::Mechanic::Dredge => dredge(lowering, ability, parameters),
        ir::Mechanic::Bloodthirst => bloodthirst(lowering, ability, parameters, false),
        ir::Mechanic::BloodthirstX => bloodthirst(lowering, ability, parameters, true),
        ir::Mechanic::Modular => modular(lowering, ability, parameters),
        ir::Mechanic::Vanishing => bare(lowering, ability, parameters).map(|()| vanishing(None)),
        ir::Mechanic::VanishingEnters => {
            constant_amount(lowering, ability, parameters).map(|count| vanishing(Some(count)))
        }
        ir::Mechanic::Fading => fading(lowering, ability, parameters),
        ir::Mechanic::Echo => echo(lowering, ability, parameters),
        ir::Mechanic::CumulativeUpkeep => cumulative_upkeep(lowering, ability, parameters),
        ir::Mechanic::Fabricate => fabricate(lowering, ability, parameters),
        ir::Mechanic::Bushido => bushido(lowering, ability, parameters),
        ir::Mechanic::Exalted => exalted(lowering, ability, parameters),
        ir::Mechanic::Storm => bare(lowering, ability, parameters).map(|()| {
            payment::cast_copy(
                "Storm",
                "keyword.storm",
                Some(crate::TriggerCapture::PriorSpellsCastThisTurn),
                None,
            )
        }),
        ir::Mechanic::Conspire => bare(lowering, ability, parameters).map(|()| {
            payment::cast_copy(
                "Conspire",
                "keyword.conspire",
                Some(crate::TriggerCapture::ConspirePaid),
                None,
            )
        }),
        ir::Mechanic::Replicate => payment::replicate(lowering, ability, parameters),
        ir::Mechanic::Gravestorm => payment::gravestorm(lowering, ability, parameters),
        ir::Mechanic::Squad => payment::squad(lowering, ability, parameters),
        ir::Mechanic::Offspring => payment::offspring(lowering, ability, parameters),
        ir::Mechanic::Kicker => payment::kicker(lowering, ability, parameters, false),
        ir::Mechanic::Multikicker => payment::kicker(lowering, ability, parameters, true),
        ir::Mechanic::Sunburst => bare(lowering, ability, parameters).map(|()| {
            entry_keyword(
                "Sunburst",
                "keyword.sunburst",
                "keyword.sunburst.entry",
                vizier_content_magic::sunburst::program(),
            )
        }),
        ir::Mechanic::Compleated => bare(lowering, ability, parameters).map(|()| {
            entry_keyword(
                "Compleated",
                "keyword.compleated",
                "keyword.compleated.entry",
                vizier_content_magic::compleated::program(),
            )
        }),
        ir::Mechanic::Tribute => constant_amount(lowering, ability, parameters).map(|amount| {
            entry_keyword(
                "Tribute",
                "keyword.tribute",
                "tribute.entry",
                vizier_content_magic::tribute::program(amount),
            )
        }),
        ir::Mechanic::Riot => bare(lowering, ability, parameters).map(|()| {
            entry_keyword(
                "Riot",
                "keyword.riot",
                "riot.entry",
                crate::compiler_riot::program(),
            )
        }),
        ir::Mechanic::Unleash => bare(lowering, ability, parameters).map(|()| unleash()),
        ir::Mechanic::Devour => devour(lowering, ability, parameters),
        ir::Mechanic::Amplify => constant_amount(lowering, ability, parameters).map(amplify),
        ir::Mechanic::Reconfigure => reconfigure(lowering, ability, parameters),
        ir::Mechanic::Graft => constant_amount(lowering, ability, parameters).map(graft),
        ir::Mechanic::Casualty => casualty(lowering, ability, parameters),
        ir::Mechanic::CasualtyX => casualty_loyalty_x(lowering, ability, parameters),
        ir::Mechanic::Persist => {
            counter_return(lowering, ability, parameters, CounterKind::MinusOneMinusOne)
        }
        ir::Mechanic::Undying => {
            counter_return(lowering, ability, parameters, CounterKind::PlusOnePlusOne)
        }
        ir::Mechanic::Soulshift => soulshift(lowering, ability, parameters),
        ir::Mechanic::Ingest => bare(lowering, ability, parameters).map(|()| ingest()),
        ir::Mechanic::Soulbond => bare(lowering, ability, parameters).map(|()| soulbond()),
        ir::Mechanic::Evolve => evolve(lowering, ability, parameters),
        ir::Mechanic::DoubleTeam => bare(lowering, ability, parameters).map(|()| double_team()),
        ir::Mechanic::Exploit => bare(lowering, ability, parameters).map(|()| exploit()),
        ir::Mechanic::Renown => renown(lowering, ability, parameters),
        ir::Mechanic::Convoke
        | ir::Mechanic::StartYourEngines
        | ir::Mechanic::Cascade
        | ir::Mechanic::Banding
        | ir::Mechanic::Rebound
        | ir::Mechanic::Daybound
        | ir::Mechanic::Nightbound
        | ir::Mechanic::Station
        | ir::Mechanic::Delve
        | ir::Mechanic::Aftermath
        | ir::Mechanic::Improvise
        | ir::Mechanic::SplitSecond
        | ir::Mechanic::Ascend
        | ir::Mechanic::Bargain
        | ir::Mechanic::Retrace
        | ir::Mechanic::UmbraArmor
        | ir::Mechanic::Fuse
        | ir::Mechanic::Assist
        | ir::Mechanic::BasicSuspend
        | ir::Mechanic::Phasing
        | ir::Mechanic::HiddenAgenda
        | ir::Mechanic::JumpStart
        | ir::Mechanic::LivingMetal
        | ir::Mechanic::Storied
        | ir::Mechanic::ReadAhead
        | ir::Mechanic::Demonstrate
        | ir::Mechanic::Undaunted
        | ir::Mechanic::BasicMayhem
        | ir::Mechanic::TrampleOverPlaneswalkers
        | ir::Mechanic::Morph
        | ir::Mechanic::Unearth
        | ir::Mechanic::Madness
        | ir::Mechanic::Foretell
        | ir::Mechanic::Disguise
        | ir::Mechanic::Bestow
        | ir::Mechanic::Buyback
        | ir::Mechanic::Warp
        | ir::Mechanic::Evoke
        | ir::Mechanic::Escape
        | ir::Mechanic::Ninjutsu
        | ir::Mechanic::Mutate
        | ir::Mechanic::Plot
        | ir::Mechanic::Megamorph
        | ir::Mechanic::Sneak
        | ir::Mechanic::Disturb
        | ir::Mechanic::Dash
        | ir::Mechanic::Blitz
        | ir::Mechanic::Miracle
        | ir::Mechanic::Scavenge
        | ir::Mechanic::Mayhem
        | ir::Mechanic::Specialize
        | ir::Mechanic::Emerge
        | ir::Mechanic::MoreThanMeetsTheEye
        | ir::Mechanic::Freerunning
        | ir::Mechanic::WebSlinging
        | ir::Mechanic::Spectacle
        | ir::Mechanic::Harmonize
        | ir::Mechanic::WarpX
        | ir::Mechanic::EmergeFromArtifact
        | ir::Mechanic::SpecializeFromGraveyard
        | ir::Mechanic::FreerunningX
        | ir::Mechanic::BestowX
        | ir::Mechanic::ForetellX
        | ir::Mechanic::CommanderNinjutsu
        | ir::Mechanic::Ripple
        | ir::Mechanic::AnnihilatorX
        | ir::Mechanic::Rampage
        | ir::Mechanic::Absorb
        | ir::Mechanic::Affinity
        | ir::Mechanic::BandsWithOthers
        | ir::Mechanic::Suspend
        | ir::Mechanic::Impending
        | ir::Mechanic::SpliceOnto
        | ir::Mechanic::Prowl
        | ir::Mechanic::Surge
        | ir::Mechanic::SurgeX
        | ir::Mechanic::StartingIntensity
        | ir::Mechanic::Flashback
        | ir::Mechanic::Equip
        | ir::Mechanic::AuraSwamp
        | ir::Mechanic::BeamMeUp
        | ir::Mechanic::SpaceSculptor
        | ir::Mechanic::DoubleAgenda
        | ir::Mechanic::StickerKicker => return None,
    };
    Some(lowered)
}

/// Rule 702.82: devour N. "Devour X, where X is the number of creatures
/// devoured this way" takes its number from the choice that devour itself
/// makes.
fn devour(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let Some(quality) = parameters.filter.and_then(devoured_quality) else {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("devour of anything but creatures, artifacts, lands or Foods"),
        ));
    };
    let per_devoured = parameters.cost.is_none()
        && matches!(
            parameters.amount,
            Some(ir::Expr::Earlier {
                what: ir::EarlierObjects::Devoured,
                measure: ir::ObjectMeasure::Count,
                by: None,
                ..
            })
        );
    if per_devoured && quality != vizier_content_magic::DevourQuality::Creature {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("number of devoured permanents that are not creatures"),
        ));
    }
    let (program, id) = if per_devoured {
        (
            crate::compiler_devour::per_devoured_program(),
            "devour.entry.read",
        )
    } else {
        let number = constant_amount(
            lowering,
            ability,
            Parameters {
                filter: None,
                ..parameters
            },
        )?;
        let program = if quality == vizier_content_magic::DevourQuality::Creature {
            crate::compiler_devour::program(number)
        } else {
            crate::compiler_devour::named_program(number, quality)
        };
        (program, "devour.entry")
    };
    Ok(entry_keyword("Devour", "keyword.devour", id, program))
}

fn devoured_quality(filter: &ir::ObjectFilter) -> Option<vizier_content_magic::DevourQuality> {
    use oracle_ir_grammar::model::mtg_types::{CardType, SubType};
    use vizier_content_magic::DevourQuality;
    if let ir::ObjectFilter::CardType(kind) = filter {
        return match kind {
            CardType::Creature => Some(DevourQuality::Creature),
            CardType::Artifact => Some(DevourQuality::Artifact),
            CardType::Land => Some(DevourQuality::Land),
            CardType::Battle
            | CardType::Conspiracy
            | CardType::Dungeon
            | CardType::Enchantment
            | CardType::Instant
            | CardType::Kindred
            | CardType::Phenomenon
            | CardType::Plane
            | CardType::Planeswalker
            | CardType::Scheme
            | CardType::Sorcery
            | CardType::Vanguard
            | CardType::Rank => None,
        };
    }
    matches!(filter, ir::ObjectFilter::Subtype(SubType::Food)).then_some(DevourQuality::Food)
}

/// Whether a card prints casualty more than once.
/// Whether an optional cost of the spell gives up an object (rules 702.153a
/// and 702.166a).
pub(super) fn takes_optional_object(abilities: &[ir::Ability]) -> bool {
    abilities.iter().any(|ability| {
        let ability = if let ir::Ability::WithPresentation { ability, .. } = ability {
            ability.as_ref()
        } else {
            ability
        };
        matches!(
            ability,
            ir::Ability::Mechanic {
                mechanic: ir::Mechanic::Bargain | ir::Mechanic::Casualty | ir::Mechanic::CasualtyX,
                ..
            }
        )
    })
}

pub(super) fn repeats_casualty(abilities: &[ir::Ability]) -> bool {
    abilities
        .iter()
        .filter(|ability| {
            let ability = if let ir::Ability::WithPresentation { ability, .. } = ability {
                ability.as_ref()
            } else {
                ability
            };
            matches!(
                ability,
                ir::Ability::Mechanic {
                    mechanic: ir::Mechanic::Casualty | ir::Mechanic::CasualtyX,
                    ..
                }
            )
        })
        .count()
        > 1
}

/// Rule 702.115. Combat damage supplies the library owner. The
/// destination is shared exile and has no region owner.
fn ingest() -> NodeAbility {
    let mut trigger = spec(TriggerEventKind::Damage, TriggerSubject::SourceCombatDamage);
    trigger.object_filter = Some(crate::TargetSpecPredicate::Player);
    mechanic(
        Some("Ingest"),
        vec![triggered_part(
            triggered(
                trigger,
                Vec::new(),
                vizier_content_magic::ingest_program::program(),
                Vec::new(),
                None,
            ),
            Vec::new(),
            None,
            "keyword.ingest",
            "keyword.ingest",
        )],
    )
}

/// Rule 702.110: the entry trigger offers its controller a creature to
/// sacrifice. Exploit records the provenance of the actual sacrifice.
fn exploit() -> NodeAbility {
    let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    trigger.to_zone = Some(AbilityZone::Battlefield);
    trigger.resolution_sacrifice = Some(crate::ResolutionSacrificeSpec {
        unless_opponent_counters: None,
        predicate: crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
        controller: crate::TriggerPlayer::AbilityController,
        chooser: crate::ResolutionSacrificeChooser::Controller,
        exclude_source: false,
        source_only: false,
        minimum: 0,
        effect_on: crate::ResolutionSacrificeOutcome::Sacrificed,
    });
    let objects = reg(0, ValueType::ObjectSet);
    let object = reg(1, ValueType::Object);
    let target = reg(2, ValueType::Target);
    let program = resolution(
        vec![objects],
        Vec::new(),
        &[
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::Exploit),
        ],
        vec![
            Operation::ForEach {
                collection: objects,
                item: object,
                maximum: 1,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: object,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::Exploit,
                        inputs: vec![target],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    );
    mechanic(
        Some("Exploit"),
        vec![triggered_part(
            triggered(trigger, Vec::new(), program, Vec::new(), None),
            Vec::new(),
            None,
            "keyword.exploit",
            "keyword.exploit",
        )],
    )
}

/// Rule 702.95. Both entry events use one non-targeting program.
/// The engine distinguishes the source entering from a potential partner
/// entering by the captured battlefield identity.
fn soulbond() -> NodeAbility {
    let mut ability = triggered(
        super::pairing::trigger(),
        Vec::new(),
        vizier_content_magic::soulbond_program::program(),
        Vec::new(),
        None,
    );
    let NodeAbility::Triggered(entry) = &mut ability else {
        unreachable!("triggered mechanic")
    };
    entry.body.object_choice = Some(Box::new(crate::compiler_soulbond::resolution_choice()));
    mechanic(
        Some("Soulbond"),
        vec![triggered_part(
            with_captures(ability, &[crate::TriggerCapture::ZoneChangeSuccessor]),
            Vec::new(),
            None,
            "keyword.soulbond",
            "keyword.soulbond",
        )],
    )
}

/// A mechanic with no parameters.
fn bare(lowering: &mut Lowering, ability: &ir::Ability, parameters: Parameters<'_>) -> Lowered<()> {
    match parameters {
        Parameters {
            cost: None,
            amount: None,
            filter: None,
        } => Ok(()),
        Parameters { .. } => {
            Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword parameter")))
        }
    }
}

/// A mechanic whose only parameter is a nonnegative constant amount.
fn constant_amount(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<u32> {
    match parameters {
        Parameters {
            cost: None,
            amount: Some(ir::Expr::Constant(amount)),
            filter: None,
        } => u32::try_from(*amount)
            .map_err(|_| lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword amount"))),
        Parameters { amount, .. } => Err(lowering.refuse(TYPE, ability, parameter_gap(amount))),
    }
}

/// Why no arm reads these parameters. A keyword takes a constant amount.
pub(super) fn parameter_gap(amount: Option<&ir::Expr>) -> NodeCapability {
    if amount.is_some_and(|amount| !matches!(amount, ir::Expr::Constant(_))) {
        NodeCapability::Engine("keyword amount that is not a constant")
    } else {
        NodeCapability::Slot("keyword parameter")
    }
}

fn mechanic(keyword: Option<&'static str>, abilities: Vec<NodePart>) -> NodeAbility {
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: keyword.unwrap_or(""),
        listed: keyword.is_some(),
        declaration: None,
        parts: abilities,
        catalog: None,
    }))
}

fn reg(index: u16, value_type: ValueType) -> Register {
    Register::new(index, value_type)
}

/// A resolution program of a triggered ability. The engine binds the
/// parameters by position.
fn resolution(
    parameters: Vec<Register>,
    captures: Vec<CaptureSpec>,
    capabilities: &[Capability],
    operations: Vec<Operation>,
) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures,
        required_capabilities: capabilities.iter().copied().collect(),
        operations,
    }
}

/// A triggered ability with a program and nothing else.
fn triggered(
    trigger: crate::TriggerSpec,
    targets: Vec<TargetSpec>,
    program: Program,
    continuous: Vec<Program>,
    zones: Option<Vec<AbilityZone>>,
) -> NodeAbility {
    NodeAbility::Triggered(Box::new(NodeTriggered {
        condition: None,
        trigger: NodeTrigger {
            spec: trigger,
            alternatives: Vec::new(),
            captures: None,
            optional_resolution: false,
            reads_source: false,
            damage_subject: None,
            attacker_is_active: false,
        },
        body: NodeBody {
            targets,
            continuous,
            ..NodeBody::from_program(program)
        },
        zones,
    }))
}

/// Bind the event data consumed by a triggered mechanic's program. These
/// ordered facts are independent of any catalog bridge effects.
pub(super) fn with_captures(
    mut ability: NodeAbility,
    captures: &[crate::TriggerCapture],
) -> NodeAbility {
    let NodeAbility::Triggered(triggered) = &mut ability else {
        unreachable!("only triggered mechanics bind event captures");
    };
    triggered.trigger.captures = Some(captures.to_vec());
    ability
}

/// The controller may decline the effect as it resolves (rule 603.5).
fn optional_resolution(mut ability: NodeAbility) -> NodeAbility {
    let NodeAbility::Triggered(triggered) = &mut ability else {
        unreachable!("only triggered mechanics bind resolution options");
    };
    triggered.trigger.optional_resolution = true;
    ability
}

/// The ability a triggered mechanic declares, with the catalog effects the
/// catalog reads its parameters from.
fn triggered_part(
    ability: NodeAbility,
    effects: Vec<EffectSpec>,
    duration: Option<EffectDuration>,
    syntax_form: &'static str,
    mechanic_id: &'static str,
) -> NodePart {
    NodePart {
        ability,
        effects,
        duration,
        preparation: None,
        condition: None,
        syntax_form: Some(syntax_form),
        mechanic_id: Some(mechanic_id),
        role: super::group::PartRole::Printed,
        depth: 0,
    }
}

/// Rule 702.164: toxic N is a static contribution that holds N.
fn toxic(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let amount = constant_amount(lowering, ability, parameters)?;
    let mut emitter = Emitter::default();
    let value = emitter.constant(i64::from(amount));
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::Toxic,
        inputs: vec![value],
    });
    Ok(mechanic(
        Some("Toxic"),
        vec![NodePart::new(
            NodeAbility::Static(NodeStatic {
                contribution: None,
                effects: Vec::new(),
                program: emitter.finish(ProgramKind::ContinuousContribution),
                zones: None,
                grant: None,
                additional_costs: Vec::new(),
                event_body: None,
            }),
            "keyword.toxic",
            "toxic.combat_damage_poison",
        )],
    ))
}

/// Rule 702.52: dredge N replaces a draw while the card is in its owner's
/// graveyard.
fn dredge(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let count = constant_amount(lowering, ability, parameters)?;
    let mut emitter = Emitter::default();
    let value = emitter.constant(i64::from(count));
    emitter.push(Operation::EmitRestriction {
        kind: RestrictionKind::Dredge,
        inputs: vec![value],
    });
    Ok(mechanic(
        Some("Dredge"),
        vec![NodePart::new(
            NodeAbility::Static(NodeStatic {
                contribution: None,
                effects: Vec::new(),
                program: emitter.finish(ProgramKind::ContinuousContribution),
                zones: Some(vec![AbilityZone::Graveyard]),
                grant: None,
                additional_costs: Vec::new(),
                event_body: None,
            }),
            "keyword.dredge",
            "dredge.draw_replacement",
        )],
    ))
}

/// Rule 702.54: bloodthirst N (or X) puts +1/+1 counters on the permanent as
/// it enters when an opponent was dealt damage this turn (rule 614.1c).
/// The X form puts as many counters as damage the opponents were dealt.
fn bloodthirst(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    variable: bool,
) -> Lowered<NodeAbility> {
    let amount = if variable {
        bare(lowering, ability, parameters)?;
        None
    } else {
        Some(constant_amount(lowering, ability, parameters)?)
    };
    let incoming = reg(0, ValueType::Target);
    let controller = reg(1, ValueType::Player);
    let damage = reg(2, ValueType::Int);
    let counter = reg(3, ValueType::Int);
    let count = reg(4, ValueType::Int);
    let zero = reg(5, ValueType::Int);
    let applies = reg(6, ValueType::Bool);
    let mut operations = vec![
        Operation::Query {
            out: controller,
            kind: QueryKind::TargetController,
            inputs: vec![incoming],
        },
        Operation::Query {
            out: damage,
            kind: QueryKind::OpponentsDamageThisTurn,
            inputs: vec![controller],
        },
        Operation::ConstInt {
            out: counter,
            value: CounterKind::PlusOnePlusOne.runtime_tag(),
        },
    ];
    if let Some(amount) = amount {
        operations.push(Operation::ConstInt {
            out: count,
            value: i64::from(amount),
        });
    }
    operations.extend([
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: applies,
            left: damage,
            right: zero,
            comparison: IntegerComparison::GreaterThan,
        },
        Operation::If {
            condition: applies,
            then_operations: vec![Operation::ApplyAction {
                kind: ActionKind::PutEntryCounters,
                inputs: vec![
                    incoming,
                    counter,
                    if amount.is_some() { count } else { damage },
                ],
                continuation_slot: None,
                item_bound: 1,
            }],
            else_operations: Vec::new(),
        },
        Operation::Return,
    ]);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::PutEntryCounters),
        ]
        .into(),
        operations,
    };
    Ok(mechanic(
        Some("Bloodthirst"),
        vec![NodePart::new(
            NodeAbility::Replacement(NodeReplacement {
                program,
                counter_keyword: None,
                entry_subtype: None,
                tokens: Vec::new(),
            }),
            "keyword.bloodthirst",
            "bloodthirst.entry_counters",
        )],
    ))
}

fn entry_keyword(
    name: &'static str,
    syntax: &'static str,
    id: &'static str,
    program: Program,
) -> NodeAbility {
    mechanic(
        Some(name),
        vec![NodePart::new(
            NodeAbility::Replacement(NodeReplacement {
                program,
                counter_keyword: None,
                entry_subtype: None,
                tokens: Vec::new(),
            }),
            syntax,
            id,
        )],
    )
}

/// Unleash is an optional entry counter, and no block while a +1/+1 counter
/// is on the permanent (rule 702.98a).
fn unleash() -> NodeAbility {
    let entry = NodeAbility::Replacement(NodeReplacement {
        program: crate::compiler_stored_integer::lower_entry(
            vizier_content_magic::unleash::CHOICE_SLOT,
            0,
            1,
        )
        .expect("bounded unleash choice"),
        counter_keyword: None,
        entry_subtype: None,
        tokens: Vec::new(),
    });
    // The inclusive minimum names every attacker.
    let mut block = source_contribution(
        crate::compiler_effects::constant_restriction_program(
            vec![i64::MIN],
            RestrictionKind::CantBlockAttackerPowerAtLeast,
        ),
        Vec::new(),
        false,
    );
    if let Some(contribution) = &mut block.contribution {
        contribution.condition = Some(crate::EffectCondition::SourceCounterCountAtLeast {
            counter: CounterKind::PlusOnePlusOne,
            count: 1,
        });
    }
    mechanic(
        Some("Unleash"),
        vec![
            NodePart::new(entry, "keyword.unleash.entry", "keyword.unleash.entry"),
            NodePart::new(
                NodeAbility::Static(block),
                "keyword.unleash.block",
                "keyword.unleash.block",
            ),
        ],
    )
}

/// Ravenous uses the casting X both for entry counters and for the
/// intervening condition on its separate entry trigger (rule 702.156).
fn ravenous() -> NodeAbility {
    let counter = CounterKind::PlusOnePlusOne;
    let entry = NodeAbility::Replacement(NodeReplacement {
        program: entry_counters(counter, None),
        counter_keyword: None,
        entry_subtype: None,
        tokens: Vec::new(),
    });
    let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    trigger.to_zone = Some(AbilityZone::Battlefield);
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceChosenXAtLeast { minimum: 5 });
    let player = reg(0, ValueType::Player);
    let count = reg(1, ValueType::Int);
    let draw = resolution(
        vec![player],
        Vec::new(),
        &[Capability::DrawProposal],
        vec![
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, count],
            },
            Operation::Return,
        ],
    );
    mechanic(
        Some("Ravenous"),
        vec![
            NodePart::new(entry, "keyword.ravenous.entry", "keyword.ravenous.entry"),
            NodePart::new(
                triggered(trigger, Vec::new(), draw, Vec::new(), None),
                "keyword.ravenous.draw",
                "keyword.ravenous.draw",
            ),
        ],
    )
}

/// Graft's second ability sees other creatures entering, including an
/// opponent's. Its controller may move one counter (702.58).
fn graft(count: u32) -> NodeAbility {
    let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
    trigger.to_zone = Some(AbilityZone::Battlefield);
    trigger.exclude_source = true;
    trigger.object_filter = Some(crate::TargetSpecPredicate::PermanentTypes(vec![
        crate::PermanentType::Creature,
    ]));
    let counter = CounterKind::PlusOnePlusOne;
    let movement = optional_resolution(triggered(
        trigger,
        Vec::new(),
        vizier_content_magic::counter_move_program(counter, 1),
        Vec::new(),
        None,
    ));
    mechanic(
        Some("Graft"),
        vec![
            NodePart::new(
                entry_with_counters(counter, count),
                "keyword.graft.entry",
                "keyword.graft.entry",
            ),
            NodePart::new(movement, "keyword.graft.move", "keyword.graft.move"),
        ],
    )
}

/// The ability that puts `count` counters on the permanent as it enters
/// (rule 614.1c).
fn entry_with_counters(counter: CounterKind, count: u32) -> NodeAbility {
    NodeAbility::Replacement(NodeReplacement {
        program: entry_counters(counter, Some(i64::from(count))),
        counter_keyword: crate::GrantedKeyword::from_counter(counter),
        entry_subtype: None,
        tokens: Vec::new(),
    })
}

/// "When this permanent dies": the source goes from the battlefield to a
/// graveyard (rule 700.4).
fn dies() -> crate::TriggerSpec {
    let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    trigger.from_zone = Some(AbilityZone::Battlefield);
    trigger.to_zone = Some(AbilityZone::Graveyard);
    trigger
}

/// Haunt follows the card's graveyard successor and links it to
/// the target as it moves to exile (rules 400.7 and 702.55).
fn haunt() -> NodeAbility {
    let mut death = dies();
    death.from_zone = None;
    let target = crate::ability_spec::one(crate::TargetSpecPredicate::PermanentTypes(vec![
        crate::PermanentType::Creature,
    ]));
    let ability = triggered(
        death,
        vec![target],
        vizier_content_magic::haunt_program::program(),
        Vec::new(),
        Some(vec![AbilityZone::Battlefield, AbilityZone::Stack]),
    );
    let ability = with_captures(ability, &[crate::TriggerCapture::ZoneChangeSuccessor]);
    mechanic(
        Some("Haunt"),
        vec![NodePart::new(ability, "keyword.haunt", "keyword.haunt")],
    )
}

/// Afterlife N creates a single batch of N flying Spirit tokens at resolution.
fn afterlife(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let amount = constant_amount(lowering, ability, parameters)?;
    let mut scope = super::bindings::Scope::default();
    let definition = scope.emitter.parameter(ValueType::Definition);
    let player = scope.controller();
    let count = scope.emitter.constant(i64::from(amount));
    super::operation::propose(
        &mut scope,
        ProposalKind::CreateToken,
        Capability::CreateTokenProposal,
        &[definition, player, count],
    );
    let mut ability = triggered(
        dies(),
        Vec::new(),
        scope.emitter.finish(ProgramKind::TriggerResolution),
        Vec::new(),
        None,
    );
    let NodeAbility::Triggered(node) = &mut ability else {
        unreachable!("Afterlife declares a death trigger");
    };
    node.body.tokens.push(crate::compiler_afterlife::spirit());
    Ok(mechanic(
        Some("Afterlife"),
        vec![triggered_part(
            ability,
            Vec::new(),
            None,
            "keyword.afterlife",
            "keyword.afterlife",
        )],
    ))
}

/// "At the beginning of your upkeep" (rule 503.1).
fn your_upkeep() -> crate::TriggerSpec {
    let mut trigger = spec(TriggerEventKind::StepOrPhase, TriggerSubject::Any);
    trigger.step = Some(crate::TriggerStep::Upkeep);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger
}

/// Rule 702.43: modular N enters with N +1/+1 counters, and when it dies
/// its controller may put its +1/+1 counters on target artifact creature.
fn modular(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let counter = CounterKind::PlusOnePlusOne;
    let entry = match parameters {
        Parameters {
            cost: None,
            filter: None,
            amount: Some(amount),
        } if super::spent_mana::distinct_cast_colors(amount) => {
            NodeAbility::Replacement(NodeReplacement {
                program: super::replacement::entry_color_counters(counter),
                counter_keyword: crate::GrantedKeyword::from_counter(counter),
                entry_subtype: None,
                tokens: Vec::new(),
            })
        }
        other => entry_with_counters(counter, constant_amount(lowering, ability, other)?),
    };
    let source = reg(1, ValueType::Target);
    let counters = reg(3, ValueType::Int);
    let kind = reg(2, ValueType::Int);
    let program = resolution(
        vec![reg(0, ValueType::Target), source],
        Vec::new(),
        &[
            Capability::TargetValidation,
            Capability::CounterChangeProposal,
            Capability::StateQuery,
        ],
        vec![
            Operation::ValidateTarget {
                target: reg(0, ValueType::Target),
                target_spec: 1,
            },
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: counters,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![source, kind],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![reg(0, ValueType::Target), kind, counters],
            },
            Operation::Return,
        ],
    );
    let target = crate::ability_spec::one(crate::TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![
            crate::PermanentType::Artifact,
            crate::PermanentType::Creature,
        ],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: crate::TargetSpecControllerRelation::Any,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    });
    Ok(mechanic(
        Some("Modular"),
        vec![
            NodePart::new(entry, "keyword.modular.entry", "keyword.modular.entry"),
            triggered_part(
                optional_resolution(with_captures(
                    triggered(dies(), vec![target], program, Vec::new(), None),
                    &[],
                )),
                Vec::new(),
                None,
                "keyword.modular.death",
                "keyword.modular.death",
            ),
        ],
    ))
}

/// Rule 702.32: fading N enters with N fade counters, and at the beginning
/// of its controller's upkeep removes a fade counter, or is sacrificed when
/// it cannot.
fn fading(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let count = constant_amount(lowering, ability, parameters)?;
    let counter = CounterKind::Fade;
    let source = reg(0, ValueType::Target);
    let kind = reg(1, ValueType::Int);
    let held = reg(2, ValueType::Int);
    let one = reg(3, ValueType::Int);
    let has_one = reg(4, ValueType::Bool);
    let minus = reg(5, ValueType::Int);
    let program = resolution(
        vec![source],
        Vec::new(),
        &[
            Capability::CounterChangeProposal,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::SacrificeObject),
        ],
        vec![
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: held,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![source, kind],
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::CompareInt {
                out: has_one,
                left: held,
                right: one,
                comparison: IntegerComparison::GreaterThanOrEqual,
            },
            Operation::If {
                condition: has_one,
                then_operations: vec![
                    Operation::ConstInt {
                        out: minus,
                        value: -1,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::CounterChange,
                        inputs: vec![source, kind, minus],
                    },
                ],
                else_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    inputs: vec![source],
                    continuation_slot: None,
                    item_bound: 1,
                }],
            },
            Operation::Return,
        ],
    );
    Ok(mechanic(
        Some("Fading"),
        vec![
            NodePart::new(
                entry_with_counters(counter, count),
                "keyword.fading.entry",
                "keyword.fading.entry",
            ),
            triggered_part(
                with_captures(
                    triggered(your_upkeep(), Vec::new(), program, Vec::new(), None),
                    &[],
                ),
                Vec::new(),
                None,
                "keyword.fading.upkeep",
                "keyword.fading.upkeep",
            ),
        ],
    ))
}

/// Amplify replaces entry and offers a reveal scaled by its multiplier.
fn amplify(multiplier: u32) -> NodeAbility {
    let entry = NodeAbility::Replacement(NodeReplacement {
        program: crate::compiler_amplify::program(multiplier),
        counter_keyword: None,
        entry_subtype: None,
        tokens: Vec::new(),
    });
    mechanic(
        Some("Amplify"),
        vec![NodePart::new(entry, "keyword.amplify", "amplify.entry")],
    )
}

/// Rule 702.151 gives the Equipment two activations with the same
/// sorcery timing and cost. Only the attachment chooses a target.
fn reconfigure(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    if lowering.host != Some(super::context::Host::EquippedCreature) {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("equipment")));
    }
    let mut parts = Vec::new();
    if let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
        && let [ir::CostPart::Choice(options)] = cost.parts.as_slice()
        && let [mana, energy] = options.as_slice()
        && matches!(mana.parts.as_slice(), [ir::CostPart::Mana(_)])
        && matches!(energy.parts.as_slice(), [ir::CostPart::Energy(_)])
    {
        // As with other activation alternatives that change the mana
        // component, each option has a separate, fully determined cost.
        let activations = lowering.field("cost", |lowering| {
            lowering.each("Choice", options, super::activation::lower_cost)
        })?;
        for activation in activations {
            parts.extend(reconfigure_pair(activation));
        }
    } else {
        let mut activation = super::activation::empty();
        activation.mana_cost = Some(super::mechanic_cast::declared_cost(
            lowering, ability, parameters,
        )?);
        parts.extend(reconfigure_pair(activation));
    }
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Reconfigure",
        listed: false,
        declaration: None,
        catalog: None,
        parts,
    })))
}

fn reconfigure_pair(mut activation: super::activation::NodeActivation) -> [NodePart; 2] {
    activation.timing = crate::ActivationTiming::Sorcery;
    let part = |body, mechanic| {
        NodePart::new(
            NodeAbility::Activated(super::NodeActivated {
                activation: activation.clone(),
                body,
                mana_ability: false,
                keyword: None,
                equip: false,
            }),
            "keyword.reconfigure",
            mechanic,
        )
    };
    let mut attach = NodeBody::from_program(super::attachment::attach_program());
    attach.targets.push(super::attachment::equip_target());
    [
        part(attach, "attachment.reconfigure_attach"),
        part(
            NodeBody::from_program(crate::compiler_reconfigure::lower_detach()),
            "attachment.reconfigure_detach",
        ),
    ]
}

/// The mana an upkeep or activation cost names when it is only mana.
fn mana_only(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
) -> Result<crate::ManaCostExpr, super::context::Refused> {
    let activation = lowering.field("cost", |lowering| {
        super::activation::lower_cost(lowering, cost)
    })?;
    Ok(match activation {
        super::activation::NodeActivation {
            mana_cost: Some(mana),
            taps_source: false,
            untaps_source: false,
            source_disposition: crate::ActivationSourceDisposition::None,
            source_counter_cost: None,
            ref additional_costs,
            ..
        } if additional_costs.is_empty()
            && !mana.symbols.contains(&crate::ManaSymbol::Variable) =>
        {
            mana
        }
        super::activation::NodeActivation { .. } => {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("keyword cost that is not a fixed amount of mana"),
            ));
        }
    })
}

/// Rules 702.30 and 702.24: the trigger's program sacrifices its source;
/// the payment on the trigger decides whether it runs.
fn sacrifice_source() -> Program {
    let source = reg(0, ValueType::Target);
    resolution(
        vec![source],
        Vec::new(),
        &[
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::SacrificeObject),
        ],
        vec![
            Operation::ValidateTarget {
                target: source,
                target_spec: vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs: vec![source],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    )
}

/// Rule 702.30: echo — at the beginning of the upkeep after the permanent
/// came under its controller's control, that player sacrifices it unless
/// they pay the echo cost. The payment contract also supports a fixed
/// nonrandom discard or a fixed choice of controlled permanents.
fn echo(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword parameter")));
    };
    let payment = match cost.parts.as_slice() {
        [
            ir::CostPart::Discard {
                count: ir::Expr::Constant(count),
                filter: ir::ObjectFilter::Any,
                random: false,
            },
        ] => {
            let count = u16::try_from(*count)
                .ok()
                .filter(|n| *n > 0 && *n <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                .ok_or_else(|| {
                    lowering.refuse(TYPE, ability, NodeCapability::Slot("echo discard count"))
                })?;
            crate::ResolutionPaymentCostSpec::DiscardCards { count }
        }
        [part @ ir::CostPart::Sacrifice { objects, choose }] => lowering
            .field("cost", |lowering| {
                super::cost::resolution_sacrifice(lowering, part, objects, choose.as_ref())
            })?,
        _ => crate::ResolutionPaymentCostSpec::Fixed(mana_only(lowering, ability, cost)?),
    };
    let mut trigger = your_upkeep();
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceControlledSincePreviousUpkeep);
    trigger.resolution_payment = Some(crate::ResolutionPaymentSpec {
        cost: payment,
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Declined,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    let program = sacrifice_source();
    Ok(mechanic(
        Some("Echo"),
        vec![triggered_part(
            triggered(trigger, Vec::new(), program, Vec::new(), None),
            Vec::new(),
            None,
            "keyword.echo",
            "echo.pay_or_sacrifice",
        )],
    ))
}

/// The age counter a cumulative upkeep trigger puts on its source before
/// the payment is offered (rule 702.24a).
fn age_counter() -> Program {
    change_counter(CounterKind::Age, 1)
}

pub(super) fn change_counter(counter: CounterKind, amount: i64) -> Program {
    let source = reg(0, ValueType::Target);
    let delta = reg(1, ValueType::Int);
    let kind = reg(2, ValueType::Int);
    resolution(
        vec![source],
        Vec::new(),
        &[Capability::CounterChangeProposal],
        vec![
            Operation::ConstInt {
                out: delta,
                value: amount,
            },
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag(),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, kind, delta],
            },
            Operation::Return,
        ],
    )
}

/// Vanishing without a number has both triggers, but no replacement (702.63).
fn vanishing(count: Option<u32>) -> NodeAbility {
    let mut parts = Vec::new();
    let counter = CounterKind::Time;
    if let Some(count) = count {
        let id = "counter.entry_time_counters";
        parts.push(NodePart::new(entry_with_counters(counter, count), id, id));
    }
    let mut upkeep = your_upkeep();
    upkeep.intervening_condition = Some(TriggerConditionSpec::All(vec![
        crate::EffectCondition::SourceCounterCountAfterChangeAtLeast {
            counter,
            change: 0,
            threshold: 1,
        },
    ]));
    let mut last = spec(
        TriggerEventKind::LastCounterRemoved(counter),
        TriggerSubject::Source,
    );
    last.controller_scope = TriggerControllerScope::SourceController;
    for (event, program, id) in [
        (
            upkeep,
            change_counter(counter, -1),
            "trigger.upkeep_remove_time_counter",
        ),
        (
            last,
            crate::compiler_effects::source_sacrifice_program(ProgramKind::TriggerResolution),
            "trigger.last_time_counter_sacrifice",
        ),
    ] {
        parts.push(NodePart::new(
            triggered(event, Vec::new(), program, Vec::new(), None),
            id,
            id,
        ));
    }
    mechanic(Some("Vanishing"), parts)
}

/// Rule 702.123: fabricate N — when the permanent enters, its controller
/// puts N +1/+1 counters on it or creates N 1/1 Servo artifact creature
/// tokens. The program is the content crate's; the body carries the Servo
/// definition directly to the catalog.
fn fabricate(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let amount = i64::from(constant_amount(lowering, ability, parameters)?);
    let Some(program) = vizier_content_magic::fabricate_program::program(amount) else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword amount")));
    };
    let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    trigger.to_zone = Some(AbilityZone::Battlefield);
    let servo = crate::TokenSpec {
        transform_into: None,
        entry_mode: crate::TokenEntryMode::Standard,
        name: "Servo Token".to_owned(),
        mana_cost: None,
        copy_target: false,
        colors: Vec::new(),
        supertypes: Vec::new(),
        permanent_types: vec![
            crate::PermanentType::Artifact,
            crate::PermanentType::Creature,
        ],
        subtypes: vec!["Servo".to_owned()],
        power: 1,
        toughness: 1,
        loyalty: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        abilities_as_sentence: false,
        ability_identities: std::collections::BTreeMap::default(),
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
        named_card: false,
        size_at_creation: [false; 2],
    };
    let mut triggered = triggered(trigger, Vec::new(), program, Vec::new(), None);
    let NodeAbility::Triggered(node) = &mut triggered else {
        unreachable!("fabricate declares a triggered ability");
    };
    node.body.tokens.push(servo);
    Ok(mechanic(
        Some("Fabricate"),
        vec![triggered_part(
            triggered,
            Vec::new(),
            None,
            "keyword.fabricate",
            "keyword.fabricate",
        )],
    ))
}

/// Rule 702.24: cumulative upkeep — at the beginning of its controller's
/// upkeep, an age counter goes on the permanent, then it is sacrificed
/// unless its controller pays the upkeep cost for each age counter. A cost
/// of mana, life, or source counter placement lowers; another cost is refused.
fn cumulative_upkeep(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    use crate::ResolutionPaymentCostSpec::{
        PerSourceCounter, PerSourceCounterAndLife, PerSourceCounterLife, PerSourceCounterPlacement,
    };
    let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword parameter")));
    };
    if let [ir::CostPart::PlayerAction { player, body }] = cost.parts.as_slice() {
        return upkeep_action::lower(lowering, ability, player, body);
    }
    if let [
        ir::CostPart::Discard {
            count: ir::Expr::Constant(count),
            filter,
            random: false,
        },
    ] = cost.parts.as_slice()
    {
        return upkeep_action::cards(lowering, *count, upkeep_action::Cards::Discard(filter));
    }
    if let [
        ir::CostPart::Draw {
            count: ir::Expr::Constant(count),
        },
    ] = cost.parts.as_slice()
    {
        return upkeep_action::cards(lowering, *count, upkeep_action::Cards::Draw);
    }
    // This payment contract selects exactly one controlled permanent per age
    // counter. It cannot represent a multiplier or a non-battlefield pool.
    if let [part @ ir::CostPart::Sacrifice { objects, choose }] = cost.parts.as_slice() {
        let mut payment =
            super::cost::resolution_sacrifice(lowering, part, objects, choose.as_ref())?;
        let crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
            selection,
            minimum,
            maximum,
            exact_source_counter,
            ..
        } = &mut payment
        else {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Slot("upkeep sacrifice payment"),
            ));
        };
        if *minimum != 1
            || *maximum != 1
            || !matches!(
                selection.permanent_types.as_slice(),
                [crate::PermanentType::Land | crate::PermanentType::Creature]
            )
            || !selection.required_subtypes.is_empty()
            || selection.object.is_some()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine(
                    "upkeep sacrifice per age counter of anything but one land or creature",
                ),
            ));
        }
        *minimum = 0;
        *maximum = vizier_rules::MAXIMUM_BOUNDED_ITEMS;
        *exact_source_counter = Some(CounterKind::Age);
        let mut trigger = your_upkeep();
        trigger.resolution_payment = Some(crate::ResolutionPaymentSpec {
            cost: payment,
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: vec![EffectSpec::ChangeSourceCounters {
                counter: CounterKind::Age,
                amount: crate::ResolutionNumberExpression::Constant(1),
                maximum: None,
            }],
            alternate_effects: vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
        });
        let empty = resolution(Vec::new(), Vec::new(), &[], vec![Operation::Return]);
        let mut node = triggered(trigger, Vec::new(), empty, Vec::new(), None);
        let NodeAbility::Triggered(triggered) = &mut node else {
            unreachable!()
        };
        triggered.body.payment_alternate = Some(sacrifice_source());
        // The two names say "land" but also serve a creature. Published
        // packs and the ID ledger hold them, so a new name needs new packs.
        let mut part = triggered_part(
            node,
            Vec::new(),
            None,
            "keyword.cumulative_upkeep_sacrifice_land",
            "upkeep.cumulative_sacrifice_land_payment",
        );
        part.preparation = Some(age_counter());
        return Ok(mechanic(Some("Cumulative upkeep"), vec![part]));
    }
    let counter = CounterKind::Age;
    let (payment, syntax_form, mechanic_id) = match cost.parts.as_slice() {
        [ir::CostPart::Life(ir::Expr::Constant(amount))] => {
            let amount = u16::try_from(*amount)
                .ok()
                .filter(|amount| *amount > 0)
                .ok_or_else(|| {
                    lowering.refuse(TYPE, ability, NodeCapability::Slot("upkeep life"))
                })?;
            (
                PerSourceCounterLife { counter, amount },
                "keyword.cumulative_upkeep_life",
                "upkeep.cumulative_life_payment",
            )
        }
        [
            ir::CostPart::Mana(symbols),
            ir::CostPart::Life(ir::Expr::Constant(life)),
        ]
        | [
            ir::CostPart::Life(ir::Expr::Constant(life)),
            ir::CostPart::Mana(symbols),
        ] => {
            let life = u16::try_from(*life)
                .ok()
                .filter(|amount| *amount > 0)
                .ok_or_else(|| {
                    lowering.refuse(TYPE, ability, NodeCapability::Slot("upkeep life"))
                })?;
            let mana = ir::Cost {
                parts: vec![ir::CostPart::Mana(symbols.clone())],
            };
            (
                PerSourceCounterAndLife {
                    cost: mana_only(lowering, ability, &mana)?,
                    counter,
                    life,
                },
                "keyword.cumulative_upkeep",
                "upkeep.cumulative_payment",
            )
        }
        [ir::CostPart::PutCounters(placements)] => {
            let [
                ir::CounterPlacement {
                    recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
                    kind,
                    amount: ir::Expr::Constant(amount),
                    selection: None,
                },
            ] = placements.as_slice()
            else {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Engine("upkeep counters anywhere but on the source"),
                ));
            };
            let amount = u16::try_from(*amount)
                .ok()
                .filter(|amount| *amount > 0)
                .ok_or_else(|| {
                    lowering.refuse(
                        TYPE,
                        ability,
                        NodeCapability::Engine("upkeep counters anywhere but on the source"),
                    )
                })?;
            let placed_counter = super::vocabulary::counter_kind(lowering, kind)?;
            (
                PerSourceCounterPlacement {
                    counter,
                    placed_counter,
                    amount,
                },
                "keyword.cumulative_upkeep",
                "upkeep.cumulative_payment",
            )
        }
        _ => (
            PerSourceCounter {
                cost: mana_only(lowering, ability, cost)?,
                counter,
            },
            "keyword.cumulative_upkeep",
            "upkeep.cumulative_payment",
        ),
    };
    let mut trigger = your_upkeep();
    trigger.resolution_payment = Some(crate::ResolutionPaymentSpec {
        cost: payment,
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Declined,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: vec![EffectSpec::ChangeSourceCounters {
            counter,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }],
        alternate_effects: Vec::new(),
    });
    let mut part = triggered_part(
        triggered(trigger, Vec::new(), sacrifice_source(), Vec::new(), None),
        vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
        None,
        syntax_form,
        mechanic_id,
    );
    part.preparation = Some(age_counter());
    Ok(mechanic(Some("Cumulative upkeep"), vec![part]))
}

/// The pump a triggered mechanic creates: +N/+N until end of turn for the
/// object the program captures first (rule 611.2a). The captured object is
/// the source for bushido and the lone attacker for exalted.
fn pump(
    amount: i64,
    parameters: Vec<Register>,
    object: CaptureSpec,
    first: Vec<Operation>,
    captured: Register,
) -> (Program, Vec<Program>) {
    let power = reg(2, ValueType::Int);
    let toughness = reg(3, ValueType::Int);
    let duration = reg(4, ValueType::Duration);
    let ability = reg(1, ValueType::Ability);
    let chosen = |tag| CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    };
    let capture_specs = vec![object, chosen(1), chosen(2)];
    let mut operations = first;
    operations.extend([
        Operation::ConstInt {
            out: power,
            value: amount,
        },
        Operation::ConstInt {
            out: toughness,
            value: amount,
        },
        Operation::Capture {
            capture_tag: 0,
            value: captured,
        },
        Operation::Capture {
            capture_tag: 1,
            value: power,
        },
        Operation::Capture {
            capture_tag: 2,
            value: toughness,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    let contribution = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: capture_specs.clone(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: reg(0, ValueType::Int),
                capture_tag: 1,
            },
            Operation::LoadCapture {
                out: reg(1, ValueType::Int),
                capture_tag: 2,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                inputs: vec![reg(0, ValueType::Int), reg(1, ValueType::Int)],
            },
            Operation::Return,
        ],
    };
    let program = resolution(
        parameters,
        capture_specs,
        &[Capability::CoreAction(ActionKind::CreateContinuousEffect)],
        operations,
    );
    (program, vec![contribution])
}

/// Rule 702.45: bushido N — whenever the creature blocks or becomes
/// blocked, it gets +N/+N until end of turn.
fn bushido(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let number = amount::keyword_number(lowering, ability, parameters)?;
    let mut trigger = spec(TriggerEventKind::BecomesBlocking, TriggerSubject::Source);
    trigger.additional_events = vec![TriggerEventKind::BecomesBlocked];
    let (program, continuous, id) = match number {
        amount::Amount::Printed(value) => {
            let source = reg(0, ValueType::Object);
            let (program, continuous) = pump(
                i64::from(value),
                vec![source, reg(1, ValueType::Ability)],
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::SourceAtCreation,
                    value_type: ValueType::Object,
                },
                Vec::new(),
                source,
            );
            (program, continuous, "keyword.bushido")
        }
        amount::Amount::Read(_) => {
            let (program, continuous) = read_bushido(lowering, number)?;
            (program, continuous, "keyword.bushido.read")
        }
    };
    Ok(mechanic(
        Some("Bushido"),
        vec![triggered_part(
            triggered(trigger, Vec::new(), program, continuous, None),
            Vec::new(),
            None,
            "keyword.bushido",
            id,
        )],
    ))
}

/// Bushido whose N the card defines: the source gets +N/+N with the N that
/// the resolving ability reads (rule 608.2h).
fn read_bushido(
    lowering: &mut Lowering,
    number: amount::Amount<'_>,
) -> Lowered<(Program, Vec<Program>)> {
    let mut scope = amount::triggered_scope();
    let source = scope.emitter.parameter(ValueType::Object);
    let ability = scope.ability();
    let value = number.emit(lowering, &mut scope)?;
    scope.emitter.capture(CaptureSpec {
        tag: 0,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: 0,
        value: source,
    });
    for capture_tag in [1, 2] {
        scope.emitter.capture(CaptureSpec {
            tag: capture_tag,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        });
        scope
            .emitter
            .push(Operation::Capture { capture_tag, value });
    }
    let duration = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration,
        value: DurationKind::UntilEndOfTurn,
    });
    super::operation::apply(
        &mut scope,
        ActionKind::CreateContinuousEffect,
        vec![ability, duration],
        1,
    );
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    let (_, continuous) = pump(
        0,
        Vec::new(),
        CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        },
        Vec::new(),
        reg(0, ValueType::Object),
    );
    Ok((program, continuous))
}

/// Rule 702.83: exalted — whenever a creature you control attacks alone,
/// that creature gets +1/+1 until end of turn.
fn exalted(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    Ok(exalted_ability())
}

pub(super) fn exalted_ability() -> NodeAbility {
    let mut trigger = spec(
        TriggerEventKind::AttackersDeclared,
        TriggerSubject::LoneAttacker,
    );
    trigger.controller_scope = TriggerControllerScope::SourceController;
    let attacker = reg(5, ValueType::Object);
    let locked = reg(0, ValueType::Target);
    let (program, continuous) = pump(
        1,
        vec![attacker, reg(1, ValueType::Ability)],
        CaptureSpec {
            tag: 0,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        vec![Operation::AsTarget {
            out: locked,
            input: attacker,
        }],
        locked,
    );
    mechanic(
        Some("Exalted"),
        vec![triggered_part(
            triggered(trigger, Vec::new(), program, continuous, None),
            Vec::new(),
            None,
            "keyword.exalted",
            "keyword.exalted",
        )],
    )
}

/// Rule 702.144a: demonstrate. When the spell is cast, its controller may
/// copy it; if they do, an opponent copies it too.
pub(super) fn demonstrate() -> NodeAbility {
    let spell = reg(0, ValueType::Object);
    let program = resolution(
        vec![spell],
        Vec::new(),
        &[
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::DemonstrateCopy),
        ],
        vec![
            Operation::ApplyAction {
                kind: ActionKind::DemonstrateCopy,
                inputs: vec![spell],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    );
    let mut trigger = spec(TriggerEventKind::SpellCast, TriggerSubject::Source);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    mechanic(
        Some("Demonstrate"),
        vec![triggered_part(
            optional_resolution(triggered(
                trigger,
                Vec::new(),
                program,
                Vec::new(),
                Some(vec![AbilityZone::Stack]),
            )),
            Vec::new(),
            None,
            "keyword.demonstrate",
            "keyword.demonstrate",
        )],
    )
}

/// A copy of the spell that cast it, as the casting trigger resolves.
fn copy_program(count: Option<i64>) -> Program {
    let spell = reg(0, ValueType::Object);
    let (parameters, copies, mut operations) = match count {
        None => (
            vec![spell, reg(1, ValueType::Int)],
            reg(1, ValueType::Int),
            Vec::new(),
        ),
        Some(count) => (
            vec![spell],
            reg(1, ValueType::Int),
            vec![Operation::ConstInt {
                out: reg(1, ValueType::Int),
                value: count,
            }],
        ),
    };
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::CopyStackObject,
            inputs: vec![spell, copies],
            continuation_slot: Some(0),
            item_bound: 1024,
        },
        Operation::Return,
    ]);
    resolution(
        parameters,
        Vec::new(),
        &[
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::CopyStackObject),
        ],
        operations,
    )
}

/// Rule 702.153: casualty N — when the spell is cast, if its controller
/// sacrificed a creature with power N or greater as an additional cost,
/// they may copy it.
fn casualty(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let power = constant_amount(lowering, ability, parameters)?;
    if lowering.repeated_casualty {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("several casualty instances"),
        ));
    }
    let power = u16::try_from(power)
        .map_err(|_| lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword amount")))?;
    let mut trigger = spec(TriggerEventKind::SpellCast, TriggerSubject::Source);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceCasualtyPaid(power));
    Ok(mechanic(
        None,
        vec![triggered_part(
            triggered(
                trigger,
                Vec::new(),
                copy_program(Some(1)),
                Vec::new(),
                Some(vec![AbilityZone::Stack]),
            ),
            Vec::new(),
            None,
            "keyword.casualty",
            "keyword.casualty",
        )],
    ))
}

/// The typed mechanic includes the copy's nonlegendary and loyalty-X
/// modifications; the cast election supplies the same X (rule 702.153).
fn casualty_loyalty_x(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    if lowering.repeated_casualty {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("several casualty instances"),
        ));
    }
    let mut trigger = spec(TriggerEventKind::SpellCast, TriggerSubject::Source);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceCasualtyVariablePaid);
    Ok(mechanic(
        None,
        vec![triggered_part(
            triggered(
                trigger,
                Vec::new(),
                vizier_content_magic::casualty::copy_with_loyalty_x_program(),
                Vec::new(),
                Some(vec![AbilityZone::Stack]),
            ),
            Vec::new(),
            None,
            "keyword.casualty",
            "keyword.casualty",
        )],
    ))
}

/// Rule 702.79 (persist) and 702.93 (undying): when the creature dies, if
/// it had no counters of the kind, return it to the battlefield under its
/// owner's control with one such counter on it.
fn counter_return(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    counter: CounterKind,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let persist = counter == CounterKind::MinusOneMinusOne;
    let mut trigger = dies();
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceHasNoCounter { counter });
    if !persist {
        trigger.object_filter = Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Creature,
        ]));
    }
    let dead = reg(0, ValueType::Object);
    let owner = reg(4, ValueType::Player);
    let graveyard = reg(5, ValueType::Region);
    let in_graveyard = reg(6, ValueType::Bool);
    let target = reg(3, ValueType::Target);
    let battlefield = reg(7, ValueType::Region);
    let (zero, no, kind, one, yes) = (
        reg(8, ValueType::Int),
        reg(9, ValueType::Bool),
        reg(10, ValueType::Int),
        reg(11, ValueType::Int),
        reg(12, ValueType::Bool),
    );
    let program = resolution(
        vec![dead, reg(1, ValueType::Player), reg(2, ValueType::Ability)],
        Vec::new(),
        &[
            Capability::ZoneMoveProposal,
            Capability::CounterChangeProposal,
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CounteredObjectRelocation),
        ],
        vec![
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![dead],
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(owner),
            },
            Operation::Query {
                out: in_graveyard,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![dead, graveyard],
            },
            Operation::If {
                condition: in_graveyard,
                then_operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: dead,
                    },
                    Operation::ResolveRegion {
                        out: battlefield,
                        kind: RegionKind::Battlefield,
                        owner: None,
                    },
                    Operation::ConstInt {
                        out: zero,
                        value: 0,
                    },
                    Operation::ConstBool {
                        out: no,
                        value: false,
                    },
                    Operation::ConstInt {
                        out: kind,
                        value: counter.runtime_tag(),
                    },
                    Operation::ConstInt { out: one, value: 1 },
                    Operation::ConstBool {
                        out: yes,
                        value: true,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CounteredObjectRelocation,
                        inputs: vec![
                            target,
                            battlefield,
                            owner,
                            reg(2, ValueType::Ability),
                            zero,
                            no,
                            no,
                            kind,
                            one,
                            yes,
                        ],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    );
    let (name, id) = if persist {
        ("Persist", "keyword.persist")
    } else {
        ("Undying", "keyword.undying")
    };
    Ok(mechanic(
        persist.then_some(name),
        vec![triggered_part(
            with_captures(
                triggered(trigger, Vec::new(), program, Vec::new(), None),
                &[crate::TriggerCapture::ZoneChangeSuccessor],
            ),
            Vec::new(),
            None,
            id,
            id,
        )],
    ))
}

/// Rule 702.46: soulshift N — when the creature dies, its controller may
/// return target Spirit card with mana value N or less from their
/// graveyard to their hand.
fn soulshift(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let number = amount::keyword_number(lowering, ability, parameters)?;
    let target = reg(0, ValueType::Target);
    let chooser = reg(1, ValueType::Player);
    let owner = reg(2, ValueType::Player);
    let hand = reg(3, ValueType::Region);
    let program = resolution(
        vec![target, chooser],
        Vec::new(),
        &[
            Capability::TargetValidation,
            Capability::PlayerDecision,
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::MayMoveObject),
        ],
        vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: vec![target],
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(owner),
            },
            Operation::ApplyAction {
                kind: ActionKind::MayMoveObject,
                inputs: vec![chooser, target, hand, owner],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    );
    let announced = crate::ability_spec::one(soulshift_target(lowering, number)?);
    let id = match number {
        amount::Amount::Printed(_) => "keyword.soulshift",
        amount::Amount::Read(_) => "keyword.soulshift.read",
    };
    Ok(mechanic(
        Some("Soulshift"),
        vec![triggered_part(
            triggered(dies(), vec![announced], program, Vec::new(), None),
            Vec::new(),
            None,
            "keyword.soulshift",
            id,
        )],
    ))
}

/// A Spirit card in your graveyard with mana value N or less. An N that the
/// card defines is counted as the target is chosen and as it is checked
/// again (rules 601.2c and 608.2b).
fn soulshift_target(
    lowering: &mut Lowering,
    number: amount::Amount<'_>,
) -> Lowered<crate::TargetSpecPredicate> {
    let value = match number {
        amount::Amount::Printed(maximum_mana_value) => {
            return Ok(
                crate::TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
                    zone: AbilityZone::Graveyard,
                    card_types: crate::BoundedZoneCardTypes::Any,
                    required_subtypes: vec!["Spirit".to_owned()],
                    maximum_mana_value,
                },
            );
        }
        amount::Amount::Read(value) => value,
    };
    let filter = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Spirit),
        ir::ObjectFilter::Property {
            property: ir::Property::ManaValue,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: value.clone(),
            },
        },
    ]);
    let reads = super::filter::Reads {
        zone: true,
        source: true,
        target: true,
        ..super::filter::Reads::default()
    };
    let mut scope = amount::triggered_scope();
    let lowered = lowering.field("amount", |lowering| {
        super::filter::lower_target_reading(lowering, &mut scope, reads, &filter)
    })?;
    super::targets::matching(
        vizier_content_magic::TargetObjectDomain::ControllerGraveyard,
        lowered,
    )
    .map(|(_, predicate)| predicate)
    .ok_or_else(|| {
        lowering.refuse(
            "Expr",
            value,
            NodeCapability::Engine("computed bound that a target cannot read"),
        )
    })
}

/// Rule 702.100: evolve — whenever a creature enters under your control, if
/// its power or toughness is greater than this creature's, put a +1/+1
/// counter on this creature.
fn evolve(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let mut trigger = spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
    trigger.to_zone = Some(AbilityZone::Battlefield);
    trigger.object_filter = Some(crate::TargetSpecPredicate::PermanentTypes(vec![
        crate::PermanentType::Creature,
    ]));
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.exclude_source = true;
    trigger.intervening_condition =
        Some(TriggerConditionSpec::EnteringCreatureGreaterPowerOrToughness);
    let source = reg(0, ValueType::Target);
    let (amount, kind) = (reg(1, ValueType::Int), reg(2, ValueType::Int));
    let program = resolution(
        vec![source],
        Vec::new(),
        &[Capability::CounterChangeProposal],
        vec![
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ConstInt {
                out: kind,
                value: CounterKind::PlusOnePlusOne.runtime_tag(),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, kind, amount],
            },
            Operation::Return,
        ],
    );
    Ok(mechanic(
        Some("Evolve"),
        vec![triggered_part(
            triggered(trigger, Vec::new(), program, Vec::new(), None),
            Vec::new(),
            None,
            "keyword.evolve",
            "keyword.evolve",
        )],
    ))
}

/// Double team, a digital mechanic: whenever the creature attacks, its
/// controller conjures a duplicate of it into their hand, then both cards
/// perpetually lose double team. The action does nothing for a token.
fn double_team() -> NodeAbility {
    let program = resolution(
        Vec::new(),
        Vec::new(),
        &[Capability::CoreAction(ActionKind::DoubleTeam)],
        vec![
            Operation::ApplyAction {
                kind: ActionKind::DoubleTeam,
                inputs: Vec::new(),
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    );
    mechanic(
        None,
        vec![triggered_part(
            triggered(
                spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source),
                Vec::new(),
                program,
                Vec::new(),
                None,
            ),
            Vec::new(),
            None,
            "keyword.double_team",
            "keyword.double_team",
        )],
    )
}

/// Rule 702.112: renown N — when the creature deals combat damage to a
/// player, if it is not renowned, put N +1/+1 counters on it and it
/// becomes renowned.
fn renown(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let amount = constant_amount(lowering, ability, parameters)?;
    let mut trigger = spec(TriggerEventKind::Damage, TriggerSubject::SourceCombatDamage);
    trigger.object_filter = Some(crate::TargetSpecPredicate::Player);
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceNotRenowned);
    let source = reg(0, ValueType::Target);
    let quantity = reg(2, ValueType::Int);
    let program = resolution(
        vec![source, reg(1, ValueType::Player)],
        Vec::new(),
        &[
            Capability::CounterChangeProposal,
            Capability::CoreAction(ActionKind::Renown),
        ],
        vec![
            Operation::ConstInt {
                out: quantity,
                value: i64::from(amount),
            },
            Operation::ApplyAction {
                kind: ActionKind::Renown,
                inputs: vec![source, quantity],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    );
    Ok(mechanic(
        None,
        vec![triggered_part(
            triggered(trigger, Vec::new(), program, Vec::new(), None),
            Vec::new(),
            None,
            "keyword.renown",
            "keyword.renown",
        )],
    ))
}

/// The trigger compares the cast payment against the source's current
/// power and toughness at both checks of the intervening condition.
fn increment() -> NodeAbility {
    let mut cast = spec(TriggerEventKind::SpellCast, TriggerSubject::Any);
    cast.controller_scope = TriggerControllerScope::SourceController;
    cast.intervening_condition =
        Some(TriggerConditionSpec::SpellManaSpentGreaterThanSourcePowerOrToughness);
    let trigger = triggered(
        cast,
        Vec::new(),
        change_counter(CounterKind::PlusOnePlusOne, 1),
        Vec::new(),
        None,
    );
    let ability = with_captures(trigger, &[crate::TriggerCapture::SpellManaSpent]);
    mechanic(
        Some("Increment"),
        vec![NodePart::new(
            ability,
            "keyword.increment",
            "keyword.increment",
        )],
    )
}

#[cfg(test)]
mod echo_cost_tests {
    use super::*;

    fn ability(cost: &serde_json::Value) -> ir::Ability {
        serde_json::from_value(serde_json::json!({"kind":"Mechanic","args":{
            "mechanic":"Echo", "amount":null, "filter":null, "cost":{"parts":[cost]}
        }}))
        .unwrap()
    }

    fn lower(ability: &ir::Ability) -> Lowered<NodeAbility> {
        let ir::Ability::Mechanic {
            cost,
            amount,
            filter,
            ..
        } = ability
        else {
            panic!("mechanic")
        };
        echo(
            &mut Lowering::default(),
            ability,
            Parameters {
                cost: cost.as_ref(),
                amount: amount.as_ref(),
                filter: filter.as_ref(),
            },
        )
    }

    #[test]
    fn echo_fixed_discard_and_sacrifice_costs_preserve_payment() {
        let cases = [
            (
                serde_json::json!({"Discard":{"count":{"kind":"Constant","args":1},"filter":{"kind":"Any"},"random":false}}),
                false,
            ),
            (
                serde_json::json!({"Sacrifice":{"choose":{"Exactly":{"kind":"Constant","args":2}},"objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"CardType","args":"Land"}}}}}),
                true,
            ),
        ];
        for (cost, lands) in cases {
            let result = lower(&ability(&cost)).unwrap();
            let NodeAbility::Group(group) = result else {
                panic!("group")
            };
            let NodeAbility::Triggered(trigger) = &group.parts[0].ability else {
                panic!("trigger")
            };
            let payment = trigger.trigger.spec.resolution_payment.as_ref().unwrap();
            assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
            assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
            if lands {
                assert!(
                    matches!(&payment.cost, crate::ResolutionPaymentCostSpec::MoveSelectedPermanents { selection, minimum: 2, maximum: 2, mandatory: false, .. } if selection.permanent_types == [crate::PermanentType::Land] && selection.controller == Some(crate::TriggerPlayer::AbilityController))
                );
            } else {
                assert!(matches!(
                    &payment.cost,
                    crate::ResolutionPaymentCostSpec::DiscardCards { count: 1 }
                ));
            }
            assert!(trigger.body.program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    ..
                }
            )));
        }
    }

    #[test]
    fn echo_refuses_random_discard_and_inexact_sacrifice() {
        let random = ability(
            &serde_json::json!({"Discard":{"count":{"kind":"Constant","args":1},"filter":{"kind":"Any"},"random":true}}),
        );
        assert!(lower(&random).is_err());
        let inexact = ability(
            &serde_json::json!({"Sacrifice":{"choose":{"UpTo":{"kind":"Constant","args":2}},"objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"CardType","args":"Land"}}}}}),
        );
        assert!(lower(&inexact).is_err());
    }
}
