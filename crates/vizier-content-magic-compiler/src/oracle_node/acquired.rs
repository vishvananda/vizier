//! Gaining activated abilities reads the current cards in a collection
//! in layer 6. A linked collection belongs to one source incarnation.
use super::context::{Lowering, NodeCapability, Refused};
use super::{FaceRefusal, NodeAbility, NodeStatic, static_ability};
use crate::activated_ability_cards::{self, Source};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::{LentAbilities, OWN_ABILITY_BORROWED, StaticContributionValue};
use vizier_rules::{ContributionKind, Operation, Program, ProgramKind};

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Collection {
    GraveyardLands,
    Cards(Source),
    /// The objects that a set program selects while layers apply.
    Selected {
        lent: LentAbilities,
        except_mana: bool,
        once_each_turn: bool,
        set: Box<StaticContributionValue<Program>>,
    },
    /// The creature types of the card that the set program selects.
    CreatureTypes {
        add: bool,
        set: Box<StaticContributionValue<Program>>,
    },
    /// The listed keyword families of the cards that a set program selects.
    Keywords {
        families: i64,
        set: Box<StaticContributionValue<Program>>,
    },
}

pub(crate) fn collection(change: &ir::Change) -> Option<Collection> {
    let ir::Change::GainAbilitiesOf {
        objects:
            ir::ObjectSet::Zone {
                scope,
                kind: ir::ObjectKind::Card,
                filter,
            },
        kinds,
        once_each_turn,
        spend_as: None,
    } = change
    else {
        return None;
    };
    let kinds = listed(kinds);
    if !matches!(kinds, [kind] if super::craft_vocabulary::activated_ability(kind)) {
        return None;
    }
    match (scope, filter, once_each_turn) {
        (
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::All,
            },
            ir::ObjectFilter::CardType(kind),
            false,
        ) => {
            if matches!(kind, CardType::Land) {
                Some(Collection::GraveyardLands)
            } else if matches!(kind, CardType::Creature) {
                Some(Collection::Cards(Source::AllGraveyardCreatures))
            } else {
                None
            }
        }
        (
            ir::ZoneScope::Shared(ir::EventZone::Exile),
            ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source),
            limited,
        ) => Some(Collection::Cards(if *limited {
            Source::CraftedExileOnceEachTurn
        } else {
            Source::LinkedExile
        })),
        _ => None,
    }
}

/// The kinds of a gain. One kind stands alone or in a list.
pub(super) fn listed(kinds: &ir::Operand) -> &[ir::Operand] {
    if let ir::Operand::List(kinds) = kinds {
        kinds
    } else {
        std::slice::from_ref(kinds)
    }
}

/// A gain of the activated abilities of a described set.
pub(super) struct Described<'a> {
    pub objects: &'a ir::ObjectSet,
    pub lent: LentAbilities,
    pub except_mana: bool,
    pub once_each_turn: bool,
}

/// Resolve the donor through its validated target slot. A color belongs
/// only to this grant, never to all activations of the recipient (609.4b).
pub(super) fn snapshot(
    change: &ir::Change,
    scope: &super::bindings::Scope,
) -> Option<(vizier_rules::Register, u8)> {
    let ir::Change::GainAbilitiesOf {
        objects: ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }),
        kinds,
        once_each_turn: false,
        spend_as,
    } = change
    else {
        return None;
    };
    let [kind] = listed(kinds) else {
        return None;
    };
    let donor = scope.bindings.target(slot.0, *index)?;
    if !donor.permanent || !super::craft_vocabulary::activated_ability(kind) {
        return None;
    }
    let mask = match spend_as {
        None => 0,
        Some(ir::SpendAs::ColorAsAnyColor(color)) => {
            let color = super::vocabulary::fixed_color(color)?;
            if color == crate::ManaColor::Colorless {
                return None;
            }
            color.runtime_bit()
        }
        Some(
            ir::SpendAs::AnyColor
            | ir::SpendAs::AnyType
            | ir::SpendAs::ColorlessAsAnyColor
            | ir::SpendAs::SnowAsAnyColor,
        ) => return None,
    };
    Some((donor.register, mask))
}

