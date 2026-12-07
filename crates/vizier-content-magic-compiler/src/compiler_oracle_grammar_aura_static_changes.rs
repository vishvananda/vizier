//! Static changes to an Aura's host, with printed-clause boundaries.

use crate::compiler::oracle_grammar::lowering::added_creature_type_name;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::{
    CardTypeChangeMode, EffectSpec, GrantedKeyword, PermanentType, StaticPermanentEffect as Effect,
    StaticPermanentSelector, ability_spec::static_effect_ast,
    compiler_aura_characteristics as characteristics, compiler_static::attached_selector,
};

use super::super::{
    keywords,
    lowering::{color, creature_type_name, qualified_aura_host::QualifiedHost},
};
use super::{Host, Lowered, ordinary_attached_changes};
use ir::{
    AttackDefenders, Change, ChangeMode, Expr::Constant, ObjectAction, ObjectFilter as Filter,
    ObjectRef, PlayerRef, PlayerSet, RuleChange,
};

pub(super) fn lower(host: Host, changes: &[Change]) -> Option<Lowered> {
    if host.creature() {
        return creature(changes);
    }
    match changes {
        [Change::SetCardTypes(types)]
            if matches!(types.as_slice(), [CardType::Enchantment])
                && matches!(
                    host,
                    Host::Permanent | Host::Qualified(QualifiedHost::AnyTypes(..))
                ) =>
        {
            let mut selector = attached_selector(PermanentType::Enchantment);
            selector.permanent_types = PermanentType::ALL.to_vec();
            Some(selected(
                selector,
                vec![Effect::ChangeCardTypes {
                    card_types: vec![PermanentType::Enchantment],
                    subtype: None,
                    type_change: CardTypeChangeMode::Replace,
                }],
            ))
        }
        [
            Change::GrantKeyword(keyword),
            Change::Rule(RuleChange::Prohibit(ObjectAction::BeAttachedBy {
                attachments: Filter::AllOf(terms),
                keep_existing,
            })),
        ] if host.land()
            && matches!(terms.as_slice(),
                [Filter::Subtype(SubType::Aura), Filter::Not(exempt)]
                | [Filter::Not(exempt), Filter::Subtype(SubType::Aura)]
                    if matches!(exempt.as_ref(), Filter::SameObject(ObjectRef::Source))
            ) =>
        {
            Some(selected(
                attached_selector(PermanentType::Land),
                vec![
                    Effect::GrantKeyword(keywords::granted_flag(keyword)?),
                    Effect::RestrictAuraAttachment {
                        source_attachment_exempt: true,
                        preserve_existing: *keep_existing,
                    },
                ],
            ))
        }
        _ => None,
    }
}

fn creature(changes: &[Change]) -> Option<Lowered> {
    let selector = attached_selector(PermanentType::Creature);
    match changes {
        [Change::SetController(PlayerRef::Holder(ir::Designation::Monarch))] => {
            Some(selected(selector, vec![Effect::ControlByMonarch]))
        }
        [
            Change::SetBasePowerToughness {
                power: Some(Constant(power)),
                toughness: Some(Constant(toughness)),
            },
            Change::GrantKeyword(keyword),
        ] => Some(characteristics::base_stats_and_keyword(
            *power,
            *toughness,
            keywords::granted_flag(keyword)?,
        )),
        [Change::GrantKeyword(grant), Change::LosesAbility(loss)] => Some(selected(
            selector,
            vec![
                Effect::GrantKeyword(keywords::granted_flag(grant)?),
                Effect::RemoveKeyword(keywords::removed_flag(loss)?),
            ],
        )),
        [Change::GrantKeyword(ir::Keyword::Protection(quality))] if multicolored(quality) => {
            Some(selected(
                selector,
                vec![Effect::ProtectionFromMulticolored {
                    source_attachment_exempt: false,
                }],
            ))
        }
        [
            Change::Pump {
                power: Constant(power),
                toughness: Constant(toughness),
            },
            requirement,
        ] if requires_attack(requirement) => {
            let mut lowered = selected(
                selector,
                vec![
                    Effect::ModifyPowerToughness {
                        power: *power,
                        toughness: *toughness,
                    },
                    Effect::RequireAttackEachCombatIfAble,
                ],
            );
            lowered.1 = "static.attached_creature_characteristics";
            lowered.2 = "continuous.attached_characteristics";
            Some(lowered)
        }
        _ => None,
    }
}

fn selected(selector: StaticPermanentSelector, effects: Vec<Effect>) -> Lowered {
    (
        static_effect_ast(EffectSpec::StaticSelectedPermanentEffects { selector, effects }),
        "static.selected_permanent_effects",
        "continuous.selected_permanent_effects",
    )
}

