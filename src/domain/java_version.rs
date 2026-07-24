use std::fmt::{self, Display};
use std::str::FromStr;

#[derive(Clone, Debug)]
pub struct JavaVersion {
    original: String,
    components: Vec<u32>,
}

impl PartialEq for JavaVersion {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for JavaVersion {}

impl JavaVersion {
    pub fn major(&self) -> u32 {
        if self.components.starts_with(&[1, 8]) {
            8
        } else {
            self.components[0]
        }
    }
}

impl FromStr for JavaVersion {
    type Err = JavaVersionParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.is_empty()
            || value
                .chars()
                .any(|character| !(character.is_ascii_digit() || ".+-_ub".contains(character)))
        {
            return Err(JavaVersionParseError);
        }

        let components = value
            .split(|character: char| !character.is_ascii_digit())
            .filter(|component| !component.is_empty())
            .map(|component| component.parse::<u32>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| JavaVersionParseError)?;
        if components.first().copied().unwrap_or(0) == 0 {
            return Err(JavaVersionParseError);
        }
        Ok(Self {
            original: value.to_owned(),
            components,
        })
    }
}

impl Ord for JavaVersion {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let length = self.components.len().max(other.components.len());
        (0..length)
            .map(|index| {
                self.components
                    .get(index)
                    .copied()
                    .unwrap_or(0)
                    .cmp(&other.components.get(index).copied().unwrap_or(0))
            })
            .find(|ordering| !ordering.is_eq())
            .unwrap_or(std::cmp::Ordering::Equal)
    }
}

impl PartialOrd for JavaVersion {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Display for JavaVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.original)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JavaVersionParseError;

impl Display for JavaVersionParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid Java version")
    }
}

impl std::error::Error for JavaVersionParseError {}