/// The set of a gain of every activated ability of cards in graveyards or in
/// exile or of permanents on the battlefield, and its limits. The number
/// owner reads the set.
pub(super) fn described(change: &ir::Change) -> Option<Described<'_>> {
    let ir::Change::GainAbilitiesOf {
        objects,
        kinds,
        once_each_turn,
        spend_as: None,
    } = change
    else {
        return None;
    };
    let (lent, except_mana) = match listed(kinds) {
        [kind] if super::craft_vocabulary::activated_ability(kind) => {
            (LentAbilities::Activated, false)
        }
        [kind] if activated_but_mana(kind) => (LentAbilities::Activated, true),
        [kind] if plain_form(kind, "LoyaltyAbility") => (LentAbilities::Loyalty, false),
        [first, second]
            if super::craft_vocabulary::activated_ability(first)
                && plain_form(second, "TriggeredAbility") =>
        {
            (LentAbilities::ActivatedAndTriggered, false)
        }
        _ => return None,
    };
    // Each limit has a contribution of its own, and none has both.
    if (except_mana || lent != LentAbilities::Activated) && *once_each_turn {
        return None;
    }
    let held = super::exile_record::names(objects)
        || top_card(objects)
        || matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
        || matches!(
            objects,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Graveyard | ir::EventZone::Exile,
                    ..
                } | ir::ZoneScope::Shared(ir::EventZone::Exile),
                kind: ir::ObjectKind::Card,
                ..
            } | ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                ..
            }
        );
    held.then_some(Described {
        objects,
        lent,
        except_mana,
        once_each_turn: *once_each_turn,
    })
}

/// "The loyalty abilities of Kasmina": the permanent itself, as the set that
/// a selection reads.
pub(super) fn source_permanent() -> ir::ObjectSet {
    ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
    }
}

fn top_card(objects: &ir::ObjectSet) -> bool {
    matches!(
        super::objects::prefix(objects),
        Ok((ir::PlayerRef::AbilityController, 1))
    )
}

/// The refusal of a gain from a top card that the face does not reveal: the
/// gained abilities would show a hidden card (rule 401.5).
pub(super) fn hidden_top(lowering: &mut Lowering, change: &ir::Change) -> Option<Refused> {
    let objects = described(change)?.objects;
    let revealed = lowering
        .printed_face
        .as_ref()
        .is_some_and(|face| face.reveals_top);
    (top_card(objects) && !revealed).then(|| {
        lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("abilities read from a card that no one else sees"),
        )
    })
}

/// "All activated abilities ... except mana abilities".
fn activated_but_mana(kind: &ir::Operand) -> bool {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = kind
    else {
        return false;
    };
    family == "CheckHasable"
        && form == "And"
        && matches!(operands.as_slice(), [activated, ir::Operand::Term { family, form, operands }]
            if super::craft_vocabulary::activated_ability(activated)
                && family == "CheckHasable"
                && form == "NonManaAbility"
                && operands.is_empty())
}

/// "You may spend mana as though it were mana of any color to activate those
/// abilities": the gain without its permission, and the permission of the
/// source (rule 609.4b).
pub(super) fn spending(change: &ir::Change) -> Option<(ir::Change, Program)> {
    let ir::Change::GainAbilitiesOf {
        objects,
        kinds,
        once_each_turn,
        spend_as: Some(spend),
    } = change
    else {
        return None;
    };
    let permission = super::own_ability_mana::program(spend, OWN_ABILITY_BORROWED)?;
    let plain = ir::Change::GainAbilitiesOf {
        objects: objects.clone(),
        kinds: kinds.clone(),
        once_each_turn: *once_each_turn,
        spend_as: None,
    };
    Some((plain, permission))
}

/// "Has flying if a card ... has flying. The same is true for": the listed
/// keyword families and the objects that supply them. A permanent that gains
/// keywords in the same way is followed, so two that read each other end.
pub(super) fn keywords_of(change: &ir::Change) -> Option<(i64, &ir::ObjectSet)> {
    let ir::Change::GainAbilitiesOf {
        objects,
        kinds,
        once_each_turn: false,
        spend_as: None,
    } = change
    else {
        return None;
    };
    let kinds = listed(kinds);
    let mut families = 0;
    for kind in kinds {
        families |= family(kind)?;
    }
    let cards = matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                ..
            },
            kind: ir::ObjectKind::Card,
            ..
        }
    );
    let permanents = matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            ..
        }
    );
    // The cards of exile that a counter marks (rule 122.1).
    let marked = matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
            kind: ir::ObjectKind::Card,
            ..
        }
    );
    let held = cards || permanents || marked || super::exile_record::names(objects);
    (families != 0 && held).then_some((families, objects))
}

