//! "With flashback", "with a morph ability": the candidate has a keyword of a
//! family, with any cost or parameter (rule 702).

use oracle_ir_grammar::model::ir;
use vizier_content_magic::HexproofFromQuality;
use vizier_rules::{KeywordFamilyFact, ObjectPredicate};

use super::Inputs;
use crate::GrantedKeyword;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};

fn has(keyword: GrantedKeyword) -> ObjectPredicate {
    ObjectPredicate::Keyword(keyword.runtime_tag())
}

pub(super) fn family(
    lowering: &mut Lowering,
    inputs: &Inputs,
    family: &ir::KeywordFamily,
) -> Lowered<ObjectPredicate> {
    use ir::KeywordFamily as K;
    let mut refuse = |capability| Err(lowering.refuse("KeywordFamily", family, capability));
    // A printed cost is a fact of a card. A permanent that copies another
    // has the costs of the other one, which the engine does not record.
    let cards = inputs.reads.card_subtypes;
    let fact = match family {
        K::Flashback => KeywordFamilyFact::Flashback,
        K::Disturb => KeywordFamilyFact::Disturb,
        K::Freerunning => KeywordFamilyFact::Freerunning,
        K::Kicker => KeywordFamilyFact::Kicker,
        K::Mutate => KeywordFamilyFact::Mutate,
        K::LevelUp => {
            if inputs.reads.live_permanents {
                return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::LevelUp));
            }
            return refuse(NodeCapability::Engine("level up on a live permanent"));
        }
        K::Cycling => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Cycling)),
        K::Morph => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Morph)),
        K::Disguise => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Disguise)),
        K::Toxic => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Toxic)),
        K::Decayed => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Decayed)),
        K::Unearth => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Unearth)),
        K::Modular => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Modular)),
        K::Fading => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Fading)),
        K::Exhaust => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Exhaust)),
        K::Embalm => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Embalm)),
        K::Eternalize => {
            return Ok(ObjectPredicate::KeywordFamily(
                KeywordFamilyFact::Eternalize,
            ));
        }
        K::Warp => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Warp)),
        K::Blitz => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Blitz)),
        K::Foretell => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Foretell)),
        K::DoctorsCompanion => KeywordFamilyFact::DoctorsCompanion,
        K::Phasing => return Ok(has(GrantedKeyword::Phasing)),
        K::Hexproof => {
            let mut members = vec![
                has(GrantedKeyword::Hexproof),
                has(GrantedKeyword::HexproofFromDescribed),
            ];
            members.extend(
                HexproofFromQuality::ALL
                    .into_iter()
                    .map(|quality| has(GrantedKeyword::HexproofFrom(quality))),
            );
            return Ok(ObjectPredicate::Any(members));
        }
        K::BandsWithOthers => {
            return Ok(ObjectPredicate::Any(vec![
                has(GrantedKeyword::BandsWithOther),
                has(GrantedKeyword::BandsWithOtherLegendary),
            ]));
        }
        K::Ward | K::Protection => {
            return refuse(NodeCapability::Engine(
                "ward or protection of every quality",
            ));
        }
        K::Landwalk => return refuse(NodeCapability::Engine("landwalk of every quality")),
        K::Suspend => {
            return refuse(NodeCapability::Engine(
                "suspend ability that an effect gives",
            ));
        }
        K::Convoke => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Convoke)),
        K::Cascade => return Ok(ObjectPredicate::KeywordFamily(KeywordFamilyFact::Cascade)),
        // The keyword list of a face also holds words that its text only
        // mentions, so it is no fact about the object.
        K::CumulativeUpkeep
        | K::Soulbond
        | K::Awaken
        | K::Rampage
        | K::Madness
        | K::StartYourEngines
        | K::Partner
        | K::Vanishing => {
            return refuse(NodeCapability::Engine(
                "ability that no compiled card marks with this keyword",
            ));
        }
    };
    if cards {
        Ok(ObjectPredicate::KeywordFamily(fact))
    } else {
        refuse(NodeCapability::Engine(
            "printed cost of a permanent or spell",
        ))
    }
}
