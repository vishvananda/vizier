//! Aura host restrictions and operations on the attached permanent.

use crate::compiler::oracle_grammar::lowering::added_creature_type_name;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType, SuperType},
};

use crate::ability_spec::static_effect_ast;
use crate::compiler_static::attached_selector;
use crate::source::NormalizedFace;
use crate::{
    EffectRecipient, EffectSpec, PermanentType, TargetSpecControllerRelation, TargetSpecPredicate,
    UntapRestrictionSubject,
};

use super::keywords;
use super::lowering::{Lowered, is_source_entry, qualified_aura_host::QualifiedHost};

#[path = "compiler_oracle_grammar_aura_static_changes.rs"]
mod static_changes;
pub(super) use static_changes::{control_and_evasion, split_static};
#[path = "compiler_oracle_grammar_aura_ignore.rs"]
mod ignore;
pub(super) use ignore::pay_to_ignore;

#[derive(Clone, Copy)]
pub(super) enum Host {
    Creature,
    GraveyardCreature,
    Land,
    Artifact,
    Enchantment,
    ControlledCreature,
    ControlledCreatureOrPlaneswalker,
    ControlledLand,
    ControlledBasicLand,
    ControlledArtifact,
    ArtifactOrCreature,
    ArtifactOrLand,
    CreatureOrVehicle,
    CreatureOrPlaneswalkerOrClue,
    Permanent,
    Player,
    Qualified(QualifiedHost),
}

pub(super) fn face_host(
    face: &NormalizedFace,
    abilities: &[ir::Ability],
) -> Result<Option<Host>, (usize, &'static str)> {
    let enchantment = face
        .type_line
        .card_types
        .iter()
        .any(|kind| kind == "Enchantment");
    let aura = enchantment && face.type_line.subtypes.iter().any(|kind| kind == "Aura");
    let bestow = abilities.iter().position(super::casting::is_bestow);
    if let Some(index) = bestow
        && (!enchantment
            || aura
            || !face
                .type_line
                .card_types
                .iter()
                .any(|kind| kind == "Creature"))
    {
        return Err((index, "Bestow requires an enchantment creature face"));
    }
    let mut declarations = abilities
        .iter()
        .enumerate()
        .filter_map(|(index, ability)| enchant_hosts(ability).map(|hosts| (index, hosts)));
    let first = declarations.next();
    if let Some((index, _)) = declarations.next() {
        return Err((index, "multiple Enchant AST abilities"));
    }
    match (aura, first) {
        (true, Some((_, hosts))) => Ok(Host::from_ast(hosts)),
        (true, None) => Err((0, "Aura has no Enchant AST ability")),
        (false, Some((index, _))) => Err((index, "Enchant requires an Aura face")),
        (false, None) => Ok(bestow.map(|_| Host::Creature)),
    }
}

fn enchant_hosts(ability: &ir::Ability) -> Option<&ir::EnchantHosts> {
    match ability {
        ir::Ability::WithPresentation { ability, .. } => enchant_hosts(ability),
        ir::Ability::Enchant { hosts } => Some(hosts),
        _ => None,
    }
}

impl Host {
    fn from_ast(hosts: &ir::EnchantHosts) -> Option<Self> {
        Self::ordinary(hosts).or_else(|| QualifiedHost::from_ast(hosts).map(Self::Qualified))
    }

