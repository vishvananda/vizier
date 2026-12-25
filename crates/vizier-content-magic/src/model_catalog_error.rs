use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogError {
    Capacity,
    DuplicateOracleId,
    DuplicateLocalCardId,
    InvalidReference,
    MissingFace,
    UnsupportedManaSymbol,
    UnsupportedNumberExpr,
    MissingSemantic,
    IncompleteSpecializeFamily,
}

impl fmt::Display for CatalogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Capacity => "definition catalog exceeds u32 capacity",
            Self::DuplicateOracleId => "duplicate Oracle ID",
            Self::DuplicateLocalCardId => "duplicate local card revision",
            Self::InvalidReference => "definition catalog contains an invalid reference",
            Self::MissingFace => "compiled card has no face",
            Self::UnsupportedManaSymbol => "unsupported mana symbol",
            Self::UnsupportedNumberExpr => "unsupported numeric characteristic expression",
            Self::MissingSemantic => "ruleset is missing a required semantic entry",
            Self::IncompleteSpecializeFamily => {
                "a card that can specialize needs its five specialized versions in the same catalog"
            }
        })
    }
}

impl std::error::Error for CatalogError {}
