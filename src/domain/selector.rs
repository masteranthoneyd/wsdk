use std::fmt::{self, Display};
use std::str::FromStr;

use super::Distribution;

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Selector {
    distribution: Distribution,
    major: u32,
}

impl Selector {
    pub const fn new(distribution: Distribution, major: u32) -> Option<Self> {
        if major == 0 {
            None
        } else {
            Some(Self {
                distribution,
                major,
            })
        }
    }

    pub const fn distribution(&self) -> Distribution {
        self.distribution
    }

    pub const fn major(&self) -> u32 {
        self.major
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SelectorParseError;

impl Display for SelectorParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("selector must be <distribution-id>-<positive-java-major>")
    }
}

impl std::error::Error for SelectorParseError {}

impl FromStr for Selector {
    type Err = SelectorParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let distribution = Distribution::ALL
            .into_iter()
            .filter(|distribution| {
                value
                    .strip_prefix(distribution.id())
                    .is_some_and(|suffix| suffix.starts_with('-'))
            })
            .max_by_key(|distribution| distribution.id().len())
            .ok_or(SelectorParseError)?;
        let major = value[distribution.id().len() + 1..]
            .parse::<u32>()
            .map_err(|_| SelectorParseError)?;
        Self::new(distribution, major).ok_or(SelectorParseError)
    }
}

impl Display for Selector {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}-{}", self.distribution.id(), self.major)
    }
}
