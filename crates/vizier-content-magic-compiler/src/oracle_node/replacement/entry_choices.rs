//! The values that the controller of a permanent chooses as it enters, and the
//! linked abilities that read them (rules 607.2d and 614.12).

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, Operation, Register, ValueType};

use super::{
    Lowered, Lowering, NodeCapability, NodeReplacement, choice_operation, chooses_other_creature,
    entry_hand_look, replacement,
};
use crate::EntryValueKind;

/// Typed entry declarations available to linked abilities on this face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::oracle_node) enum EntryChoice {
    Single(EntryValueKind),
    LandPair,
    ColorPair,
    ColorAndOpponent,
    CreatureTypeAndColor,
}

fn hidden_agenda(ability: &ir::Ability) -> bool {
    let ability = if let ir::Ability::WithPresentation { ability, .. } = ability {
        ability.as_ref()
    } else {
        ability
    };
    matches!(
        ability,
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::HiddenAgenda,
            ..
        }
    )
}

/// "When this land enters, choose a land card name." The choice of the enters
/// trigger is the record that the linked static abilities read (rules 607.2d
/// and 603.6a). They match nothing until the trigger resolves.
pub(in crate::oracle_node) fn name_chosen_on_entering(
    abilities: &[ir::Ability],
) -> Option<EntryChoice> {
    let mut choices = abilities.iter().filter_map(entering_name_choice);
    match (choices.next(), choices.next()) {
        (Some(restriction), None) => {
            Some(EntryChoice::Single(EntryValueKind::CardName(restriction)))
        }
        (None, _) | (Some(_), Some(_)) => None,
    }
}

