//! Owner of `ir::Mechanic`: a keyword ability the rules define, with its
//! parameters.
//!
//! A mechanic that the face prints and that the engine applies from the
//! face's keyword list lowers to that keyword. A mechanic that adds an
//! ability, or that carries a cost, an amount or a filter, waits for its own
//! lowering.

use oracle_ir_grammar::model::ir;

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::NodeAbility;
use super::keyword::NodeKeyword;
use super::mechanic_cast::{self, NodeDeclaration};
use super::mechanic_ripple;

const TYPE: &str = "Ability";

/// Intrinsic mechanic tags used by continuous grants. Parameters cannot be
/// discarded: a malformed mechanic must remain a refusal.
pub(super) fn granted_keyword(
    lowering: &mut Lowering,
    ability: &ir::Ability,
) -> Lowered<crate::GrantedKeyword> {
    if let ir::Ability::Mechanic {
        mechanic,
        cost: None,
        amount: None,
        filter: None,
    } = ability
    {
        if matches!(mechanic, ir::Mechanic::Banding) {
            return Ok(crate::GrantedKeyword::Banding);
        }
        if matches!(mechanic, ir::Mechanic::Phasing) {
            return Ok(crate::GrantedKeyword::Phasing);
        }
    }
    Err(lowering.refuse(
        TYPE,
        ability,
        NodeCapability::Engine("keyword that a temporary effect cannot grant"),
    ))
}

