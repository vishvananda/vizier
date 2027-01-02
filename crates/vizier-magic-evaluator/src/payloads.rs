//! Pure evaluated-effect payloads, face-down rule tags, and action decoders
//! shared between `vizier-magic-evaluator` and `vizier-magic`.

use vizier_content_magic::{AbilityDefId, GrantedKeyword, ManaColor};
use vizier_core::PlayerId;
use vizier_magic_state::state::{
    ChosenSourceFilter, Color, CounterKindId, GameInt, ObjectReference, RuleTag, TargetRef,
    TypedValue,
};
use vizier_rules::{
    ActionKind, DamageChange, DurationKind, GrantCost, NextSpell, ObjectPredicate, PlayActions,
    PlayTerms, PlayZone, PreventedDamage, PreventionRider, ProtectedPlayers, Register, SpellChange,
};

use crate::{CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, RuntimeValue};

/// Face-down rule tags shared by evaluator and game execution.
pub const MANIFEST_FACE_DOWN: RuleTag = RuleTag(60);
pub const CLOAK_FACE_DOWN: RuleTag = RuleTag(62);
pub const TURNED_FACE_DOWN: RuleTag = RuleTag(63);
/// A 2/2 Cyberman artifact creature that an effect put face down (rule 708.2a).
pub const CYBERMAN_FACE_DOWN: RuleTag = RuleTag(64);
/// A Forest land with no other characteristics that an effect put face down.
pub const FOREST_LAND_FACE_DOWN: RuleTag = RuleTag(65);
/// A 5/5 artifact creature that an effect put face down.
pub const FIVE_FIVE_ARTIFACT_FACE_DOWN: RuleTag = RuleTag(67);

/// The layer 1b values are the same for entry and for an in-place turn.
#[must_use]
pub const fn face_down_creature_rule(profile: vizier_rules::FaceDownCreature) -> RuleTag {
    use vizier_rules::FaceDownCreature;
    match profile {
        FaceDownCreature::Plain => TURNED_FACE_DOWN,
        FaceDownCreature::Cyberman => CYBERMAN_FACE_DOWN,
        FaceDownCreature::FiveFiveArtifact => FIVE_FIVE_ARTIFACT_FACE_DOWN,
    }
}

/// The rule of each profile that an effect can name as it puts cards onto the
/// battlefield face down.
#[must_use]
pub const fn manifest_entry_profile(profile: i64) -> Option<RuleTag> {
    if profile == vizier_rules::FACE_DOWN_FOREST_LAND {
        return Some(FOREST_LAND_FACE_DOWN);
    }
    match vizier_rules::FaceDownCreature::from_tag(profile) {
        Some(creature) => Some(face_down_creature_rule(creature)),
        None => None,
    }
}

#[test]
fn creature_turn_profiles_share_values_but_exclude_land_entry_and_manifest() {
    use vizier_rules::FaceDownCreature;
    for (profile, rule) in [
        (FaceDownCreature::Plain, TURNED_FACE_DOWN),
        (FaceDownCreature::Cyberman, CYBERMAN_FACE_DOWN),
        (
            FaceDownCreature::FiveFiveArtifact,
            FIVE_FIVE_ARTIFACT_FACE_DOWN,
        ),
    ] {
        assert_eq!(FaceDownCreature::from_tag(profile.tag()), Some(profile));
        assert_eq!(face_down_creature_rule(profile), rule);
        assert_eq!(manifest_entry_profile(profile.tag()), Some(rule));
        assert_ne!(rule, MANIFEST_FACE_DOWN);
        assert_ne!(rule, CLOAK_FACE_DOWN);
    }
    assert_eq!(
        manifest_entry_profile(vizier_rules::FACE_DOWN_FOREST_LAND),
        Some(FOREST_LAND_FACE_DOWN)
    );
    assert_eq!(
        FaceDownCreature::from_tag(vizier_rules::FACE_DOWN_FOREST_LAND),
        None
    );
    assert_eq!(manifest_entry_profile(255), None);
}

#[must_use]
pub const fn color_to_mana(color: Color) -> ManaColor {
    match color {
        Color::White => ManaColor::White,
        Color::Blue => ManaColor::Blue,
        Color::Black => ManaColor::Black,
        Color::Red => ManaColor::Red,
        Color::Green => ManaColor::Green,
    }
}

