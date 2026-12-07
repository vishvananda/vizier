//! Source-entry replacements that store a public choice on the entrant.

use crate::compiler::oracle_grammar::lowering::added_creature_type_name;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SuperType},
};

use crate::{
    EffectSpec, EntryCharacteristicsOptionSpec, EntryValueKind, StaticControllerScope,
    StaticObjectRelation, StaticPermanentEffect,
};

use super::Lowered;

pub(in crate::compiler) fn recorded_choices(abilities: &[ir::Ability]) -> Vec<EntryValueKind> {
    abilities
        .iter()
        .filter_map(choices)
        .flat_map(|declaration| declaration.kinds)
        .collect()
}

pub(super) fn has_unique_color(choices: &[EntryValueKind]) -> bool {
    color_count(choices) == 1
}

pub(super) fn color_count(choices: &[EntryValueKind]) -> usize {
    choices
        .iter()
        .filter(|kind| **kind == EntryValueKind::Color || kind.excluded_color_index().is_some())
        .count()
}

pub(super) fn lower(ability: &ir::Ability) -> Option<Vec<Lowered>> {
    let EntryDeclaration {
        tapped,
        kinds,
        separate_land_types,
    } = choices(ability)?;
    let mut lowered = Vec::new();
    if tapped {
        lowered.push(crate::compiler_static::enters_tapped(None));
    }
    if separate_land_types {
        // Reserve one two-slot declaration for a single "choose two" instruction.
        lowered.extend(
            kinds
                .into_iter()
                .map(|kind| crate::compiler_chosen_player::choose_entries(vec![kind])),
        );
    } else {
        lowered.push(crate::compiler_chosen_player::choose_entries(kinds));
    }
    Some(lowered)
}

pub(in crate::compiler) fn artifact_creature_characteristics(
    ability: &ir::Ability,
) -> Option<Lowered> {
    let ir::Ability::Replacement {
        active: ir::ReplacementActive::SourceEntering,
        event:
            ir::ReplacementEvent::Enter {
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            },
        body,
    } = super::without_presentation(ability)
    else {
        return None;
    };
    let ir::Operation::ModifyEvent {
        change: ir::EventChange::Entry(ir::BattlefieldState::ChooseChanges(options)),
    } = super::single_operation(body)?
    else {
        return None;
    };
    if !(2..=16).contains(&options.len()) {
        return None;
    }
    let options = options
        .iter()
        .map(|changes| artifact_creature_profile(changes))
        .collect::<Option<Vec<_>>>()?;
    Some(crate::compiler_static::entry_characteristics_choice(
        options,
    ))
}

fn artifact_creature_profile(changes: &[ir::Change]) -> Option<EntryCharacteristicsOptionSpec> {
    use ir::{Change, Expr};
    let mut stats = None;
    let mut add_subtype = None;
    let mut keywords = Vec::new();
    let mut artifact = false;
    let mut creature = false;
    for change in changes {
        let Change::Copiable(parts) = change else {
            return None;
        };
        for part in parts {
            match part {
                Change::AddCardType(CardType::Artifact) if !artifact => artifact = true,
                Change::AddCardType(CardType::Creature) if !creature => creature = true,
                Change::SetBasePowerToughness {
                    power: Some(Expr::Constant(power)),
                    toughness: Some(Expr::Constant(toughness)),
                } if stats.is_none() => stats = Some((*power, *toughness)),
                Change::GrantKeyword(keyword) => {
                    let keyword = super::super::keywords::granted_flag(keyword)?;
                    if keywords.contains(&keyword) {
                        return None;
                    }
                    keywords.push(keyword);
                }
                Change::Subtypes(ir::SubtypeEdit::Add(types)) if add_subtype.is_none() => {
                    let [subtype] = types.as_slice() else {
                        return None;
                    };
                    add_subtype = Some(added_creature_type_name(subtype)?.to_owned());
                }
                _ => return None,
            }
        }
    }
    let (power, toughness) = stats?;
    (artifact && creature).then_some(EntryCharacteristicsOptionSpec {
        power,
        toughness,
        add_subtype,
        keywords,
    })
}

struct EntryDeclaration {
    tapped: bool,
    kinds: Vec<EntryValueKind>,
    separate_land_types: bool,
}