    fn ordinary(hosts: &ir::EnchantHosts) -> Option<Self> {
        use ir::ObjectFilter;
        match hosts {
            ir::EnchantHosts::GraveyardCards {
                filter: ir::ObjectFilter::CardType(CardType::Creature),
                owners: ir::PlayerSet::All,
            } => Some(Self::GraveyardCreature),
            ir::EnchantHosts::Players(ir::PlayerSet::All) => Some(Self::Player),
            ir::EnchantHosts::Permanents(filter) => match filter {
                ObjectFilter::Any => Some(Self::Permanent),
                ObjectFilter::CardType(CardType::Creature) => Some(Self::Creature),
                ObjectFilter::CardType(CardType::Land) => Some(Self::Land),
                ObjectFilter::CardType(CardType::Artifact) => Some(Self::Artifact),
                ObjectFilter::CardType(CardType::Enchantment) => Some(Self::Enchantment),
                ObjectFilter::AnyOf(filters) => match filters.as_slice() {
                    [
                        ObjectFilter::CardType(CardType::Artifact),
                        ObjectFilter::CardType(CardType::Creature),
                    ] => Some(Self::ArtifactOrCreature),
                    [
                        ObjectFilter::CardType(CardType::Artifact),
                        ObjectFilter::CardType(CardType::Land),
                    ] => Some(Self::ArtifactOrLand),
                    [
                        ObjectFilter::CardType(CardType::Creature),
                        ObjectFilter::Subtype(SubType::Vehicle),
                    ]
                    | [
                        ObjectFilter::Subtype(SubType::Vehicle),
                        ObjectFilter::CardType(CardType::Creature),
                    ] => Some(Self::CreatureOrVehicle),
                    [
                        ObjectFilter::Subtype(SubType::Clue),
                        ObjectFilter::CardType(CardType::Creature),
                        ObjectFilter::CardType(CardType::Planeswalker),
                    ] => Some(Self::CreatureOrPlaneswalkerOrClue),
                    _ => None,
                },
                ObjectFilter::AllOf(filters)
                    if filters.len() == 3
                        && filters
                            .iter()
                            .any(|f| matches!(f, ObjectFilter::CardType(CardType::Land)))
                        && filters
                            .iter()
                            .any(|f| matches!(f, ObjectFilter::Supertype(SuperType::Basic)))
                        && filters.iter().any(|f| {
                            matches!(
                                f,
                                ObjectFilter::ControlledBy(ir::PlayerSet::One(
                                    ir::PlayerRef::AbilityController
                                ))
                            )
                        }) =>
                {
                    Some(Self::ControlledBasicLand)
                }
                ObjectFilter::AllOf(filters) => {
                    let [
                        types,
                        ObjectFilter::ControlledBy(ir::PlayerSet::One(
                            ir::PlayerRef::AbilityController,
                        )),
                    ] = filters.as_slice()
                    else {
                        return None;
                    };
                    match types {
                        ObjectFilter::CardType(CardType::Creature) => {
                            Some(Self::ControlledCreature)
                        }
                        ObjectFilter::CardType(CardType::Land) => Some(Self::ControlledLand),
                        ObjectFilter::CardType(CardType::Artifact) => {
                            Some(Self::ControlledArtifact)
                        }
                        ObjectFilter::AnyOf(types)
                            if matches!(
                                types.as_slice(),
                                [
                                    ObjectFilter::CardType(CardType::Creature),
                                    ObjectFilter::CardType(CardType::Planeswalker)
                                ] | [
                                    ObjectFilter::CardType(CardType::Planeswalker),
                                    ObjectFilter::CardType(CardType::Creature)
                                ]
                            ) =>
                        {
                            Some(Self::ControlledCreatureOrPlaneswalker)
                        }
                        _ => None,
                    }
                }
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn attachment(self) -> Lowered {
        use PermanentType::{Artifact, Creature, Enchantment, Land};
        use TargetSpecPredicate::{PermanentTypes, SourceControllerPermanentTypes};
        let (target, syntax) = match self {
            Self::GraveyardCreature => {
                return crate::compiler_ordered_zones::aura_reanimation::enchant();
            }
            Self::Creature => (PermanentTypes(vec![Creature]), "keyword.enchant_creature"),
            Self::Land => (PermanentTypes(vec![Land]), "keyword.enchant_land"),
            Self::Artifact => (PermanentTypes(vec![Artifact]), "keyword.enchant_artifact"),
            Self::Enchantment => (
                PermanentTypes(vec![Enchantment]),
                "keyword.enchant_enchantment",
            ),
            Self::ControlledCreature => (
                crate::compiler_clause_parts::creature_characteristics(
                    Vec::new(),
                    TargetSpecControllerRelation::SourceController,
                ),
                "keyword.enchant_creature_you_control",
            ),
            Self::ControlledCreatureOrPlaneswalker => (
                SourceControllerPermanentTypes(vec![Creature, PermanentType::Planeswalker]),
                "keyword.enchant_creature_or_planeswalker_you_control",
            ),
            Self::ControlledLand => (
                SourceControllerPermanentTypes(vec![Land]),
                "keyword.enchant_land_you_control",
            ),
            Self::ControlledBasicLand => (
                crate::compiler_aura::basic_land_you_control_target(),
                "keyword.enchant_basic_land_you_control",
            ),
            Self::ControlledArtifact => (
                SourceControllerPermanentTypes(vec![Artifact]),
                "keyword.enchant_artifact_you_control",
            ),
            Self::ArtifactOrCreature => (
                PermanentTypes(vec![Artifact, Creature]),
                "keyword.enchant_artifact_or_creature",
            ),
            Self::ArtifactOrLand => (
                PermanentTypes(vec![Artifact, Land]),
                "keyword.enchant_artifact_or_land",
            ),
            Self::CreatureOrVehicle => (
                TargetSpecPredicate::PermanentTypesOrSubtypes {
                    card_types: vec![Creature],
                    subtypes: vec!["Vehicle".to_owned()],
                },
                "keyword.enchant_permanent_set",
            ),
            Self::CreatureOrPlaneswalkerOrClue => (
                TargetSpecPredicate::PermanentTypesOrSubtypes {
                    card_types: vec![Creature, PermanentType::Planeswalker],
                    subtypes: vec!["Clue".to_owned()],
                },
                "keyword.enchant_permanent_set",
            ),
            Self::Permanent => (
                TargetSpecPredicate::Permanent,
                "keyword.enchant_permanent_set",
            ),
            Self::Player => (TargetSpecPredicate::Player, "keyword.enchant_player"),
            Self::Qualified(host) => host.attachment(),
        };
        (
            crate::compiler_aura::aura(target),
            syntax,
            "attachment.aura",
        )
    }

    pub(super) fn continuous(self, changes: &[ir::Change]) -> Option<Lowered> {
        use ir::{AttackDefenders, Change, ObjectAction, ObjectFilter, RuleChange};
        // The Oracle AST identifies the attached object. Where Vizier's
        // selector needs a card type, derive it from the Enchant restriction.
        if self.player() {
            return None;
        }
        match changes {
            [Change::SetController(ir::PlayerRef::AbilityController)] => self.control(),
            [Change::SetBasePowerToughness {
                power: Some(ir::Expr::Constant(power)),
                toughness: Some(ir::Expr::Constant(toughness)),
            }] if matches!(self, Self::Creature) => {
                Some(crate::compiler_aura_continuous::attached_base_power_toughness(
                    attached_selector(PermanentType::Creature),
                    *power,
                    *toughness,
                ))
            }
            [Change::RemoveAllAbilities] if self.creature() => {
                Some(crate::compiler_aura_characteristics::remove_attached_abilities())
            }
            [Change::LosesAbility(term)] if self.creature() => Some((
                static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
                    selector: attached_selector(PermanentType::Creature),
                    effects: vec![crate::StaticPermanentEffect::RemoveKeyword(
                        keywords::removed_flag(term)?,
                    )],
                }),
                "static.selected_permanent_effects",
                "continuous.selected_permanent_effects",
            )),
            [
                Change::AddCardType(CardType::Creature),
                Change::SetBasePowerToughness {
                    power: Some(ir::Expr::Constant(power)),
                    toughness: Some(ir::Expr::Constant(toughness)),
                },
            ] if matches!(self, Self::Artifact | Self::ControlledArtifact) => Some((
                static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
                    selector: attached_selector(PermanentType::Artifact),
                    effects: vec![
                        crate::StaticPermanentEffect::ChangeCardTypes {
                            card_types: vec![PermanentType::Creature],
                            subtype: None,
                            type_change: crate::CardTypeChangeMode::RetainExisting,
                        },
                        crate::StaticPermanentEffect::SetBasePowerToughness {
                            power: *power,
                            toughness: *toughness,
                        },
                    ],
                }),
                "static.attached_base_characteristics",
                "continuous.attached_characteristics",
            )),
            [
                Change::Rule(RuleChange::UntapStep {
                    players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)),
                    behavior: ir::UntapBehavior::Skip,
                }),
            ] if matches!(**object, ir::ObjectRef::Affected) => Some((
                static_effect_ast(EffectSpec::StaticUntapRestriction(
                    UntapRestrictionSubject::AttachedObject,
                )),
                "static.does_not_untap_during_controller_untap_step",
                "turn.untap_restriction",
            )),
            [
                Change::Rule(RuleChange::Prohibit(ObjectAction::Attack(AttackDefenders::Any))),
                Change::Rule(RuleChange::Prohibit(ObjectAction::Block(ObjectFilter::Any))),
            ] if self.creature() => {
                Some(crate::compiler_static::attached_creature_combat_prohibition())
            }
            [
                Change::Rule(RuleChange::Prohibit(ObjectAction::Attack(AttackDefenders::Any))),
                Change::Rule(RuleChange::Prohibit(ObjectAction::Block(ObjectFilter::Any))),
                Change::Rule(RuleChange::Prohibit(ObjectAction::Activate(
                    ir::ActivationFilter::Any,
                ))),
            ] => Some(
                crate::compiler_static_attached_permanent_restrictions::lock(
                    self.restriction_selector()?,
                    None,
                ),
            ),
            [
                Change::Rule(RuleChange::RequireCombat {
                    action: ObjectAction::BeBlocked(ObjectFilter::CardType(CardType::Creature)),
                    amount: ir::RequirementAmount::Each,
                }),
            ] if self.creature() => {
                Some(crate::compiler_static::attached_must_be_blocked_by_all_able())
            }
            [
                Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(subtypes))),
            ] if self.creature() && !subtypes.is_empty() => {
                let names = subtypes
                    .iter()
                    .map(|subtype| super::lowering::creature_type_name(subtype).map(str::to_owned))
                    .collect::<Option<Vec<_>>>()?;
                Some(crate::compiler_aura_characteristics::attached_creature_subtypes::subtype_replacement(names))
            }
            [
                Change::Pump {
                    power: ir::Expr::Constant(power),
                    toughness: ir::Expr::Constant(toughness),
                },
                Change::Rule(RuleChange::CombatDamage(ir::CombatDamageRule::UseToughness)),
            ] if self.creature() => Some(
                crate::compiler_static::attached_characteristics::attached_combat_damage_toughness::use_toughness(
                    attached_selector(PermanentType::Creature),
                    *power,
                    *toughness,
                ),
            ),
            [
                Change::Pump {
                    power: ir::Expr::Constant(power),
                    toughness: ir::Expr::Constant(toughness),
                },
                Change::LosesAbility(keyword),
            ] if self.creature()
                && super::lowering::activated_keywords::keyword_term(keyword) == Some("Flying") =>
            {
                Some(crate::compiler_static::attached_characteristics::fixed_characteristics(
                    attached_selector(PermanentType::Creature),
                    Some((*power, *toughness)),
                    Vec::new(),
                    Some(crate::StaticPermanentEffect::RemoveKeyword(crate::GrantedKeyword::Flying)),
                ))
            }
            _ => static_changes::lower(self, changes).or_else(|| {
                if self.creature() {
                    return characteristic_override(changes)
                        .or_else(|| additive_keyword_and_subtype(changes))
                        .or_else(|| fixed_creature_characteristics(changes));
                }
                if changes.is_empty() {
                    return None;
                }
                let selector = self.attached_keyword_selector()?;
                let keywords = changes
                    .iter()
                    .map(|change| match change {
                        Change::GrantKeyword(keyword) => keywords::granted_flag(keyword),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(
                    crate::compiler_static::attached_characteristics::fixed_characteristics(
                        selector, None, keywords, None,
                    ),
                )
            }),
        }
    }

    fn attached_keyword_selector(self) -> Option<crate::StaticPermanentSelector> {
        Some(match self {
            Self::Artifact | Self::ControlledArtifact => attached_selector(PermanentType::Artifact),
            Self::Enchantment => attached_selector(PermanentType::Enchantment),
            Self::Land | Self::ControlledLand | Self::ControlledBasicLand => {
                attached_selector(PermanentType::Land)
            }
            Self::Permanent => {
                let mut selector = attached_selector(PermanentType::Creature);
                selector.permanent_types = PermanentType::ALL.to_vec();
                selector
            }
            _ => return None,
        })
    }

    pub(super) fn creature(self) -> bool {
        matches!(
            self,
            Self::Creature | Self::ControlledCreature | Self::GraveyardCreature
        ) || matches!(self, Self::Qualified(host) if host.creature())
    }

    pub(super) fn equipment(self) -> bool {
        matches!(self, Self::Qualified(QualifiedHost::Subtype("Equipment")))
    }

    pub(super) fn artifact(self) -> bool {
        matches!(
            self,
            Self::Artifact
                | Self::ControlledArtifact
                | Self::Qualified(QualifiedHost::ByOpponent(PermanentType::Artifact))
        )
    }

    pub(super) fn player(self) -> bool {
        matches!(
            self,
            Self::Player | Self::Qualified(QualifiedHost::Opponent)
        )
    }

    pub(super) fn land(self) -> bool {
        matches!(
            self,
            Self::Land
                | Self::ControlledLand
                | Self::ControlledBasicLand
                | Self::Qualified(
                    QualifiedHost::NonbasicLand
                        | QualifiedHost::SnowLandYouControl
                        | QualifiedHost::ByOpponent(PermanentType::Land)
                )
        ) || matches!(self, Self::Qualified(QualifiedHost::Subtype(label) | QualifiedHost::SubtypeYouControl(label))
                if crate::compiler_land_subtypes::is_land_subtype(label))
    }

    fn control(self) -> Option<Lowered> {
        let selector = match self {
            Self::Creature | Self::ControlledCreature => attached_selector(PermanentType::Creature),
            Self::Land | Self::ControlledLand | Self::ControlledBasicLand => {
                attached_selector(PermanentType::Land)
            }
            Self::Artifact | Self::ControlledArtifact => attached_selector(PermanentType::Artifact),
            Self::Enchantment => attached_selector(PermanentType::Enchantment),
            Self::Permanent => {
                let mut selector = attached_selector(PermanentType::Creature);
                selector.permanent_types.clear();
                selector
            }
            Self::Qualified(host) => host.control_selector()?,
            Self::GraveyardCreature
            | Self::ArtifactOrCreature
            | Self::ArtifactOrLand
            | Self::ControlledCreatureOrPlaneswalker
            | Self::CreatureOrVehicle
            | Self::CreatureOrPlaneswalkerOrClue
            | Self::Player => return None,
        };
        Some(crate::compiler_static::control_attached(selector))
    }

    fn restriction_selector(self) -> Option<crate::StaticPermanentSelector> {
        let mut selector = attached_selector(PermanentType::Creature);
        if self.creature() {
            return Some(selector);
        }
        if self.artifact() {
            return Some(attached_selector(PermanentType::Artifact));
        }
        if !matches!(
            self,
            Self::Permanent
                | Self::ArtifactOrCreature
                | Self::ArtifactOrLand
                | Self::Qualified(
                    QualifiedHost::AnyTypes(..)
                        | QualifiedHost::Nonland
                        | QualifiedHost::TypeOrSubtype(..)
                )
        ) {
            return None;
        }
        selector.permanent_types.clear();
        Some(selector)
    }

    pub(super) fn triggered(
        self,
        event: &ir::EventSpec,
        operation: &ir::Operation,
    ) -> Option<Lowered> {
        if matches!(event, ir::EventSpec::Object {
            event: ir::ObjectEvent::BecomesTapped,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedTo(source)),
        } if matches!(source.as_ref(), ir::ObjectRef::Source))
        {
            return match operation {
                ir::Operation::Destroy {
                    objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
                    regeneration: true,
                } if self.land() => Some(crate::compiler_triggers::attached_tap_destroy::trigger()),
                ir::Operation::Draw {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(1),
                } if self.creature() => Some(crate::compiler_triggers::attached_draw::tap()),
                _ => None,
            };
        }
        // A qualified host may cease to be legal before the entry trigger
        // resolves. The export needs the last-known attachment for that cue.
        if !is_source_entry(event) || matches!(self, Self::Qualified(_)) {
            return None;
        }
        let ir::Operation::SetTapped {
            objects: ir::ObjectSet::One(ir::ObjectRef::AttachedToCurrentOrLastKnown(source)),
            tapped: true,
        } = operation
        else {
            return None;
        };
        if !matches!(**source, ir::ObjectRef::Source) {
            return None;
        }
        let (syntax, mechanic) = if self.creature() {
            (
                "trigger.source_enters_set_attached_tapped",
                "trigger.source_zone_change_attached_tap",
            )
        } else if matches!(
            self,
            Self::Permanent | Self::ArtifactOrCreature | Self::ArtifactOrLand
        ) {
            (
                "trigger.source_enters_set_attached_permanent_tapped",
                "trigger.source_zone_change_attached_permanent_tap",
            )
        } else {
            return None;
        };
        Some((
            crate::compiler_triggers::source_entry_trigger_ast(
                None,
                None,
                vec![EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::AttachedObject,
                }],
            ),
            syntax,
            mechanic,
        ))
    }
}

