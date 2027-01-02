#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! Every kind of decision that the engine can wait for.

use vizier_core::PlayerId;
use vizier_magic::OpenDecision;

macro_rules! decision_kinds {
    ($($kind:ident: $words:literal,)*) => {
        /// A kind of [`OpenDecision`]. A kind that the engine adds does not
        /// compile here until it is listed, and then not in the prompts until
        /// it has one, so that it cannot hold a table up unseen.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum DecisionKind {
            $($kind,)*
        }

        impl DecisionKind {
            #[cfg(test)]
            pub(crate) const ALL: &[Self] = &[$(Self::$kind,)*];

            pub(crate) const fn of(open: &OpenDecision) -> Self {
                match open {
                    $(OpenDecision::$kind(_) => Self::$kind,)*
                }
            }

            /// What the engine waits for, in words.
            pub(crate) const fn words(self) -> &'static str {
                match self {
                    $(Self::$kind => $words,)*
                }
            }
        }

        /// The player who answers a decision.
        pub(crate) const fn authority(open: &OpenDecision) -> PlayerId {
            match open {
                $(OpenDecision::$kind(decision) => decision.authority,)*
            }
        }
    };
}

decision_kinds! {
    Targets: "targets",
    Modes: "modes",
    Variables: "numbers",
    Value: "a value",
    ObjectChoice: "an object",
    ObjectGroup: "a group of objects",
    Payment: "a payment",
    TapState: "a tapped or untapped state",
    BasicLandType: "a basic land type",
    TextWord: "words to exchange",
    ManaAbility: "a mana ability",
    DamageOrder: "the next damage effect",
    Replacement: "a replacement effect",
    Proliferate: "what to proliferate",
    Venture: "a dungeon or a room",
    Component: "a card component",
    DiscardPlacement: "where discarded cards go",
    TriggerOrder: "the order of triggers",
}