fn family(kind: &ir::Operand) -> Option<i64> {
    use vizier_content_magic::{GrantedKeyword as K, keyword_family as family};
    let ir::Operand::Term {
        family: vocabulary,
        form,
        operands,
    } = kind
    else {
        return None;
    };
    if vocabulary != "CheckHasable" || !operands.is_empty() {
        return None;
    }
    Some(match form.as_str() {
        "Deathtouch" => family::of(K::Deathtouch),
        "DoubleStrike" => family::of(K::DoubleStrike),
        "Fear" => family::of(K::Fear),
        "FirstStrike" => family::of(K::FirstStrike),
        "Flying" => family::of(K::Flying),
        "Haste" => family::of(K::Haste),
        // The family holds hexproof from each quality (rule 702.11d).
        "Hexproof" | "AnyHexproof" => family::of(K::Hexproof),
        "Indestructible" => family::of(K::Indestructible),
        "Lifelink" => family::of(K::Lifelink),
        "Menace" => family::of(K::Menace),
        "Reach" => family::of(K::Reach),
        "Shroud" => family::of(K::Shroud),
        "Skulk" => family::of(K::Skulk),
        "Trample" => family::of(K::Trample),
        "Vigilance" => family::of(K::Vigilance),
        "AnyLandwalk" => family::LANDWALK,
        "AnyProtection" => family::PROTECTION,
        "AnyProtectionFromColor" => family::PROTECTION_FROM_COLOR,
        _ => return None,
    })
}

/// The refusal of a gain that no collection holds. A static ability and a
/// resolving effect ask here.
pub(super) fn refusal(lowering: &mut Lowering, change: &ir::Change) -> Refused {
    let missing = missing(change);
    lowering.refuse("Change", change, missing)
}

fn missing(change: &ir::Change) -> NodeCapability {
    let unread = NodeCapability::Slot("activated ability collection");
    let ir::Change::GainAbilitiesOf { objects, kinds, .. } = change else {
        return unread;
    };
    let kinds = listed(kinds);
    if kinds
        .iter()
        .any(|kind| form(kind) == Some("AbilityStickerAbility"))
    {
        return NodeCapability::Engine("ability stickers");
    }
    if kinds
        .iter()
        .any(|kind| form(kind) == Some("OtherThanThisAbility"))
    {
        return NodeCapability::Engine("abilities of one card given to another object");
    }
    if kinds.iter().all(names_activated_abilities) {
        // Live collections and a snapshot of one targeted permanent are
        // lowered above. Other donor sets need their own selection rules.
        let permanents = matches!(
            objects,
            ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                ..
            } | ir::ObjectSet::One(ir::ObjectRef::Target { .. })
        );
        return NodeCapability::Engine(if permanents {
            "activated abilities read from permanents"
        } else {
            "activated abilities of a described set of cards"
        });
    }
    // A grant names its keyword when it is lowered. "Protection", "hexproof"
    // and "landwalk" here take the quality from another object.
    let quality = kinds
        .iter()
        .any(|kind| form(kind).is_some_and(|form| form.starts_with("Any")));
    if quality {
        NodeCapability::Engine("keyword quality that another object supplies")
    } else {
        NodeCapability::Engine("keywords that another object decides")
    }
}

/// Why no reader of a change takes this one. No contribution of the engine
/// reads another card's text or types, and `SetCardName` only replaces the
/// name.
pub(super) fn unread(change: &ir::Change) -> NodeCapability {
    use ir::Change as C;
    NodeCapability::Engine(match change {
        C::TextOf { .. } => "rules text of another card",
        C::CreatureTypesOf { .. } => "creature types of another card",
        C::AddNames(_) => "names added to an object",
        C::ReplaceWord { .. } => "text change outside a spell or permanent pair",
        C::ChosenColor { .. } => "chosen color that no choice of this face records",
        C::ChosenName => "chosen card name as a characteristic",
        C::ColorOfMana { .. } => "color of the mana that an ability produced",
        C::CopyOf { .. } => "copy that this static effect makes",
        C::SetLandType(_) => "land type replacement from a chosen type",
        C::ChosenAbility => "static grant of an ability chosen as the source entered",
        C::ChosenType { .. } => "static type that no entry choice of this face records",
        C::Primitive { .. }
        | C::PlayerRule(_)
        | C::Rule(_)
        | C::Pump { .. }
        | C::DoubleStats { .. }
        | C::SetBasePowerToughness { .. }
        | C::AllCreatureTypes
        | C::Colors { .. }
        | C::AddCardType(_)
        | C::RemoveCardType(_)
        | C::AddSupertype(_)
        | C::Subtypes(_)
        | C::SetCardTypes(_)
        | C::GrantKeyword(_)
        | C::GrantAbility(_)
        | C::RemoveAllAbilities
        | C::SetController(_)
        | C::RemoveSupertype(_)
        | C::SwitchPowerToughness
        | C::EntersWithCounters { .. }
        | C::SpellCost(_)
        | C::CantBeCountered
        | C::ActivationRule(_)
        | C::LosesAbility(_)
        | C::AddEnchantmentType(_)
        | C::SetName(_)
        | C::GainAbilitiesOf { .. }
        | C::Continuing { .. }
        | C::Copiable(_)
        | C::LandTypes { .. }
        | C::GrantAbilityIfAbsent(_)
        | C::ColorlessDamageSource
        | C::Incorporate(_)
        | C::ReplaceCardTypes(_) => "change that no effect of this kind holds",
    })
}