/// The names that the enters trigger of the source chooses from, when the
/// choice is all that it does.
pub(in crate::oracle_node) fn entering_name_choice(
    ability: &ir::Ability,
) -> Option<crate::NameRestriction> {
    let mut ability = ability;
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    let ir::Ability::Triggered {
        announcement,
        event:
            ir::EventSpec::ZoneChange {
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                from: None,
                to: ir::EventZone::Battlefield,
            },
        intervening_if: None,
        body,
        ..
    } = ability
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseValue {
                    choosers: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    kind: ir::ValueKind::CardName,
                    terms,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let public = !terms.secret && !terms.unchosen && !terms.random && terms.except.is_empty();
    let [cards] = terms.options.as_slice() else {
        return None;
    };
    (public && announcement.targets.is_empty() && announcement.modes.is_none())
        .then(|| crate::oracle_node::name_choice::restriction(cards))
        .flatten()
}

/// A linked ability can read a unique choice made by this permanent's
/// own entry replacement (rule 607.2d). Other kinds of choices, including
/// choices made during resolution, never bind this selector.
pub(in crate::oracle_node) fn entry_value(abilities: &[ir::Ability]) -> Option<EntryChoice> {
    // Rule 702.106a: the hidden agenda of a conspiracy chooses a card name as
    // it is put into the command zone, the zone that its abilities are in.
    if abilities.iter().any(hidden_agenda) {
        return Some(EntryChoice::Single(EntryValueKind::CardName(
            crate::NameRestriction::Any,
        )));
    }
    let mut choices = abilities.iter().filter_map(|ability| {
        let mut ability = ability;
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
        // Only the choices of the body record values; its other steps do not.
        let kinds = body
            .instructions
            .iter()
            .filter_map(|instruction| {
                if chooses_other_creature(instruction) {
                    return Some(Some(EntryChoice::Single(EntryValueKind::OtherCreature)));
                }
                choice_operation(instruction)
                    .map(|operation| entry_choice(&mut Lowering::default(), operation).ok())
            })
            .collect::<Vec<_>>();
        Some(match kinds.as_slice() {
            [] => return None,
            [one] => *one,
            [Some(EntryChoice::Single(a)), Some(EntryChoice::Single(b))] => {
                paired_entry_choices(*a, *b)
            }
            // The land-type reader queries the source's typed basic-land
            // choice. Prove that it is unique even when other domains have
            // independent entry decisions.
            [_, _, _] => {
                let contains = |kind| kinds.contains(&Some(EntryChoice::Single(kind)));
                (contains(EntryValueKind::BasicLandType)
                    && contains(EntryValueKind::Color)
                    && contains(EntryValueKind::Opponent))
                .then_some(EntryChoice::Single(EntryValueKind::BasicLandType))
            }
            [..] => None,
        })
    });
    let choice = choices.next()??;
    match (choice, choices.next(), choices.next()) {
        (choice, None, None) => Some(choice),
        (EntryChoice::Single(a), Some(Some(EntryChoice::Single(b))), None) => {
            paired_entry_choices(a, b).filter(|pair| *pair == EntryChoice::CreatureTypeAndColor)
        }
        _ => None,
    }
}

fn paired_entry_choices(a: EntryValueKind, b: EntryValueKind) -> Option<EntryChoice> {
    match (a, b) {
        (EntryValueKind::Color, EntryValueKind::Opponent)
        | (EntryValueKind::Opponent, EntryValueKind::Color) => Some(EntryChoice::ColorAndOpponent),
        (EntryValueKind::CreatureType, EntryValueKind::Color)
        | (EntryValueKind::Color, EntryValueKind::CreatureType) => {
            Some(EntryChoice::CreatureTypeAndColor)
        }
        _ => None,
    }
}

/// One value the entering permanent's controller chooses as it enters.
pub(super) fn entry_choice(
    lowering: &mut Lowering,
    operation: &ir::Operation,
) -> Lowered<EntryChoice> {
    let ir::Operation::ChooseValue {
        choosers,
        kind,
        terms,
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    };
    if let Some(kind) = entry_hand_look::noncreature_card_type(choosers, *kind, terms) {
        return Ok(EntryChoice::Single(kind));
    }
    let entering_controller = matches!(choosers,
        ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))
            if matches!(object.as_ref(), ir::ObjectRef::EventSubject));
    let public = if entering_controller {
        crate::oracle_node::chosen::public_controller(
            &ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            terms,
        )
    } else {
        crate::oracle_node::chosen::public_controller(choosers, terms)
    };
    if !public || terms.ordered {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no entry choice that is secret or ordered"),
        ));
    }
    // A single public choice of two distinct colors (rules 105.4 and
    // 607.2d). Independent color choices keep their separate declarations.
    if *kind == ir::ValueKind::Color
        && terms.options.is_empty()
        && matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(2)))
    {
        return Ok(EntryChoice::ColorPair);
    }
    let domain = entry_value_kind(*kind, &terms.options).ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no stored entry value of this kind"),
        )
    })?;
    if matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(1))) {
        return Ok(EntryChoice::Single(domain));
    }
    if domain == EntryValueKind::BasicLandType
        && matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(2)))
    {
        return Ok(EntryChoice::LandPair);
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("no single entry question for these values"),
    ))
}

/// The printed list of types that these options are.
///
/// Work: one visit of each option for each list.
fn listed_types(kind: ir::ValueKind, options: &[ir::Operand]) -> Option<EntryValueKind> {
    let (family, quality) = match kind {
        ir::ValueKind::CreatureType => ("CreatureType", EntryValueKind::CreatureType),
        ir::ValueKind::CardType => ("CardType", EntryValueKind::CardType),
        ir::ValueKind::LandType | ir::ValueKind::BasicLandType => {
            ("LandType", EntryValueKind::BasicLandType)
        }
        ir::ValueKind::Color => ("Color", EntryValueKind::Color),
        ir::ValueKind::ColorOrColorless
        | ir::ValueKind::NonbasicLandType
        | ir::ValueKind::Number
        | ir::ValueKind::Parity
        | ir::ValueKind::Direction
        | ir::ValueKind::Word
        | ir::ValueKind::Player
        | ir::ValueKind::Ability
        | ir::ValueKind::ColorWord
        | ir::ValueKind::PlaneswalkerType
        | ir::ValueKind::CardName
        | ir::ValueKind::Name
        | ir::ValueKind::Recipient
        | ir::ValueKind::Filter
        | ir::ValueKind::Object
        | ir::ValueKind::PermanentType
        | ir::ValueKind::Letter
        | ir::ValueKind::Action
        | ir::ValueKind::ColorAndCreatureType
        | ir::ValueKind::MagicArtist => return None,
    };
    let words = options
        .iter()
        .map(|option| {
            let ir::Operand::Vocabulary {
                family: stated,
                form,
            } = option
            else {
                return None;
            };
            (stated == family).then_some(form.as_str())
        })
        .gather::<Option<std::collections::BTreeSet<_>>>()?;
    vizier_rules::ListedTypes::ALL
        .into_iter()
        .find(|list| {
            list.words().len() == words.len()
                && list.words().iter().all(|word| words.contains(word))
                && list.quality() == quality
        })
        .map(EntryValueKind::Listed)
}