pub(super) fn compound_characteristics(ability: &ir::Ability, host: Host) -> Option<Vec<Lowered>> {
    let changes = ordinary_attached_changes(ability)?;
    additive_type_color_pump(host, changes)
        .or_else(|| base_defender_wall(host, changes))
        .or_else(|| attached_pump_without_abilities(host, changes))
        .or_else(|| static_changes::compound(host, changes))
}

pub(super) fn control_and_suppress(ability: &ir::Ability, host: Host) -> Option<Vec<Lowered>> {
    let [
        ir::Change::SetController(ir::PlayerRef::AbilityController),
        tail @ ..,
    ] = ordinary_attached_changes(ability)?
    else {
        return None;
    };
    let mut effects = vec![host.control()?];
    effects.extend(attached_pump_without_abilities(host, tail)?);
    Some(effects)
}

fn ordinary_attached_changes(mut ability: &ir::Ability) -> Option<&[ir::Change]> {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(source))),
        changes,
    } = ability
    else {
        return None;
    };
    if !matches!(source.as_ref(), ir::ObjectRef::Source) {
        return None;
    }
    Some(changes)
}

fn attached_pump_without_abilities(host: Host, changes: &[ir::Change]) -> Option<Vec<Lowered>> {
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
        ir::Change::RemoveAllAbilities,
    ] = changes
    else {
        return None;
    };
    host.creature().then(|| {
        crate::compiler_static::attached_characteristics::attached_pump_without_abilities(
            *power, *toughness,
        )
    })
}

