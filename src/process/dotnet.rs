// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tsprocess/src/process.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in October-November 2026: ported from TypeScript to Rust; split by
// runtime layout.

//! Pointers and strings as each .NET runtime lays them out.
//!
//! Each client imports the trait of its runtime, so the same calls
//! (`p.read_ptr(..)`) read the right width with no runtime check.

use super::Process;
use crate::Result;

/// Longest string accepted; anything longer is a stale pointer.
const MAX_STRING_LEN: i32 = 4096;

/// 32-bit .NET Framework, as used by osu! stable (natively on Windows, under
/// Wine on Linux): 4-byte pointers; `System.String` has its length at `+0x4`
/// and its UTF-16 data at `+0x8`.
#[cfg(feature = "stable")]
pub(crate) trait DotNet32 {
    /// Reads a 32-bit pointer.
    fn read_ptr(&self, address: u64) -> Result<u64>;

    /// `[[address]]`: reads the pointer, then the pointer it points to.
    fn read_ptr_ptr(&self, address: u64) -> Result<u64> {
        self.read_ptr(self.read_ptr(address)?)
    }

    /// Reads the `System.String` at `address`. Empty for a null pointer or an
    /// implausible length.
    fn read_cs_string(&self, address: u64) -> Result<String>;

    /// Reads the pointer at `address`, then the string it points to.
    fn read_cs_string_ptr(&self, address: u64) -> Result<String> {
        self.read_cs_string(self.read_ptr(address)?)
    }
}

#[cfg(feature = "stable")]
impl DotNet32 for Process {
    fn read_ptr(&self, address: u64) -> Result<u64> {
        self.read_u32(address).map(u64::from)
    }

    fn read_cs_string(&self, address: u64) -> Result<String> {
        if address == 0 {
            return Ok(String::new());
        }
        let len = self.read_i32(address + 0x4)?;
        self.read_utf16(address + 0x8, len)
    }
}

/// 64-bit .NET (CoreCLR), as used by osu! lazer: 8-byte pointers;
/// `System.String` has its length at `+0x8` and its UTF-16 data at `+0xC`.
#[cfg(feature = "lazer")]
pub(crate) trait DotNet64 {
    /// Reads a 64-bit pointer.
    fn read_ptr(&self, address: u64) -> Result<u64>;

    /// Reads the `System.String` at `address`. Empty for a null pointer or an
    /// implausible length.
    fn read_cs_string(&self, address: u64) -> Result<String>;

    /// Reads the pointer at `address`, then the string it points to.
    fn read_cs_string_ptr(&self, address: u64) -> Result<String> {
        self.read_cs_string(self.read_ptr(address)?)
    }
}

#[cfg(feature = "lazer")]
impl DotNet64 for Process {
    fn read_ptr(&self, address: u64) -> Result<u64> {
        self.read_u64(address)
    }

    fn read_cs_string(&self, address: u64) -> Result<String> {
        if address == 0 {
            return Ok(String::new());
        }
        let len = self.read_i32(address + 0x8)?;
        self.read_utf16(address + 0xc, len)
    }
}

impl Process {
    /// Reads `len` UTF-16 code units. Empty when `len` is not plausible.
    fn read_utf16(&self, address: u64, len: i32) -> Result<String> {
        if len <= 0 || len >= MAX_STRING_LEN {
            return Ok(String::new());
        }

        let mut buf = vec![0u8; len as usize * 2];
        self.read_into(address, &mut buf)?;

        let units: Vec<u16> = buf.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
        Ok(String::from_utf16_lossy(&units))
    }
}
