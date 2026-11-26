// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl

//! Which osu! client to read: stable, lazer or both.

use std::fmt;
use std::ops::{BitOr, BitOrAssign};

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// An osu! client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(rename_all = "lowercase"))]
pub enum Client {
    /// osu! stable: 32-bit .NET Framework, natively on Windows or under Wine
    /// on Linux.
    Stable,
    /// osu! lazer: 64-bit .NET, native on Windows and Linux.
    Lazer,
}

impl Client {
    /// `stable` or `lazer`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Lazer => "lazer",
        }
    }

    /// Whether this crate was built with the cargo feature that reads this
    /// client.
    pub const fn is_enabled(self) -> bool {
        match self {
            Self::Stable => cfg!(feature = "stable"),
            Self::Lazer => cfg!(feature = "lazer"),
        }
    }

    const fn bit(self) -> u8 {
        match self {
            Self::Stable => 1,
            Self::Lazer => 2,
        }
    }
}

impl fmt::Display for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A set of [`Client`]s, to choose which ones to look for:
///
/// ```
/// use osu_memory_reader::{Client, Clients};
///
/// let both = Clients::STABLE | Clients::LAZER;
/// assert_eq!(both, Clients::ALL);
/// assert!(both.contains(Client::Lazer));
/// assert!(!Clients::STABLE.contains(Client::Lazer));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Clients(u8);

impl Clients {
    /// No client.
    pub const NONE: Self = Self(0);
    /// Only osu! stable.
    pub const STABLE: Self = Self(Client::Stable.bit());
    /// Only osu! lazer.
    pub const LAZER: Self = Self(Client::Lazer.bit());
    /// Both clients.
    pub const ALL: Self = Self(Self::STABLE.0 | Self::LAZER.0);

    /// Whether `client` is in the set.
    pub const fn contains(self, client: Client) -> bool {
        self.0 & client.bit() != 0
    }

    /// Whether the set has no client.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl From<Client> for Clients {
    fn from(client: Client) -> Self {
        Self(client.bit())
    }
}

impl BitOr for Clients {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for Clients {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// A running osu! process, as found by
/// [`OsuReader::find`](crate::OsuReader::find).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[non_exhaustive]
pub struct GameProcess {
    /// Process id.
    pub pid: u32,
    /// Client it runs.
    pub client: Client,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets() {
        assert!(Clients::NONE.is_empty());
        assert!(Clients::ALL.contains(Client::Stable) && Clients::ALL.contains(Client::Lazer));
        assert_eq!(Clients::from(Client::Lazer), Clients::LAZER);
        let mut set = Clients::NONE;
        set |= Clients::STABLE;
        assert!(set.contains(Client::Stable) && !set.contains(Client::Lazer));
    }
}