fn choices(mut ability: &ir::Ability) -> Option<EntryDeclaration> {
    use ir::{EventChange, Instruction, Operation};

    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    let ir::Ability::Replacement {
        active: ir::ReplacementActive::SourceEntering,
        event:
            ir::ReplacementEvent::Enter {
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            },
        body,
    } = ability
    else {
        return None;
    };
    let (tapped, instructions) = match body.instructions.as_slice() {
        [
            Instruction::Effect {
                operation:
                    Operation::ModifyEvent {
                        change: EventChange::SetTapped(true),
                    },
                ..
            },
            rest @ ..,
        ] => (true, rest),
        instructions => (false, instructions),
    };
    let mut kinds = Vec::new();
    for instruction in instructions {
        let Instruction::Effect {
            operation:
                Operation::ChooseValue {
                    choosers: ir::PlayerSet::One(player),
                    kind,
                    terms,
                },
            ..
        } = instruction
        else {
            return None;
        };
        if !entering_controller(player)
            || terms.secret
            || terms.unchosen
            || terms.random
            || terms.ordered
            || !terms.except.is_empty()
        {
            return None;
        }
        match (&terms.count, kind, terms.options.as_slice()) {
            (ir::ChoiceCount::Exactly(ir::Expr::Constant(2)), ir::ValueKind::BasicLandType, [])
                if instructions.len() == 1 =>
            {
                kinds.extend([EntryValueKind::BasicLandType; 2]);
            }
            (ir::ChoiceCount::Exactly(ir::Expr::Constant(1)), kind, options) => {
                kinds.push(choice_kind(*kind, options)?);
            }
            _ => return None,
        }
    }
    let separate_land_types =
        instructions.len() == 2 && kinds == [EntryValueKind::BasicLandType; 2];
    (1..=16).contains(&kinds.len()).then_some(EntryDeclaration {
        tapped,
        kinds,
        separate_land_types,
    })
}

fn entering_controller(player: &ir::PlayerRef) -> bool {
    match player {
        ir::PlayerRef::AbilityController => true,
        ir::PlayerRef::ControllerOf(object) => {
            matches!(object.as_ref(), ir::ObjectRef::EventSubject)
        }
        _ => false,
    }
}

pub(super) fn unrestricted_color_choice(operation: &ir::Operation) -> bool {
    let ir::Operation::ChooseValue {
        choosers: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        kind: ir::ValueKind::Color,
        terms,
    } = operation
    else {
        return false;
    };
    matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(1)))
        && !terms.secret
        && !terms.unchosen
        && !terms.random
        && !terms.ordered
        && terms.except.is_empty()
        && choice_kind(ir::ValueKind::Color, &terms.options) == Some(EntryValueKind::Color)
}

fn choice_kind(kind: ir::ValueKind, options: &[ir::Operand]) -> Option<EntryValueKind> {
    use ir::{Operand, PlayerSet, ValueKind};
    Some(match (kind, options) {
        (ValueKind::BasicLandType, []) => EntryValueKind::BasicLandType,
        (ValueKind::CreatureType, []) => EntryValueKind::CreatureType,
        (ValueKind::CardType, []) => EntryValueKind::CardType,
        (ValueKind::Player, [Operand::Players(PlayerSet::OpponentsOf(player))])
            if entering_controller(player) =>
        {
            EntryValueKind::Opponent
        }
        (
            ValueKind::Color,
            [
                Operand::Term {
                    family,
                    form,
                    operands,
                },
            ],
        ) if family == "ChoosableColor" => match (form.as_str(), operands.as_slice()) {
            ("AnyColor", []) => EntryValueKind::Color,
            ("Other", [Operand::Vocabulary { family, form }]) if family == "Color" => {
                match form.as_str() {
                    "White" => EntryValueKind::ColorExceptWhite,
                    "Blue" => EntryValueKind::ColorExceptBlue,
                    "Black" => EntryValueKind::ColorExceptBlack,
                    "Red" => EntryValueKind::ColorExceptRed,
                    "Green" => EntryValueKind::ColorExceptGreen,
                    _ => return None,
                }
            }
            _ => return None,
        },
        _ => return None,
    })
}

pub(super) fn attached_land(changes: &[ir::Change], choices: &[EntryValueKind]) -> Option<Lowered> {
    (choices
        .iter()
        .filter(|kind| **kind == EntryValueKind::BasicLandType)
        .count()
        == 1
        && matches!(
            changes,
            [ir::Change::ChosenType {
                kind: ir::ValueKind::LandType | ir::ValueKind::BasicLandType,
                mode: ir::ChangeMode::Set
            }]
        ))
    .then(|| crate::compiler_static::chosen_basic_land_type(true))
}