#[must_use]
pub fn source_counter_kind_id_from_runtime_tag(counter: i64) -> Option<CounterKindId> {
    vizier_content_magic::CounterKind::from_runtime_tag(counter)
        .map(vizier_magic_state::counter_kind::kind_id)
}

/// A perpetual change as the program states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PerpetualRequest {
    PowerToughness {
        power: GameInt,
        toughness: GameInt,
    },
    Keyword(GrantedKeyword),
    GenericCost(GameInt),
    AnyManaToCast,
    BasePower(GameInt),
    BaseToughness(GameInt),
    /// A mask of permanent types.
    CardTypes {
        set: bool,
        mask: u8,
    },
    Subtype(String),
    /// A mask of colors.
    Colors {
        set: bool,
        mask: u8,
    },
    LoseAllAbilities,
    LoseKeyword(GrantedKeyword),
    LoseDoubleTeam,
    /// A companion of the resolving ability, which names it by its ordinal.
    Companion(u32),
    Ability(AbilityDefId),
    Intensify {
        amount: GameInt,
        cards: Intensified,
    },
}

/// Which cards one intensify instruction changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intensified {
    /// The cards of the set.
    Listed,
    /// Every card that the controller owns with the definition of the card of
    /// the set.
    Namesakes,
    /// Every Chorus card that the controller owns.
    Chorus,
}

/// What an instruction does with the named cards of a planar deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanarDeckAct {
    /// Planeswalk to all of them at once.
    Planeswalk,
    /// Planeswalk to them and stay on every face-up plane.
    PlaneswalkAndStay,
    Top,
    /// The bottom, in the order of the instruction.
    Bottom,
    BottomAtRandom,
}

impl PlanarDeckAct {
    /// The numbers of `ActionKind::PlanarDeckCards`.
    #[must_use]
    pub const fn from_number(number: i64) -> Option<Self> {
        match number {
            1 => Some(Self::Planeswalk),
            2 => Some(Self::PlaneswalkAndStay),
            3 => Some(Self::Top),
            4 => Some(Self::Bottom),
            5 => Some(Self::BottomAtRandom),
            _ => None,
        }
    }
}

/// An instruction about the planes and the planar decks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanarAct {
    Planeswalk,
    Chaos,
    /// Show the top card of the deck of the player to every player.
    RevealTop,
    /// Put the top card of that deck on its bottom.
    TopToBottom,
}

/// One evaluated play grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayGrantRequested {
    pub cards: Vec<ObjectReference>,
    pub player: PlayerId,
    pub duration: DurationKind,
    /// Where the cards are as the permission is given.
    pub zone: PlayZone,
    pub actions: PlayActions,
    pub terms: PlayTerms,
    pub predicate: Option<ObjectPredicate>,
    /// The subtype words that the predicate reads, by position.
    pub words: Vec<String>,
    /// How many of the cards can be played; `None` is each of them.
    pub uses: Option<u8>,
    /// The cost change of a spell that is cast by this grant.
    pub cost: Option<GrantCost>,
    /// The ability that names the delayed ability of each use.
    pub used: Option<AbilityDefId>,
}