/// The kind of value the engine stores for an entry choice.
fn entry_value_kind(kind: ir::ValueKind, options: &[ir::Operand]) -> Option<EntryValueKind> {
    use ir::{Operand, PlayerRef, PlayerSet, ValueKind};
    match (kind, options) {
        (ValueKind::BasicLandType, []) => Some(EntryValueKind::BasicLandType),
        (ValueKind::CreatureType, []) => Some(EntryValueKind::CreatureType),
        (ValueKind::CardType, []) => Some(EntryValueKind::CardType),
        (ValueKind::Parity, []) => Some(EntryValueKind::Parity),
        (
            ValueKind::CreatureType
            | ValueKind::CardType
            | ValueKind::LandType
            | ValueKind::BasicLandType,
            listed,
        ) => listed_types(kind, listed),
        (ValueKind::CardName, [cards]) => {
            crate::oracle_node::name_choice::restriction(cards).map(EntryValueKind::CardName)
        }
        (ValueKind::Word, [Operand::Text(first), Operand::Text(second)]) => {
            let first = vizier_rules::AnchorWord::from_printed(first)?;
            let second = vizier_rules::AnchorWord::from_printed(second)?;
            (first != second).then_some(EntryValueKind::AnchorWords { first, second })
        }
        (ValueKind::Player, [Operand::Players(PlayerSet::All)]) => Some(EntryValueKind::Player),
        (ValueKind::Player, [Operand::Players(PlayerSet::OpponentsOf(player))])
            if matches!(player, PlayerRef::AbilityController)
                || matches!(player, PlayerRef::ControllerOf(object) if matches!(object.as_ref(), ir::ObjectRef::EventSubject)) =>
        {
            Some(EntryValueKind::Opponent)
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
            ("ColorList", colors) => listed_types(kind, colors),
            ("AnyColor", []) => Some(EntryValueKind::Color),
            ("Other", [Operand::Vocabulary { family, form }]) if family == "Color" => {
                match form.as_str() {
                    "White" => Some(EntryValueKind::ColorExceptWhite),
                    "Blue" => Some(EntryValueKind::ColorExceptBlue),
                    "Black" => Some(EntryValueKind::ColorExceptBlack),
                    "Red" => Some(EntryValueKind::ColorExceptRed),
                    "Green" => Some(EntryValueKind::ColorExceptGreen),
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    }
}

/// The replacement that stores each value the controller chooses as the
/// permanent enters, in printed order.
pub(super) fn entry_choices(choices: &[EntryValueKind]) -> Option<NodeReplacement> {
    if !(1..=16).contains(&choices.len()) {
        return None;
    }
    let mut operations = Vec::with_capacity(choices.len() * 2 + 1);
    for (index, choice) in choices.iter().enumerate() {
        let domain = Register::new(u16::try_from(index).ok()?, ValueType::EntryValueDomain);
        operations.push(Operation::ConstEntryValueDomain {
            out: domain,
            value: *choice,
        });
        operations.push(Operation::ApplyAction {
            kind: ActionKind::ChooseEntryValue,
            inputs: vec![domain],
            continuation_slot: Some(u16::try_from(index).ok()?),
            item_bound: 1,
        });
    }
    operations.push(Operation::Return);
    Some(NodeReplacement {
        counter_keyword: None,
        entry_subtype: None,
        program: replacement(
            Vec::new(),
            &[
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::ChooseEntryValue),
            ],
            operations,
        ),
        tokens: Vec::new(),
    })
}