fn form(kind: &ir::Operand) -> Option<&str> {
    if let ir::Operand::Term { form, .. } = kind {
        Some(form)
    } else {
        None
    }
}

/// "Activated abilities", with or without "that aren't mana abilities".
fn names_activated_abilities(kind: &ir::Operand) -> bool {
    if super::craft_vocabulary::activated_ability(kind) {
        return true;
    }
    matches!(kind, ir::Operand::Term { form: joined, operands, .. }
        if joined == "And"
            && operands.iter().any(super::craft_vocabulary::activated_ability))
}

impl Collection {
    pub(super) fn contribution(&self) -> NodeStatic {
        let program = match self {
            Self::GraveyardLands => {
                contribution_of(ContributionKind::GrantActivatedAbilitiesFromLandCardsInGraveyards)
            }
            Self::Cards(source) => activated_ability_cards::program(*source),
            Self::Selected { lent, .. } if lent.program_constant().is_some() => {
                lent_contribution(*lent)
            }
            Self::Selected {
                except_mana,
                once_each_turn,
                ..
            } => contribution_of(if *except_mana {
                ContributionKind::GrantNonManaActivatedAbilitiesFromSet
            } else if *once_each_turn {
                ContributionKind::GrantOnceActivatedAbilitiesFromSet
            } else {
                ContributionKind::GrantActivatedAbilitiesFromSet
            }),
            Self::Keywords { families, .. } => keyword_contribution(*families),
            Self::CreatureTypes { add, .. } => creature_type_contribution(*add),
        };
        let mut node = static_ability::source_contribution(program, Vec::new(), false);
        let contribution = node.contribution.as_mut().expect("source contribution");
        if let Self::Cards(source @ (Source::LinkedExile | Source::CraftedExileOnceEachTurn)) = self
        {
            contribution.material = Some(*source);
        }
        if let Self::Selected { set, .. }
        | Self::Keywords { set, .. }
        | Self::CreatureTypes { set, .. } = self
        {
            contribution.value = Some(set.as_ref().clone());
        }
        node
    }
}

/// "Has activated", with a term of another family of abilities.
fn plain_form(kind: &ir::Operand, name: &str) -> bool {
    matches!(kind, ir::Operand::Term { family, form, operands }
        if family == "CheckHasable" && form == name && operands.is_empty())
}

fn lent_contribution(lent: LentAbilities) -> Program {
    let mut emitter = super::emit::Emitter::default();
    let inputs = lent
        .program_constant()
        .map(|value| emitter.constant(value))
        .into_iter()
        .collect();
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::GrantKindedAbilitiesFromSet,
        inputs,
    });
    emitter.finish(ProgramKind::ContinuousContribution)
}

fn keyword_contribution(families: i64) -> Program {
    let mut emitter = super::emit::Emitter::default();
    let families = emitter.constant(families);
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::GrantKeywordsFromSet,
        inputs: vec![families],
    });
    emitter.finish(ProgramKind::ContinuousContribution)
}

fn creature_type_contribution(add: bool) -> Program {
    let mut emitter = super::emit::Emitter::default();
    let add = emitter.constant(i64::from(add));
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::SetCreatureTypesFromSet,
        inputs: vec![add],
    });
    emitter.finish(ProgramKind::ContinuousContribution)
}

fn contribution_of(kind: ContributionKind) -> Program {
    let mut emitter = super::emit::Emitter::default();
    emitter.push(Operation::EmitContribution {
        kind,
        inputs: Vec::new(),
    });
    emitter.finish(ProgramKind::ContinuousContribution)
}