/// Extract a play-grant duration from an evaluated register value.
///
/// # Errors
/// Returns `EvaluationError::UnsupportedOperation` when the value is not a duration.
pub fn play_grant_duration_value(value: &RuntimeValue) -> Result<DurationKind, EvaluationError> {
    if let RuntimeValue::Duration(duration) = value {
        Ok(duration.clone())
    } else {
        Err(EvaluationError::UnsupportedOperation("EmitPlayPermission"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PowerDamageSources {
    ToTarget {
        sources: Vec<TargetRef>,
        recipient: TargetRef,
        /// The damage of each dealer, when it is not the dealer's power.
        amount: Option<i64>,
    },
    ToThemselves(Vec<ObjectReference>),
    /// Each dealer deals the amount to its own controller.
    ToControllers {
        sources: Vec<ObjectReference>,
        amount: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpellChangeSubject {
    /// The next spell that this player casts and the description accepts.
    Next(PlayerId),
    Spell(ObjectReference),
}

/// The evaluated operands of one `ChangeSpell` operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellChangeRequested {
    pub subject: SpellChangeSubject,
    pub inputs: Vec<Register>,
    /// The subtype words that the inputs after the subject hold.
    pub words: Vec<String>,
    /// The number that a change reads, as the effect is created.
    pub amount: Option<i64>,
    pub next: Option<NextSpell>,
    pub changes: Vec<SpellChange>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleQuerySubject {
    Player(PlayerId),
    Object(ObjectReference),
    DirectedAttack(ObjectReference, PlayerId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchOptionalPaymentSpec {
    pub opponents_only: bool,
    pub sacrifice_source: bool,
}

/// One side of the damage as a resolution names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SideOperand {
    Any,
    Bound(TargetRef),
    /// The output register of the program's selection that describes the
    /// objects.
    Described(u16),
    /// Such a set of sources, and the value of one input register of its
    /// predicate, which the effect keeps (rule 608.2h).
    DescribedKeeping {
        set: u16,
        register: u16,
        value: TypedValue,
    },
    /// The chosen source and the properties that it must still have when
    /// it would deal damage (rule 609.7b). No object could be chosen: the
    /// effect has nothing to apply to.
    Chosen {
        source: Option<ObjectReference>,
        filter: ChosenSourceFilter,
    },
    /// The controller of the damage's source, as a redirection destination.
    SourceController,
}

/// What happens to the damage instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DamageOutcome {
    Change(DamageChange),
    Redirect(TargetRef),
    /// The controller of the damage's source takes the damage instead.
    RedirectToSourceController,
}

/// A damage effect that a resolution creates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageEffectRequest {
    pub damage: PreventedDamage,
    pub outcome: DamageOutcome,
    /// The players among the recipients, relative to the controller.
    pub players: ProtectedPlayers,
    pub source: SideOperand,
    pub recipient: SideOperand,
    /// How much of the damage the effect still applies to. All of it is the
    /// largest integer.
    pub budget: i64,
    /// The effect ends after the first damage that it applies to (rule 615.8).
    pub next_time: bool,
    pub rider: PreventionRider,
    /// The announced target that the event body of the rider names.
    pub rider_target: Option<TargetRef>,
    pub duration: DurationKind,
}

impl DamageEffectRequest {
    /// An effect with nothing to apply to creates nothing.
    #[must_use]
    pub const fn effect_count(&self) -> usize {
        if self.budget > 0 && !matches!(self.source, SideOperand::Chosen { source: None, .. }) {
            1
        } else {
            0
        }
    }

    /// The colors that the chosen source must have, as the text states them.
    pub fn chosen_colors_mut(&mut self) -> Option<&mut u8> {
        if let SideOperand::Chosen {
            filter: ChosenSourceFilter::Color(colors),
            ..
        } = &mut self.source
        {
            Some(colors)
        } else {
            None
        }
    }
}

pub(crate) fn evaluate_ascend_action(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Ascend));
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Ascend {
        player: crate::player_value(registers, player.index)?,
    }));
    Ok(())
}

pub(crate) fn evaluate_bolster_action(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [controller, amount] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Bolster));
    };
    let amount = u16::try_from(crate::int_value(registers, amount.index)?)
        .map_err(|_| EvaluationError::UnsupportedAction(ActionKind::Bolster))?;
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Bolster {
        controller: crate::player_value(registers, controller.index)?,
        amount,
    }));
    Ok(())
}

pub(crate) fn evaluate_initiative_action(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, designation] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::TakeExclusiveDesignation,
        ));
    };
    if crate::int_value(registers, designation.index)? != 1 {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::TakeExclusiveDesignation,
        ));
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::TakeInitiative {
            player: crate::player_value(registers, player.index)?,
        },
    ));
    Ok(())
}

pub(crate) fn evaluate_monarch_action(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::BecomeMonarch,
        ));
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::BecomeMonarch {
        player: crate::player_value(registers, player.index)?,
    }));
    Ok(())
}

pub(crate) fn evaluate_speed_action(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::IncreaseSpeed,
        ));
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::IncreaseSpeed {
        player: crate::player_value(registers, player.index)?,
    }));
    Ok(())
}