fn additive_type_color_pump(host: Host, changes: &[ir::Change]) -> Option<Vec<Lowered>> {
    use ir::{Change, ChangeMode, Expr};
    let [
        Change::Pump {
            power: Expr::Constant(power),
            toughness: Expr::Constant(toughness),
        },
        Change::Colors {
            colors,
            mode: ChangeMode::Add,
        },
        Change::Subtypes(ir::SubtypeEdit::Add(subtypes)),
    ] = changes
    else {
        return None;
    };
    let ([color], [subtype]) = (colors.as_slice(), subtypes.as_slice()) else {
        return None;
    };
    host.creature().then_some(())?;
    let color =
        super::lowering::color(color).filter(|color| *color != crate::ManaColor::Colorless)?;
    crate::compiler_static::attached_aura_characteristics::attached_type_color_pump(
        attached_selector(PermanentType::Creature),
        *power,
        *toughness,
        color,
        added_creature_type_name(subtype)?,
    )
}

fn base_defender_wall(host: Host, changes: &[ir::Change]) -> Option<Vec<Lowered>> {
    use ir::{Change, ChangeMode, Expr};
    let [
        Change::SetBasePowerToughness {
            power: Some(Expr::Constant(power)),
            toughness: Some(Expr::Constant(toughness)),
        },
        Change::RemoveAllAbilities,
        Change::GrantKeyword(ir::Keyword::Defender),
        Change::Colors {
            mode: ChangeMode::Add,
            colors,
        },
        Change::Subtypes(ir::SubtypeEdit::Add(subtypes)),
    ] = changes
    else {
        return None;
    };
    (host.creature()
        && colors.as_slice() == [ir::ManaColor::Blue]
        && matches!(subtypes.as_slice(), [subtype] if added_creature_type_name(subtype) == Some("Wall")))
    .then(|| crate::compiler_static::attached_characteristics::base_defender_wall(*power, *toughness))
}