/// A single face-up move of the announced target can produce the link.
/// The activation and announcement owners check its cost, limits and target.
pub(crate) fn exile_target(body: &ir::Program) -> bool {
    matches!(body.instructions.as_slice(), [ir::Instruction::Effect {
        operation: ir::Operation::Move {
            objects: ir::ObjectSet::One(ir::ObjectRef::Target { slot: ir::TargetSlot(0), index: 0 }),
            destination: ir::MovementDestination::Exile { arrival, visibility: ir::ExileVisibility::FaceUp },
            qualifiers,
        }, ..
    }] if arrival.counters.is_empty() && arrival.states.is_empty() && qualifiers.is_empty())
}

pub(super) fn printed(mut ability: &ir::Ability) -> &ir::Ability {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    ability
}

pub(crate) fn crafts(card: &ir::Card) -> bool {
    card.abilities
        .iter()
        .filter(|a| matches!(printed(a), ir::Ability::Craft { .. }))
        .count()
        == 1
}

/// CR 607.2a. Resolve one producer and one reference, keeping unrelated
/// activations on the ordinary move path. The two indices are face-local.
pub(crate) fn bind(
    card: &ir::Card,
    lowered: &mut [NodeAbility],
    crafted: bool,
) -> Result<Option<Link>, FaceRefusal> {
    let mut reader = None;
    for (i, ability) in lowered.iter().enumerate() {
        let NodeAbility::Static(node) = ability else {
            continue;
        };
        match node.contribution.as_ref().and_then(|c| c.material) {
            None => {}
            Some(Source::CraftedExileOnceEachTurn) if crafted => {}
            Some(Source::LinkedExile) if reader.is_none() && !crafted => reader = Some(i),
            Some(_) => return Err(FaceRefusal::Declaration),
        }
    }
    let Some(reader) = reader else {
        return Ok(None);
    };
    let mut rows = card
        .abilities
        .iter()
        .enumerate()
        .filter(|(_, a)| !matches!(printed(a), ir::Ability::Keyword(_)));
    let Some((writer, source)) = rows.next() else {
        return Err(FaceRefusal::Declaration);
    };
    if rows.next().map(|(i, _)| i) != Some(reader)
        || rows.next().is_some()
        || !matches!(printed(source),ir::Ability::Activated { origin: ir::ActivationOrigin::Ordinary, body, .. } if exile_target(body))
    {
        return Err(FaceRefusal::Declaration);
    }
    let NodeAbility::Activated(writer_node) = &mut lowered[writer] else {
        return Err(FaceRefusal::Declaration);
    };
    let target = crate::ability_spec::one(crate::TargetSpecPredicate::ZoneCards {
        zone: crate::AbilityZone::Graveyard,
        card_types: vec![crate::PermanentType::Artifact],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
    });
    if writer_node.body.targets != [target] {
        return Err(FaceRefusal::Declaration);
    }
    writer_node.body.program = crate::compiler_linked_exile::program(
        crate::EffectRecipient::Target,
        crate::LinkedExileProcedureKind::ImprintTarget,
        crate::AbilityKind::Activated,
    )
    .ok_or(FaceRefusal::Declaration)?;
    Ok(Some(Link::new(writer, reader)))
}

#[derive(Clone)]
pub(crate) struct Link {
    writer: usize,
    reader: Option<usize>,
    group: Option<u32>,
}

impl Link {
    pub(super) fn new(writer: usize, reader: usize) -> Self {
        Self {
            writer,
            reader: Some(reader),
            group: None,
        }
    }

    pub(super) fn writer_only(writer: usize) -> Self {
        Self {
            writer,
            reader: None,
            group: None,
        }
    }

    pub(crate) fn assign(
        &mut self,
        ordinal: usize,
        group: u32,
        compiled: &mut [crate::CompiledAbility],
    ) {
        let link = if ordinal == self.writer {
            self.group = Some(group);
            crate::AbilityLink {
                group,
                role: crate::AbilityLinkRole::Exiler,
            }
        } else if Some(ordinal) == self.reader {
            crate::AbilityLink {
                group: self.group.expect("bound earlier exiler"),
                role: crate::AbilityLinkRole::LinkedReference,
            }
        } else {
            return;
        };
        let [ability] = compiled else {
            unreachable!("each bound linked ability owns one program")
        };
        ability.link = Some(link);
    }
}