fn multicolored(quality: &ir::Protection) -> bool {
    matches!(
        quality,
        ir::Protection::Objects {
            kind: ir::ObjectKind::Any,
            filter: Filter::Property {
                property: ir::Property::ColorCount,
                test: ir::NumberTest::Compare {
                    comparison: ir::Comparison::Greater,
                    value: Constant(1)
                },
            },
        }
    )
}

fn requires_attack(change: &Change) -> bool {
    matches!(
        change,
        Change::Rule(RuleChange::RequireCombat {
            action: ObjectAction::Attack(AttackDefenders::Any),
            amount: ir::RequirementAmount::Each | ir::RequirementAmount::AtLeast(Constant(1)),
        })
    )
}

pub(super) fn compound(host: Host, changes: &[Change]) -> Option<Vec<Lowered>> {
    host.creature().then_some(())?;
    match changes {
        [
            Change::Pump {
                power: Constant(1),
                toughness: Constant(1),
            },
            Change::Rule(RuleChange::UntapStep {
                players: PlayerSet::One(PlayerRef::ControllerOf(object)),
                behavior: ir::UntapBehavior::Skip,
            }),
        ] if matches!(object.as_ref(), ObjectRef::Affected) => {
            Some(crate::compiler_static::attached_plus_one_and_untap())
        }
        [
            Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(subtypes))),
            Change::ReplaceCardTypes(types),
            Change::SetBasePowerToughness {
                power: Some(Constant(power)),
                toughness: Some(Constant(toughness)),
            },
            Change::RemoveAllAbilities,
            Change::GrantKeyword(keyword),
        ] if matches!(
            types.as_slice(),
            [CardType::Artifact, CardType::Creature] | [CardType::Creature, CardType::Artifact]
        ) =>
        {
            let [subtype] = subtypes.as_slice() else {
                return None;
            };
            Some(
                crate::compiler_static::attached_characteristics::replace_with_artifact_creature(
                    creature_type_name(subtype)?.to_owned(),
                    *power,
                    *toughness,
                    keywords::granted_flag(keyword)?,
                ),
            )
        }
        [
            Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(subtypes))),
            Change::SetBasePowerToughness {
                power: Some(Constant(power)),
                toughness: Some(Constant(toughness)),
            },
            Change::RemoveAllAbilities,
        ] => {
            let [subtype] = subtypes.as_slice() else {
                return None;
            };
            Some(vec![
                characteristics::base_stats_with_creature_subtype(
                    *power,
                    *toughness,
                    creature_type_name(subtype)?,
                ),
                characteristics::remove_attached_abilities(),
            ])
        }
        [
            Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(subtypes))),
            Change::SetBasePowerToughness {
                power: Some(Constant(power)),
                toughness: Some(Constant(toughness)),
            },
        ] => {
            let [subtype] = subtypes.as_slice() else {
                return None;
            };
            Some(vec![characteristics::base_stats_with_creature_subtype(
                *power,
                *toughness,
                creature_type_name(subtype)?,
            )])
        }
        [
            Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(subtypes))),
            Change::SetBasePowerToughness {
                power: Some(Constant(power)),
                toughness: Some(Constant(toughness)),
            },
            Change::RemoveAllAbilities,
            Change::GrantKeyword(keyword),
        ] if keywords::granted_flag(keyword) == Some(GrantedKeyword::Defender) => {
            let [subtype] = subtypes.as_slice() else {
                return None;
            };
            Some(vec![
                characteristics::base_stats_with_creature_subtype(
                    *power,
                    *toughness,
                    creature_type_name(subtype)?,
                ),
                characteristics::remove_attached_abilities(),
                characteristics::grant_defender(),
            ])
        }
        [
            Change::SetBasePowerToughness {
                power: Some(Constant(power)),
                toughness: Some(Constant(toughness)),
            },
            Change::RemoveAllAbilities,
            Change::GrantKeyword(keyword),
        ] if keywords::granted_flag(keyword) == Some(GrantedKeyword::Defender) => Some(vec![
            characteristics::remove_attached_abilities(),
            characteristics::base_stats_and_keyword(*power, *toughness, GrantedKeyword::Defender),
        ]),
        _ => named_characteristics(changes),
    }
}

fn named_characteristics(changes: &[Change]) -> Option<Vec<Lowered>> {
    let (remove_abilities, changes) = match changes {
        [Change::RemoveAllAbilities, rest @ ..] => (true, rest),
        _ => (false, changes),
    };
    let [
        Change::Colors {
            mode: ChangeMode::Set,
            colors,
        },
        Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(subtypes))),
        Change::SetCardTypes(types),
        Change::SetBasePowerToughness {
            power: Some(Constant(power)),
            toughness: Some(Constant(toughness)),
        },
        Change::SetName(name),
    ] = changes
    else {
        return None;
    };
    let [subtype] = subtypes.as_slice() else {
        return None;
    };
    if !matches!(types.as_slice(), [CardType::Creature]) || name.is_empty() {
        return None;
    }
    let colors = colors.iter().map(color).collect::<Option<Vec<_>>>()?;
    if colors.is_empty()
        || colors.contains(&crate::ManaColor::Colorless)
        || colors
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != colors.len()
    {
        return None;
    }
    let mut output = vec![characteristics::named_creature(
        *power,
        *toughness,
        creature_type_name(subtype)?,
        colors,
        name,
    )];
    if remove_abilities {
        output.push(characteristics::remove_attached_abilities());
    }
    Some(output)
}