fn fixed_creature_characteristics(changes: &[ir::Change]) -> Option<Lowered> {
    use ir::{Change, Expr};
    let selector = attached_selector(PermanentType::Creature);
    let (stats, rest) = match changes {
        [
            Change::Pump {
                power: Expr::Constant(power),
                toughness: Expr::Constant(toughness),
            },
            rest @ ..,
        ] => (Some((*power, *toughness)), rest),
        [] => return None,
        _ => (None, changes),
    };
    let grants = rest
        .iter()
        .map(|change| match change {
            Change::GrantKeyword(keyword) => keywords::granted_flag(keyword),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    if stats.is_none() && grants == [crate::GrantedKeyword::Defender] {
        return Some(crate::compiler_aura_characteristics::grant_defender());
    }
    Some(
        crate::compiler_static::attached_characteristics::fixed_characteristics(
            selector, stats, grants, None,
        ),
    )
}

fn additive_keyword_and_subtype(changes: &[ir::Change]) -> Option<Lowered> {
    use ir::{Change, Expr};
    let [
        Change::Pump {
            power: Expr::Constant(power),
            toughness: Expr::Constant(toughness),
        },
        grants @ ..,
        Change::Subtypes(ir::SubtypeEdit::Add(subtypes)),
    ] = changes
    else {
        return None;
    };
    let [subtype] = subtypes.as_slice() else {
        return None;
    };
    let [first, rest @ ..] = grants else {
        return None;
    };
    let Change::GrantKeyword(first) = first else {
        return None;
    };
    let subtype = added_creature_type_name(subtype)?;
    let first = keywords::granted_flag(first)?;
    if !rest.is_empty() {
        let mut grants = vec![first];
        for change in rest {
            let Change::GrantKeyword(keyword) = change else {
                return None;
            };
            grants.push(keywords::granted_flag(keyword)?);
        }
        return Some(
            crate::compiler_static::attached_characteristics::canonical_buff::typed_buff(
                attached_selector(PermanentType::Creature),
                *power,
                *toughness,
                grants,
                subtype,
            ),
        );
    }
    Some(
        crate::compiler_aura_characteristics::attached_compound_effect::add_keyword_and_subtype(
            *power, *toughness, first, subtype,
        ),
    )
}

fn characteristic_override(changes: &[ir::Change]) -> Option<Lowered> {
    use crate::CardTypeChangeMode;
    use ir::{Change, ChangeMode, Expr};
    let [Change::RemoveAllAbilities, changes @ ..] = changes else {
        return None;
    };
    let (color, changes) = match changes {
        [
            Change::Colors {
                mode: ChangeMode::Set,
                colors,
            },
            remaining @ ..,
        ] => {
            let [color] = colors.as_slice() else {
                return None;
            };
            (
                Some(
                    super::lowering::color(color)
                        .filter(|color| *color != crate::ManaColor::Colorless)?,
                ),
                remaining,
            )
        }
        _ => (None, changes),
    };
    let [
        types @ ..,
        Change::SetBasePowerToughness {
            power: Some(Expr::Constant(power)),
            toughness: Some(Expr::Constant(toughness)),
        },
    ] = changes
    else {
        return None;
    };
    let subtype = match types {
        [] if color.is_none() => None,
        [
            Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(subtypes))),
            rest @ ..,
        ] => {
            let [subtype] = subtypes.as_slice() else {
                return None;
            };
            let mode = match rest {
                [] => CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
                [Change::SetCardTypes(types)]
                    if matches!(types.as_slice(), [CardType::Creature]) =>
                {
                    CardTypeChangeMode::Replace
                }
                _ => return None,
            };
            Some((super::lowering::creature_type_name(subtype)?, mode))
        }
        _ => return None,
    };
    crate::compiler_attached_characteristic_override::override_characteristics(
        subtype,
        color,
        (*power, *toughness),
    )
}