pub(super) fn battlefield(
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
    choices: &[EntryValueKind],
) -> Option<Lowered> {
    use ir::ObjectFilter::{AllOf, CardType as Type, Chosen, ControlledBy, NthChosen, Supertype};
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: AllOf(parts),
    } = objects
    else {
        return None;
    };
    if choices == [EntryValueKind::BasicLandType; 2]
        && parts.len() == 3
        && parts
            .iter()
            .any(|part| matches!(part, Type(CardType::Land)))
        && parts
            .iter()
            .any(|part| matches!(part, Supertype(SuperType::Basic)))
        && parts.iter().any(|part| matches!(part, NthChosen(0)))
        && matches!(changes, [ir::Change::SetLandType(operand)] if matches!(operand.as_ref(),
            ir::Operand::Term { family, form, operands }
            if family == "LandTypeVariable" && form == "TheSecondChosenLandType" && operands.is_empty()))
    {
        return Some(crate::compiler_static::chosen_basic_land_type(false));
    }
    if choices
        .iter()
        .filter(|kind| **kind == EntryValueKind::CreatureType)
        .count()
        != 1
        || !parts
            .iter()
            .any(|part| matches!(part, Type(CardType::Creature)))
        || !parts
            .iter()
            .any(|part| matches!(part, Chosen(ir::ValueKind::CreatureType)))
    {
        return None;
    }
    let mut selector = crate::compiler_static_power_toughness::creature_selector(None);
    selector.object_relation = StaticObjectRelation::ChosenCreatureType;
    let (effect, syntax, mechanic) = match changes {
        [
            ir::Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
        ] if parts.len() == 3
            && parts.iter().any(|part| {
                matches!(
                    part,
                    ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
                )
            }) =>
        {
            selector.controller = StaticControllerScope::SourceController;
            (
                EffectSpec::StaticPowerToughness {
                    power: *power,
                    toughness: *toughness,
                    selector,
                    keyword: None,
                },
                "static.chosen_type_power_toughness",
                "continuous.static_power_toughness",
            )
        }
        [ir::Change::GrantKeyword(keyword)] if parts.len() == 2 => (
            EffectSpec::StaticSelectedPermanentEffects {
                selector,
                effects: vec![StaticPermanentEffect::GrantKeyword(
                    super::super::keywords::granted_flag(keyword)?,
                )],
            },
            "static.global_permanent_effect",
            "continuous.global_permanent_effect",
        ),
        _ => return None,
    };
    Some((
        crate::ability_spec::static_effect_ast(effect),
        syntax,
        mechanic,
    ))
}

pub(super) fn opponent_hand_limit(
    changes: &[ir::Change],
    choices: &[EntryValueKind],
) -> Option<Lowered> {
    let [
        ir::Change::PlayerRule(ir::PlayerRule::HandSize(ir::HandSizeRule::Set(
            ir::Expr::Constant(maximum),
        ))),
    ] = changes
    else {
        return None;
    };
    if choices != [EntryValueKind::Opponent] {
        return None;
    }
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticMaximumHandSize {
            player: crate::StaticPlayerReference::ChosenPlayer,
            maximum: crate::MaximumHandSize::Fixed(u16::try_from(*maximum).ok()?),
        }),
        "restriction.maximum_hand_size",
        "cleanup.maximum_hand_size",
    ))
}

pub(super) fn opponent_upkeep_damage(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    choices: &[EntryValueKind],
) -> Option<Lowered> {
    use ir::{ObjectRef, PlayerRef, PlayerSet, Recipients};
    if choices != [EntryValueKind::Opponent]
        || !matches!(
            event,
            ir::EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: PlayerSet::One(PlayerRef::Chosen),
            }
        )
    {
        return None;
    }
    let ir::Operation::DealDamage {
        amount,
        source: ObjectRef::Source,
        recipients: Recipients::Players(PlayerSet::One(PlayerRef::EventSubject)),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = operation
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    let difference = super::resource_triggers::hand_size_difference(amount, |owner| {
        matches!(owner, PlayerRef::EventSubject)
    })?;
    Some(crate::compiler_chosen_player::upkeep_damage(difference))
}

pub(super) fn opponents_chosen_color_damage(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    choices: &[EntryValueKind],
) -> Option<Lowered> {
    use ir::{
        EventZone, Expr, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, PlayerRef, PlayerSet,
        Recipients, ZoneScope,
    };

    if !has_unique_color(choices)
        || !matches!(
            event,
            ir::EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
            }
        )
    {
        return None;
    }
    let ir::Operation::DealDamage {
        amount: Expr::CountObjects(objects),
        source: ObjectRef::Source,
        recipients: Recipients::Players(PlayerSet::One(PlayerRef::EventSubject)),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = operation
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    let ObjectSet::Zone {
        scope: ZoneScope::Shared(EventZone::Battlefield),
        kind: ObjectKind::Permanent,
        filter: ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    if filters.len() != 3
        || !filters.iter().any(|filter| matches!(filter, ObjectFilter::Chosen(ir::ValueKind::Color)))
        || !filters.iter().any(|filter| matches!(filter, ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::EventSubject))))
        || !filters.iter().any(|filter| matches!(filter, ObjectFilter::Not(inner) if matches!(inner.as_ref(), ObjectFilter::Token)))
    {
        return None;
    }
    Some(crate::compiler_upkeep::chosen_color_upkeep_damage())
}

// Exact source matchers are kept separate from card admission; the generated
// choice and cost programs have their own typed runtime owners.
#[path = "compiler_oracle_grammar_chosen_card_type.rs"]
#[cfg(test)]
mod chosen_card_type;
