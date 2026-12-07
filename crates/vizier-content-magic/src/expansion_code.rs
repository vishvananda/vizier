use std::fmt;
use std::str::FromStr;

/// A canonical packed paper expansion identifier.
///
/// The fixed-width representation keeps expansion membership typed and
/// bounded in runtime card definitions instead of carrying source strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExpansionCode(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpansionCodeError;

impl ExpansionCode {
    const ANTIQUITIES: u64 = u64::from_le_bytes(*b"ATQ\0\0\0\0\0");
    const ARABIAN_NIGHTS: u64 = u64::from_le_bytes(*b"ARN\0\0\0\0\0");

    /// Builds a canonical expansion code from its artifact representation.
    ///
    /// # Errors
    ///
    /// Returns an error unless the packed value contains 3–8 uppercase ASCII
    /// letters or digits followed only by zero padding.
    pub fn from_raw(raw: u64) -> Result<Self, ExpansionCodeError> {
        let bytes = raw.to_le_bytes();
        let length = bytes.iter().position(|byte| *byte == 0).unwrap_or(8);
        if (3..=8).contains(&length)
            && bytes[..length]
                .iter()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
            && bytes[length..].iter().all(|byte| *byte == 0)
        {
            Ok(Self(raw))
        } else {
            Err(ExpansionCodeError)
        }
    }

    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Resolves an Oracle expansion name to its canonical set code.
    ///
    /// This is presentation vocabulary used while compiling and rendering
    /// rules text. Runtime membership comparisons continue to use the packed
    /// code only.
    #[must_use]
    pub fn from_oracle_name(name: &str) -> Option<Self> {
        let raw = match name {
            "Arabian Nights" => Self::ARABIAN_NIGHTS,
            "Antiquities" => Self::ANTIQUITIES,
            _ => return None,
        };
        Some(Self(raw))
    }

    /// Returns the canonical Oracle display name for a known expansion code.
    #[must_use]
    pub const fn oracle_name(self) -> Option<&'static str> {
        match self.0 {
            Self::ARABIAN_NIGHTS => Some("Arabian Nights"),
            Self::ANTIQUITIES => Some("Antiquities"),
            _ => None,
        }
    }
}

impl FromStr for ExpansionCode {
    type Err = ExpansionCodeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if !(3..=8).contains(&value.len()) {
            return Err(ExpansionCodeError);
        }
        let mut bytes = [0_u8; 8];
        bytes[..value.len()].copy_from_slice(value.as_bytes());
        Self::from_raw(u64::from_le_bytes(bytes))
    }
}

impl TryFrom<&str> for ExpansionCode {
    type Error = ExpansionCodeError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl fmt::Display for ExpansionCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bytes = self.0.to_le_bytes();
        let length = bytes.iter().position(|byte| *byte == 0).unwrap_or(8);
        formatter.write_str(
            std::str::from_utf8(&bytes[..length]).expect("validated expansion code is ASCII"),
        )
    }
}

impl fmt::Display for ExpansionCodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("expansion code must be 3–8 uppercase ASCII letters or digits")
    }
}

impl std::error::Error for ExpansionCodeError {}

#[cfg(test)]
mod tests {
    use super::ExpansionCode;

    #[test]
    fn expansion_codes_are_fixed_width_and_canonical() {
        let code = "ARN".parse::<ExpansionCode>().expect("canonical code");
        assert_eq!(code.to_string(), "ARN");
        assert_eq!(
            "ALTC"
                .parse::<ExpansionCode>()
                .expect("four-byte code")
                .to_string(),
            "ALTC"
        );
        assert!("arn".parse::<ExpansionCode>().is_err());
        assert!("TOO-LONG9".parse::<ExpansionCode>().is_err());
        assert!("A-N".parse::<ExpansionCode>().is_err());
        assert_eq!(
            ExpansionCode::from_oracle_name("Arabian Nights"),
            Some(code)
        );
        assert_eq!(code.oracle_name(), Some("Arabian Nights"));
        assert!(ExpansionCode::from_oracle_name("Arabian Night").is_none());
    }
}
