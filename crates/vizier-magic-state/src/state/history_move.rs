//! One move of an object, or its declaration as an attacker, as the rules read
//! it later in the turn. It keeps the public characteristics of its own moment
//! including any public names of a spell as it was cast.
#![forbid(clippy::wildcard_enum_match_arm)]

use smallvec::SmallVec;
use vizier_content_magic::{CardNameId, KeywordAbilityId, SubtypeId};
use vizier_core::PlayerId;
use vizier_rules::HistoryZone;

/// A change of zone, the creation of a token, a spell put on the stack, or an
/// attacker declared. A move that both leaves and arrives in public has one
/// fact for each end.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent fact of the move"
)]
pub struct HistoryMove {
    /// The zone left. None is a created token, or a cast from a hand that is
    /// not the caster's.
    pub from: Option<HistoryZone>,
    /// The zone entered; none when the object ceased to exist.
    pub to: Option<HistoryZone>,
    /// The characteristics are the last known ones before the move (603.10a),
    /// not those of the object that arrived.
    pub departed: bool,
    /// Runtime bits of the region card types.
    pub card_types: u8,
    /// One bit for each supertype runtime tag, from bit zero for tag one.
    pub supertypes: u8,
    /// In ascending order, each once.
    pub subtypes: SmallVec<[SubtypeId; 4]>,
    /// Runtime color bits.
    pub colors: u8,
    pub mana_value: i64,
    /// An undefined power or toughness reads as zero (rule 208.5).
    pub power: i64,
    pub toughness: i64,
    pub token: bool,
    /// The permanent was declared as an attacker (rule 508.1a), so it left and
    /// entered no zone. Only its first declaration of a turn is recorded.
    pub attacked: bool,
    /// The Kindred card type, which the region card type bits do not name.
    pub kindred: bool,
    /// The departure was a sacrifice (rule 701.21a).
    pub sacrificed: bool,
    /// The cast spell was kicked (rule 702.33d).
    pub kicked: bool,
    /// At least one mana from a Treasure paid for this cast (rule 601.2h).
    /// The source and the payment itself are not retained here.
    pub treasure_mana: bool,
    /// The spell was cast face down, or the permanent entered so (rules
    /// 708.3 and 708.4).
    pub face_down: bool,
    /// The keywords the spell had as it was cast, in ascending order, each
    /// once. A permanent that arrives or leaves has them only when a program
    /// of the release asks for them.
    pub keywords: SmallVec<[KeywordAbilityId; 4]>,
    /// The permanent that left was modified (rule 700.9). It is kept only when
    /// a program of the release asks for it.
    pub modified: bool,
    /// The public names of the spell at casting, or of a permanent as it left
    /// the battlefield, in face order. A face-down object has none (rules
    /// 201.2a, 603.10a and 708.2a).
    pub cast_names: [Option<CardNameId>; 2],
    /// The controller on the battlefield or the stack; a card elsewhere has
    /// none.
    pub controller: Option<PlayerId>,
    pub owner: PlayerId,
    /// The object dealt damage and changed no zone. The fact names it as the
    /// source, with its characteristics as it dealt the damage.
    pub damage: Option<HistoryDamage>,
}

/// One damage from one source to one recipient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryDamage {
    pub combat: bool,
    pub amount: i64,
    /// The damaged player; none is a damaged object.
    pub player: Option<PlayerId>,
    /// The source was a permanent.
    pub permanent: bool,
    /// The source was a spell.
    pub spell: bool,
    /// The place of the source among the sources that dealt damage this
    /// turn, from one. It tells sources apart where the reference is gone.
    pub source: u32,
}

impl HistoryMove {
    /// A pair describes two participants at one instant, without a cast receipt.
    #[must_use]
    pub fn valid_pair_face(&self) -> bool {
        !self.treasure_mana && self.cast_names == [None, None] && self.consistent()
    }

    /// Every retained public name belongs to the same pinned catalog.
    #[must_use]
    pub fn valid_cast_names(&self, catalog: &vizier_content_magic::DefinitionCatalog) -> bool {
        self.consistent()
            && (!self.treasure_mana || catalog.registries.subtypes.id_for("Treasure").is_some())
            && self
                .cast_names
                .iter()
                .flatten()
                .all(|id| catalog.registries.card_names.get(*id).is_some())
    }

    /// An attack declaration names no zone and is no departure. Only a
    /// departure from the battlefield is a sacrifice, and only a move to the
    /// stack keeps the facts of a cast. Only a permanent that arrives or leaves
    /// keeps its keywords too, and only one that leaves was modified.
    #[must_use]
    pub fn consistent(&self) -> bool {
        (!self.attacked || !self.departed && self.from.is_none() && self.to.is_none())
            && (!self.sacrificed || self.departed && self.from == Some(HistoryZone::Battlefield))
            && (self.to == Some(HistoryZone::Stack) || !self.kicked)
            && (self.keywords.is_empty()
                || self.to == Some(HistoryZone::Stack)
                || self.to == Some(HistoryZone::Battlefield) && !self.departed
                || self.departed && self.from == Some(HistoryZone::Battlefield))
            && (!self.modified || self.departed && self.from == Some(HistoryZone::Battlefield))
            && (matches!(self.to, Some(HistoryZone::Stack | HistoryZone::Battlefield))
                || !self.face_down)
            && (!self.treasure_mana
                || self.to == Some(HistoryZone::Stack)
                    && !self.departed
                    && self.controller.is_some()
                    && (self.face_down || self.cast_names[0].is_some()))
            && (self.cast_names == [None, None]
                || (self.to == Some(HistoryZone::Stack) && !self.departed
                    || self.departed && self.from == Some(HistoryZone::Battlefield))
                    && !self.face_down
                    && self.controller.is_some()
                    && self.cast_names[0].is_some()
                    && self.cast_names[0] != self.cast_names[1])
            && self.keywords.windows(2).all(|pair| pair[0] < pair[1])
            && self.damage.is_none_or(|damage| {
                !(self.departed || self.attacked || self.sacrificed)
                    && self.from.is_none()
                    && self.to.is_none()
                    && damage.amount > 0
                    && damage.source > 0
                    && !(damage.permanent && damage.spell)
            })
    }
}