/// Lower a printed mechanic.
///
/// A keyword with no parameters of its own is a keyword of the face and
/// compiles to no ability (rule 702.1). A parameter the lowering does not
/// read refuses the ability.
pub(super) fn declared(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    mechanic: ir::Mechanic,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let name = match mechanic {
        ir::Mechanic::Station => return super::station::declaration(lowering, ability, parameters),
        ir::Mechanic::ReadAhead => {
            return super::saga::read_ahead(lowering, ability, parameters);
        }
        ir::Mechanic::Foretell => return mechanic_cast::foretell(lowering, ability, parameters),
        ir::Mechanic::SplitSecond => {
            return mechanic_cast::split_second(lowering, ability, parameters);
        }
        ir::Mechanic::Affinity => return mechanic_cast::affinity(lowering, ability, parameters),
        ir::Mechanic::Cascade => return mechanic_cast::cascade(lowering, ability, parameters),
        ir::Mechanic::Rebound => return mechanic_cast::rebound(lowering, ability, parameters),
        ir::Mechanic::Suspend => return mechanic_cast::suspend(lowering, ability, parameters),
        ir::Mechanic::Madness => return mechanic_cast::madness(lowering, ability, parameters),
        ir::Mechanic::Evoke => return mechanic_cast::evoke(lowering, ability, parameters),
        // `mechanic_trigger` lowers storm before the declaration is read.
        ir::Mechanic::Storm => {
            return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("storm")));
        }
        ir::Mechanic::Morph => return mechanic_cast::morph(lowering, ability, parameters),
        ir::Mechanic::MoreThanMeetsTheEye => {
            return mechanic_cast::alternative(
                lowering,
                ability,
                parameters,
                "More Than Meets the Eye",
                NodeDeclaration::ConvertedCast,
            );
        }
        ir::Mechanic::LivingMetal => {
            if !parameters.is_empty() || !lowering.battlefield_only() {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Slot("living metal parameters"),
                ));
            }
            let effect = crate::StaticPermanentEffect::ChangeCardTypes {
                card_types: vec![crate::PermanentType::Creature],
                subtype: None,
                type_change: crate::CardTypeChangeMode::RetainExisting,
            };
            let program =
                crate::compiler_static_selected::static_selected_permanent_effects_program(&[
                    effect,
                ]);
            let mut contribution =
                super::static_ability::source_contribution(program, Vec::new(), false);
            contribution
                .contribution
                .as_mut()
                .expect("source contribution")
                .condition = Some(crate::EffectCondition::SourceControllerIsActivePlayer);
            return Ok(NodeAbility::Group(Box::new(super::group::NodeGroup {
                kind: super::group::GroupKind::Mechanic,
                keyword: "Living metal",
                listed: false,
                declaration: None,
                parts: vec![super::group::NodePart::new(
                    NodeAbility::Static(contribution),
                    "keyword.living_metal",
                    "continuous.living_metal",
                )],
                catalog: None,
            })));
        }
        ir::Mechanic::Megamorph => return mechanic_cast::megamorph(lowering, ability, parameters),
        ir::Mechanic::Disguise => return mechanic_cast::disguise(lowering, ability, parameters),
        ir::Mechanic::Surge => return mechanic_cast::surge(lowering, ability, parameters),
        ir::Mechanic::Plot => return mechanic_cast::plot(lowering, ability, parameters),
        ir::Mechanic::Ninjutsu => {
            return mechanic_cast::ninjutsu(lowering, ability, parameters, false);
        }
        ir::Mechanic::CommanderNinjutsu => {
            return mechanic_cast::ninjutsu(lowering, ability, parameters, true);
        }
        ir::Mechanic::SpliceOnto => {
            return mechanic_cast::splice(lowering, ability, parameters);
        }
        ir::Mechanic::Scavenge => {
            return super::mechanic_scavenge::lower(lowering, ability, parameters);
        }
        ir::Mechanic::Buyback => return mechanic_cast::buyback(lowering, ability, parameters),
        ir::Mechanic::Unearth => return mechanic_cast::unearth(lowering, ability, parameters),
        ir::Mechanic::WebSlinging => {
            return mechanic_cast::web_slinging(lowering, ability, parameters);
        }
        ir::Mechanic::Dash => return mechanic_cast::dash(lowering, ability, parameters),
        ir::Mechanic::Warp => return mechanic_cast::warp(lowering, ability, parameters),
        ir::Mechanic::Emerge => return mechanic_cast::emerge(lowering, ability, parameters),
        ir::Mechanic::Blitz => return mechanic_cast::blitz(lowering, ability, parameters),
        ir::Mechanic::Bestow | ir::Mechanic::BestowX => {
            return mechanic_cast::bestow(lowering, ability, parameters);
        }
        ir::Mechanic::Mutate => {
            return mechanic_cast::alternative(
                lowering,
                ability,
                parameters,
                "Mutate",
                NodeDeclaration::Mutate,
            );
        }
        ir::Mechanic::Escape => return mechanic_cast::escape(lowering, ability, parameters),
        ir::Mechanic::BasicMayhem => {
            return mechanic_cast::basic_mayhem(lowering, ability, parameters);
        }
        ir::Mechanic::Mayhem => {
            return mechanic_cast::alternative(lowering, ability, parameters, "Mayhem", |cost| {
                NodeDeclaration::Mayhem(Some(cost))
            });
        }
        ir::Mechanic::Freerunning | ir::Mechanic::FreerunningX => {
            return mechanic_cast::alternative(
                lowering,
                ability,
                parameters,
                "Freerunning",
                NodeDeclaration::Freerunning,
            );
        }
        ir::Mechanic::Harmonize => {
            return mechanic_cast::alternative(
                lowering,
                ability,
                parameters,
                "Harmonize",
                NodeDeclaration::Harmonize,
            );
        }
        ir::Mechanic::Prowl => {
            return mechanic_cast::alternative(
                lowering,
                ability,
                parameters,
                "Prowl",
                NodeDeclaration::Prowl,
            );
        }
        ir::Mechanic::Sneak => {
            return mechanic_cast::alternative(
                lowering,
                ability,
                parameters,
                "Sneak",
                NodeDeclaration::Sneak,
            );
        }
        ir::Mechanic::Spectacle => {
            return mechanic_cast::alternative(
                lowering,
                ability,
                parameters,
                "Spectacle",
                NodeDeclaration::Spectacle,
            );
        }
        ir::Mechanic::Disturb => {
            return mechanic_cast::alternative(
                lowering,
                ability,
                parameters,
                "Disturb",
                NodeDeclaration::Disturb,
            );
        }
        ir::Mechanic::Miracle => return mechanic_cast::miracle(lowering, ability, parameters),
        // Rule 702.132: assist lets another player pay generic mana.
        ir::Mechanic::Assist => "Assist",
        // Rule 702.131: ascend checks for the city's blessing.
        ir::Mechanic::Ascend => "Ascend",
        // Rule 702.166: bargain is an optional additional cost.
        ir::Mechanic::Bargain => "Bargain",
        // Rule 702.22: banding changes combat damage assignment and
        // attacker grouping.
        ir::Mechanic::Banding => "Banding",
        // Rule 702.51: convoke lets creatures help pay.
        ir::Mechanic::Convoke => "Convoke",
        // Rule 702.145: day and night begin with a permanent that has
        // either word.
        ir::Mechanic::Daybound => "Daybound",
        ir::Mechanic::Nightbound => "Nightbound",
        // Rule 702.66: delve exiles cards from the graveyard to pay.
        ir::Mechanic::Delve => "Delve",
        // Rule 702.126: improvise lets artifacts help pay.
        ir::Mechanic::Improvise => "Improvise",
        // Rule 702.133: jump-start casts a card from the graveyard.
        ir::Mechanic::JumpStart => "Jump-start",
        // Rule 702.26: phasing moves a permanent in and out of play.
        ir::Mechanic::Phasing => "Phasing",
        // Rule 702.81: retrace casts a card from the graveyard by
        // discarding a land.
        ir::Mechanic::Retrace => "Retrace",
        // Rule 702.179: start your engines! sets a player's speed.
        ir::Mechanic::StartYourEngines => "Start your engines!",
        // Rule 702.89: umbra armor protects the enchanted permanent.
        ir::Mechanic::UmbraArmor => "Umbra armor",
        // Rule 702.195: storied.
        ir::Mechanic::Storied => "Storied",
        // The face binder checks both halves and their spell types.
        ir::Mechanic::Aftermath => "Aftermath",
        ir::Mechanic::Fuse => "Fuse",
        ir::Mechanic::Specialize => {
            let zone = crate::AbilityZone::Battlefield;
            return super::specialize::lower(lowering, ability, parameters, zone);
        }
        ir::Mechanic::SpecializeFromGraveyard => {
            let zone = crate::AbilityZone::Graveyard;
            return super::specialize::lower(lowering, ability, parameters, zone);
        }
        // A program that reads the intensity adds to the printed number, so
        // the declaration compiles to no ability.
        ir::Mechanic::StartingIntensity
            if matches!(parameters.amount, Some(ir::Expr::Constant(_)))
                && parameters.cost.is_none()
                && parameters.filter.is_none() =>
        {
            return Ok(NodeAbility::Keyword(NodeKeyword { name: "Intensity" }));
        }
        ir::Mechanic::StartingIntensity => {
            return gap(lowering, ability, "starting intensity that is no constant");
        }
        // Rule 702.106: a conspiracy starts face down in the command zone
        // with a secretly chosen card name.
        ir::Mechanic::HiddenAgenda => {
            return Ok(NodeAbility::Keyword(NodeKeyword {
                name: "Hidden agenda",
            }));
        }
        // Rule 702.106f: two names, one of which a cast of the other finds.
        ir::Mechanic::DoubleAgenda => {
            return gap(lowering, ability, "no conspiracy with two chosen names");
        }
        ir::Mechanic::BeamMeUp => {
            return super::beam_me_up::lower(lowering, ability, parameters);
        }
        // Rule 702.33h and rule 123: the kicked spell takes a sticker.
        ir::Mechanic::StickerKicker => return gap(lowering, ability, "no sticker sheets"),
        // Rule 702.158: a sector for each creature, chosen as a state-based
        // action.
        ir::Mechanic::SpaceSculptor => {
            return gap(lowering, ability, "no sectors of the battlefield");
        }
        // Rule 702.141: one token copy for each opponent.
        ir::Mechanic::Encore => "Encore",
        ir::Mechanic::Demonstrate => return Ok(super::mechanic_trigger::demonstrate()),
        ir::Mechanic::Impending => {
            return mechanic_cast::impending(lowering, ability, parameters);
        }
        ir::Mechanic::Ripple => return mechanic_ripple::printed(lowering, ability, parameters),
        // Rule 702.125: undaunted costs {1} less for each opponent.
        ir::Mechanic::Undaunted => "Undaunted",
        ir::Mechanic::Gravestorm => "Gravestorm",
        ir::Mechanic::Fortify => "Fortify",
        ir::Mechanic::Equip => {
            return gap(
                lowering,
                ability,
                "equip of a permanent that is not a creature",
            );
        }
        ir::Mechanic::TrampleOverPlaneswalkers => {
            return gap(lowering, ability, "excess damage past a planeswalker");
        }
        ir::Mechanic::Absorb => {
            return gap(lowering, ability, "prevention of damage from each source");
        }
        ir::Mechanic::AuraSwamp => {
            return gap(lowering, ability, "exchange of an Aura with a card in hand");
        }
        ir::Mechanic::Transfigure => "Transfigure",
        // Rule 107.3a: the spell announces X when its mana cost has one, and
        // the surge cost reads the same X.
        ir::Mechanic::SurgeX if lowering.mana_x => {
            return mechanic_cast::surge(lowering, ability, parameters);
        }
        ir::Mechanic::SurgeX | ir::Mechanic::ForetellX => {
            return gap(
                lowering,
                ability,
                "announced X of an alternative cost whose mana cost has none",
            );
        }
        ir::Mechanic::Exalted
        | ir::Mechanic::Myriad
        | ir::Mechanic::Persist
        | ir::Mechanic::Undying
        | ir::Mechanic::Soulbond
        | ir::Mechanic::Evolve
        | ir::Mechanic::DoubleTeam
        | ir::Mechanic::Exploit
        | ir::Mechanic::LivingWeapon
        | ir::Mechanic::Mentor
        | ir::Mechanic::JobSelect
        | ir::Mechanic::Decayed
        | ir::Mechanic::Extort
        | ir::Mechanic::BattleCry
        | ir::Mechanic::BasicSuspend
        | ir::Mechanic::ForMirrodin
        | ir::Mechanic::Sunburst
        | ir::Mechanic::Compleated
        | ir::Mechanic::Melee
        | ir::Mechanic::Enlist
        | ir::Mechanic::Riot
        | ir::Mechanic::Unleash
        | ir::Mechanic::Conspire
        | ir::Mechanic::Training
        | ir::Mechanic::Ravenous
        | ir::Mechanic::Haunt
        | ir::Mechanic::Increment
        | ir::Mechanic::Provoke
        | ir::Mechanic::Dethrone
        | ir::Mechanic::Ingest
        | ir::Mechanic::Vanishing
        | ir::Mechanic::BloodthirstX
        | ir::Mechanic::CasualtyX
        | ir::Mechanic::Kicker
        | ir::Mechanic::CumulativeUpkeep
        | ir::Mechanic::Echo
        | ir::Mechanic::Offspring
        | ir::Mechanic::Reconfigure
        | ir::Mechanic::Replicate
        | ir::Mechanic::Multikicker
        | ir::Mechanic::Embalm
        | ir::Mechanic::Squad
        | ir::Mechanic::Transmute
        | ir::Mechanic::Outlast
        | ir::Mechanic::Eternalize
        | ir::Mechanic::WarpX
        | ir::Mechanic::EmergeFromArtifact
        | ir::Mechanic::Bushido
        | ir::Mechanic::Firebending
        | ir::Mechanic::Saddle
        | ir::Mechanic::Soulshift
        | ir::Mechanic::Modular
        | ir::Mechanic::Bloodthirst
        | ir::Mechanic::Casualty
        | ir::Mechanic::Mobilize
        | ir::Mechanic::Dredge
        | ir::Mechanic::AnnihilatorX
        | ir::Mechanic::Toxic
        | ir::Mechanic::Renown
        | ir::Mechanic::VanishingEnters
        | ir::Mechanic::Annihilator
        | ir::Mechanic::Fading
        | ir::Mechanic::Fabricate
        | ir::Mechanic::Hideaway
        | ir::Mechanic::Rampage
        | ir::Mechanic::Afflict
        | ir::Mechanic::Graft
        | ir::Mechanic::Afterlife
        | ir::Mechanic::Tribute
        | ir::Mechanic::Amplify
        | ir::Mechanic::Poisonous
        | ir::Mechanic::Frenzy
        | ir::Mechanic::Champion
        | ir::Mechanic::BandsWithOthers
        | ir::Mechanic::Reinforce
        | ir::Mechanic::Recover
        | ir::Mechanic::Devour
        | ir::Mechanic::Flashback => return gap(lowering, ability, "keyword without an owner"),
    };
    if !parameters.is_empty() {
        let gap = super::mechanic_trigger::parameter_gap(parameters.amount);
        return Err(lowering.refuse(TYPE, ability, gap));
    }
    Ok(NodeAbility::Keyword(NodeKeyword { name }))
}

/// The refusal of a keyword that has no engine part.
fn gap(lowering: &mut Lowering, ability: &ir::Ability, name: &'static str) -> Lowered<NodeAbility> {
    Err(lowering.refuse(TYPE, ability, NodeCapability::Engine(name)))
}

/// The cost, amount and filter a mechanic carries.
#[derive(Clone, Copy)]
pub(super) struct Parameters<'a> {
    pub cost: Option<&'a ir::Cost>,
    pub amount: Option<&'a ir::Expr>,
    pub filter: Option<&'a ir::ObjectFilter>,
}

impl Parameters<'_> {
    pub(super) fn is_empty(&self) -> bool {
        self.cost.is_none() && self.amount.is_none() && self.filter.is_none()
    }
}
