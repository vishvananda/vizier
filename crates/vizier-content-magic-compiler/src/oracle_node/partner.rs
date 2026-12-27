//! Owner of `ir::PartnerKind`: the partner abilities (rule 702.124).
//!
//! Every form is a deck construction permission that the card keeps as typed
//! data. "Partner with" also is a triggered ability (rule 702.124j). This
//! owner writes it as an ordinary ability and the ordinary owners lower it.

use oracle_ir_grammar::model::ir;

use super::context::{Lowered, Lowering, NodeCapability};
use super::mechanic_cast::NodeDeclaration;
use super::{NodeAbility, frame, group};
use crate::{CardDeckRestriction, PartnerAbility};

pub(super) fn lower(lowering: &mut Lowering, kind: &ir::PartnerKind) -> Lowered<NodeAbility> {
    let form = match kind {
        ir::PartnerKind::Any => PartnerAbility::Partner,
        ir::PartnerKind::CharacterSelect => PartnerAbility::CharacterSelect,
        ir::PartnerKind::FatherAndSon => PartnerAbility::FatherAndSon,
        ir::PartnerKind::FriendsForever => PartnerAbility::FriendsForever,
        ir::PartnerKind::Survivors => PartnerAbility::Survivors,
        ir::PartnerKind::With(name) => return partner_with(lowering, name),
        // The catalog has no identity for the name of a group.
        ir::PartnerKind::NamedGroup(_) => {
            return Err(lowering.refuse(
                "PartnerKind",
                kind,
                NodeCapability::Engine("commander partner named by a group"),
            ));
        }
    };
    Ok(NodeAbility::DeckRule(CardDeckRestriction::Partner(form)))
}

/// One keyword node gives the face's permission and the triggered ability.
fn partner_with(lowering: &mut Lowering, name: &str) -> Lowered<NodeAbility> {
    let ability = frame::lower_ability(lowering, &search_trigger(name))?;
    // The catalog names the card that the search looks for.
    lowering.card_names.insert(name.to_owned());
    Ok(NodeAbility::Group(Box::new(group::NodeGroup {
        kind: group::GroupKind::Mechanic,
        keyword: "Partner with",
        listed: false,
        declaration: Some(NodeDeclaration::PartnerWith(name.to_owned())),
        parts: vec![group::part(ability, group::PartRole::Printed)],
        catalog: None,
    })))
}

/// "When this permanent enters, target player may search their library for a
/// card named [name], reveal it, put it into their hand, then shuffle."
fn search_trigger(name: &str) -> ir::Ability {
    let player = || ir::PlayerRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    };
    let found = || ir::ObjectSet::Selected(ir::ResultId(0));
    let step = |result, operation| ir::Instruction::Effect {
        result: ir::ResultId(result),
        operation,
    };
    let search = vec![
        step(
            0,
            ir::Operation::Search {
                searcher: player(),
                library_owner: player(),
                top: None,
                choices: vec![ir::SearchChoice {
                    filter: ir::ObjectFilter::Name(name.to_owned()),
                    count: ir::Count::UpTo(ir::Expr::Constant(1)),
                    constraints: Vec::new(),
                }],
                also: Vec::new(),
                either: false,
                outside: false,
            },
        ),
        step(1, ir::Operation::Reveal { objects: found() }),
        step(
            2,
            ir::Operation::Move {
                objects: found(),
                destination: ir::MovementDestination::OwnersHand(ir::CardArrival::default()),
                qualifiers: Vec::new(),
            },
        ),
        step(
            3,
            ir::Operation::Shuffle {
                players: ir::PlayerSet::One(player()),
                excluding: None,
            },
        ),
    ];
    ir::Ability::Triggered {
        event: ir::EventSpec::ZoneChange {
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            from: None,
            to: ir::EventZone::Battlefield,
        },
        intervening_if: None,
        limits: ir::TriggerLimits::default(),
        announcement: ir::Announcement {
            targets: vec![ir::TargetSpec {
                slot: ir::TargetSlot(0),
                kind: ir::TargetKind::Player,
                count: ir::Count::Exactly(ir::Expr::Constant(1)),
                filter: ir::ObjectFilter::Any,
                players: Some(ir::PlayerSet::All),
                distribute: None,
                constraints: Vec::new(),
                chooser: None,
            }],
            modes: None,
        },
        body: ir::Program {
            instructions: vec![ir::Instruction::Optional {
                decider: player(),
                body: ir::Program {
                    instructions: search,
                },
            }],
        },
        resolution_exception: None,
    }
}

/// The keyword entries of the source's keyword list that a deck construction
/// rule stands for. The typed permission replaces them.
pub(crate) fn keyword_labels(mut ability: &ir::Ability) -> &'static [&'static str] {
    loop {
        if let ir::Ability::DeckRule(ir::DeckRule::Partner(kind)) = ability {
            return match kind {
                ir::PartnerKind::Any => &["Partner"],
                ir::PartnerKind::CharacterSelect => &["Partner", "Character select"],
                ir::PartnerKind::FatherAndSon => &["Partner", "Father & son"],
                ir::PartnerKind::FriendsForever => &["Partner", "Friends forever"],
                ir::PartnerKind::Survivors => &["Partner", "Survivors"],
                ir::PartnerKind::With(_) => &["Partner", "Partner with"],
                ir::PartnerKind::NamedGroup(_) => &[],
            };
        }
        if matches!(
            ability,
            ir::Ability::DeckRule(ir::DeckRule::ChooseBackground)
        ) {
            return &["Choose a background"];
        }
        if matches!(
            ability,
            ir::Ability::DeckRule(ir::DeckRule::DoctorsCompanion)
        ) {
            return &["Doctor's companion"];
        }
        if let ir::Ability::CommanderDeckRule(rule) = ability {
            return if matches!(rule.as_ref(), ir::Operand::Term { family, .. } if family == "DeckConstruction")
            {
                &["Rulebreaker"]
            } else {
                &[]
            };
        }
        let (ir::Ability::WithPresentation { ability: inner, .. }
        | ir::Ability::Scoped { ability: inner, .. }) = ability
        else {
            return &[];
        };
        ability = inner;
    }
}