pub(in super::super) fn split_static(
    ability: &ir::Ability,
    host: Host,
    clause: Option<&str>,
    next: Option<&str>,
) -> Option<Vec<Lowered>> {
    let changes = ordinary_attached_changes(ability)?;
    host.creature().then_some(())?;
    let selector = attached_selector(PermanentType::Creature);
    match changes {
        [
            Change::SetController(PlayerRef::AbilityController),
            Change::SetBasePowerToughness {
                power: Some(Constant(power)),
                toughness: Some(Constant(toughness)),
            },
            Change::GrantKeyword(keyword),
            Change::Subtypes(ir::SubtypeEdit::Add(subtypes)),
        ] if clause? == "You control enchanted creature."
            && next?.starts_with("Enchanted creature has base power and toughness ") =>
        {
            let [subtype] = subtypes.as_slice() else {
                return None;
            };
            let mut effects = vec![host.control()?];
            effects.extend(crate::compiler_static::attached_characteristics::base_keyword_subtype::base_keyword_subtype(
                selector, *power, *toughness, keywords::granted_flag(keyword)?, added_creature_type_name(subtype)?,
            ));
            Some(effects)
        }
        [
            Change::SetController(PlayerRef::Holder(ir::Designation::Monarch)),
            requirement,
            Change::Rule(RuleChange::Prohibit(ObjectAction::Attack(AttackDefenders::Players(
                PlayerSet::One(PlayerRef::AbilityController),
            )))),
        ] if requires_attack(requirement)
            && clause? == "The monarch controls enchanted creature."
            && next?.starts_with("Enchanted creature attacks each combat") =>
        {
            Some(vec![
                selected(selector.clone(), vec![Effect::ControlByMonarch]),
                selected(
                    selector,
                    vec![
                        Effect::RequireAttackEachCombatIfAble,
                        Effect::RestrictAttackOfSourceController,
                    ],
                ),
            ])
        }
        _ => None,
    }
}

pub(in super::super) fn control_and_evasion(
    host: Host,
    control: &ir::Ability,
    evasion: &ir::Ability,
    clause: Option<&str>,
    next: Option<&str>,
) -> Option<Vec<Lowered>> {
    let [
        Change::SetController(PlayerRef::AbilityController),
        Change::Pump {
            power: Constant(power),
            toughness: Constant(toughness),
        },
    ] = ordinary_attached_changes(control)?
    else {
        return None;
    };
    if !host.creature()
        || clause? != "You control enchanted creature."
        || !next?.starts_with("Enchanted creature gets ")
    {
        return None;
    }
    let ir::Ability::Conditional {
        condition: ir::Condition::Not(condition),
        then,
        otherwise,
    } = super::super::lowering::without_presentation(evasion)
    else {
        return None;
    };
    let ir::Condition::ObjectMatches {
        object,
        filter: Filter::AnyOf(terms),
    } = condition.as_ref()
    else {
        return None;
    };
    let [branch] = then.as_slice() else {
        return None;
    };
    if !otherwise.is_empty()
        || !attached(object)
        || terms.len() != 2
        || !terms.iter().any(owner_is_defender)
        || !terms.iter().any(owners_permanent_is_defender)
        || !matches!(
            ordinary_attached_changes(branch)?,
            [Change::Rule(RuleChange::Prohibit(ObjectAction::BeBlocked(
                Filter::Any
            )))]
        )
    {
        return None;
    }
    Some(vec![
        host.control()?,
        crate::compiler_aura_owner_bound_evasion::evasion(
            attached_selector(PermanentType::Creature),
            Some((*power, *toughness)),
        ),
    ])
}

fn owner_is_defender(term: &Filter) -> bool {
    matches!(term, Filter::AttackingDefender(defenders)
        if matches!(defenders.as_ref(), AttackDefenders::Players(PlayerSet::One(PlayerRef::OwnerOf(owner)))
            if attached(owner)))
}

fn owners_permanent_is_defender(term: &Filter) -> bool {
    matches!(term, Filter::AttackingDefender(defenders)
        if matches!(defenders.as_ref(), AttackDefenders::Objects(Filter::ControlledBy(PlayerSet::One(PlayerRef::OwnerOf(owner))))
            if attached(owner)))
}

fn attached(object: &ObjectRef) -> bool {
    matches!(object, ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ObjectRef::Source))
}
