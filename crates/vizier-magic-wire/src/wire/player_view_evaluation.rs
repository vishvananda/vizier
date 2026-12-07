//! Rules-derived evaluation facts on the player view's battlefield handles.

use std::collections::BTreeMap;

use vizier_magic::{EvaluationCreature, EvaluationKeyword, EvaluationPermanentKind};
use vizier_protocol::vizier::{core::v1 as core, recipient::v1 as wire};

use super::PlayerViewCodecError;

pub(super) fn encode(
    facts: &BTreeMap<u64, EvaluationPermanentKind>,
) -> wire::PlayerEvaluationFacts {
    use wire::player_evaluation_permanent::Kind;
    wire::PlayerEvaluationFacts {
        permanents: facts
            .iter()
            .map(|(handle, kind)| wire::PlayerEvaluationPermanent {
                object: Some(core::ViewHandle { value: *handle }),
                kind: Some(match kind {
                    EvaluationPermanentKind::Creature(creature) => {
                        Kind::Creature(wire::PlayerEvaluationCreature {
                            settled_power: creature.power,
                            settled_toughness: creature.toughness,
                            untaps_normally: creature.untaps_normally,
                            blockers: creature.blockers,
                            opposing_creatures: creature.opposing_creatures,
                            keywords: EvaluationKeyword::ALL
                                .iter()
                                .filter(|keyword| creature.keywords.contains(**keyword))
                                .map(|keyword| keyword_tag(*keyword))
                                .collect(),
                        })
                    }
                    EvaluationPermanentKind::Land => Kind::Land(true),
                    EvaluationPermanentKind::Attachment => Kind::Attachment(true),
                    EvaluationPermanentKind::Other { mana_value } => {
                        Kind::OtherManaValue(*mana_value)
                    }
                }),
            })
            .collect(),
    }
}

pub(super) fn decode(
    message: wire::PlayerEvaluationFacts,
) -> Result<BTreeMap<u64, EvaluationPermanentKind>, PlayerViewCodecError> {
    use wire::player_evaluation_permanent::Kind;
    let mut facts = BTreeMap::new();
    for row in message.permanents {
        let handle = row
            .object
            .ok_or(PlayerViewCodecError::MissingField(
                "evaluation.permanent.object",
            ))?
            .value;
        if handle == 0
            || facts
                .last_key_value()
                .is_some_and(|(last, _)| *last >= handle)
        {
            return Err(PlayerViewCodecError::InvalidField(
                "evaluation.permanent.object",
            ));
        }
        let kind = match row.kind.ok_or(PlayerViewCodecError::MissingField(
            "evaluation.permanent.kind",
        ))? {
            Kind::Creature(creature) => {
                let mut last = 0;
                let mut keywords = Vec::new();
                for value in creature.keywords {
                    if value <= last {
                        return Err(PlayerViewCodecError::InvalidField("evaluation.keywords"));
                    }
                    last = value;
                    keywords.push(keyword_from_tag(value)?);
                }
                EvaluationPermanentKind::Creature(EvaluationCreature {
                    power: creature.settled_power,
                    toughness: creature.settled_toughness,
                    untaps_normally: creature.untaps_normally,
                    blockers: creature.blockers,
                    opposing_creatures: creature.opposing_creatures,
                    keywords: keywords.into_iter().collect(),
                })
            }
            Kind::Land(true) => EvaluationPermanentKind::Land,
            Kind::Attachment(true) => EvaluationPermanentKind::Attachment,
            Kind::OtherManaValue(mana_value) => EvaluationPermanentKind::Other { mana_value },
            Kind::Land(false) | Kind::Attachment(false) => {
                return Err(PlayerViewCodecError::InvalidField(
                    "evaluation.permanent.kind",
                ));
            }
        };
        facts.insert(handle, kind);
    }
    Ok(facts)
}

const fn keyword_tag(keyword: EvaluationKeyword) -> i32 {
    match keyword {
        EvaluationKeyword::FirstStrike => 1,
        EvaluationKeyword::Trample => 2,
        EvaluationKeyword::Indestructible => 3,
        EvaluationKeyword::Defender => 4,
        EvaluationKeyword::Banding => 5,
    }
}

fn keyword_from_tag(value: i32) -> Result<EvaluationKeyword, PlayerViewCodecError> {
    match value {
        1 => Ok(EvaluationKeyword::FirstStrike),
        2 => Ok(EvaluationKeyword::Trample),
        3 => Ok(EvaluationKeyword::Indestructible),
        4 => Ok(EvaluationKeyword::Defender),
        5 => Ok(EvaluationKeyword::Banding),
        _ => Err(PlayerViewCodecError::InvalidField("evaluation.keywords")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_magic::EvaluationKeywords;

    #[test]
    fn creature_facts_round_trip_and_reject_unknown_keywords() {
        let creature = EvaluationPermanentKind::Creature(EvaluationCreature {
            power: 4,
            toughness: 5,
            untaps_normally: false,
            blockers: 2,
            opposing_creatures: 3,
            keywords: [EvaluationKeyword::FirstStrike, EvaluationKeyword::Banding]
                .into_iter()
                .collect::<EvaluationKeywords>(),
        });
        let facts = BTreeMap::from([(11, creature)]);
        let wire = encode(&facts);
        assert_eq!(decode(wire.clone()), Ok(facts));
        let mut invalid = wire;
        let Some(wire::player_evaluation_permanent::Kind::Creature(creature)) =
            &mut invalid.permanents[0].kind
        else {
            panic!("creature")
        };
        creature.keywords.push(99);
        assert_eq!(
            decode(invalid),
            Err(PlayerViewCodecError::InvalidField("evaluation.keywords"))
        );
    }
}
