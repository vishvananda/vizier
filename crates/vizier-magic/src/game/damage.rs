#[path = "damage_odd_replacement.rs"]
pub(in crate::game) mod odd_replacement;

use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::state::{
    DamageRecipient, DamageSourceAssignment, ObjectReference, ObjectRole, TargetRef,
};
use vizier_core::ObjectId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum PowerDamageSources {
    ToTarget {
        sources: Vec<TargetRef>,
        recipient: TargetRef,
        /// The damage of each dealer, when it is not the dealer's power.
        amount: Option<i64>,
    },
    ToThemselves(Vec<ObjectReference>),
}

impl MagicEngine {
    pub(super) fn damage_recipient(
        &self,
        target: &TargetRef,
        amount: i64,
    ) -> Result<Option<DamageRecipient>, EngineFault> {
        self.rules_query().damage_recipient(target, amount)
    }
    pub(super) fn plan_damage_from_each(
        &self,
        proposal: &PowerDamageSources,
        assignments: &mut Vec<DamageSourceAssignment>,
    ) -> Result<(), EngineFault> {
        match proposal {
            PowerDamageSources::ToTarget {
                sources,
                recipient,
                amount,
            } => {
                for source in sources {
                    let TargetRef::Object(source) = source else {
                        return Err(EngineFault::InvalidResolutionEffect);
                    };
                    match amount {
                        Some(amount) => self.rules_query().append_power_damage(
                            *source,
                            recipient,
                            *amount,
                            assignments,
                        )?,
                        None => self.plan_power_damage_from(*source, recipient, assignments)?,
                    }
                }
            }
            PowerDamageSources::ToThemselves(sources) => {
                for source in sources {
                    let ObjectReference::Live(source) = source else {
                        return Err(EngineFault::InvalidResolutionEffect);
                    };
                    self.plan_power_damage_from(*source, &TargetRef::Object(*source), assignments)?;
                }
            }
        }
        Ok(())
    }

    fn plan_power_damage_from(
        &self,
        source: ObjectId,
        recipient: &TargetRef,
        assignments: &mut Vec<DamageSourceAssignment>,
    ) -> Result<(), EngineFault> {
        if let Some(power) = self.power(source) {
            self.rules_query().append_power_damage(
                source,
                recipient,
                power.get().max(0),
                assignments,
            )?;
        }
        Ok(())
    }
}

impl RulesQuery<'_> {
    pub(super) fn append_power_damage(
        &self,
        source: ObjectId,
        recipient: &TargetRef,
        power: i64,
        assignments: &mut Vec<DamageSourceAssignment>,
    ) -> Result<(), EngineFault> {
        if let Some(damage) = self.damage_recipient(recipient, power)? {
            let deathtouch = self
                .pack
                .catalog()
                .registries
                .keywords
                .id_for("Deathtouch")
                .is_some_and(|keyword| {
                    self.current_characteristics_shared(source)
                        .is_ok_and(|characteristics| characteristics.keywords.contains(&keyword))
                });
            assignments.push(DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat: false,
                deathtouch,
                infect: None,
                recipients: vec![damage],
                exceptions: crate::state::DamageExceptions::default(),
            });
        }
        Ok(())
    }

    pub(super) fn damage_recipient(
        &self,
        target: &TargetRef,
        amount: i64,
    ) -> Result<Option<DamageRecipient>, EngineFault> {
        if amount < 0 {
            return Err(EngineFault::ProgramEvaluation);
        }
        if amount == 0 {
            return Ok(None);
        }
        match target {
            TargetRef::Player(player) => {
                Ok(self.player_is_playing(*player).then_some(DamageRecipient::Player {
                    game: self.address().game,
                    player: *player,
                    amount: amount.into(),
                }))
            }
            TargetRef::Object(object) => Ok(self
                .object(*object)
                .filter(|value| matches!(&value.role, ObjectRole::Permanent(permanent) if !permanent.phased_out))
                .map(|_| DamageRecipient::Object {
                    object: *object,
                    amount: amount.into(),
                })),
            TargetRef::Team(_) => Err(EngineFault::UnsupportedTeamTarget),
        }
    }
}
