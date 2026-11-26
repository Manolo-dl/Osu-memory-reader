// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tsprocess/lib/memory/memory.h
//   packages/tsprocess/lib/functions.cc
//   packages/tsprocess/src/process.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in October-November 2026: ported from C++/TypeScript to Rust.

//! Cross-platform access to another process's memory.
//!
//! [`Process`] reads raw bytes and numbers. Pointers and strings depend on the
//! game's runtime and are read through the traits in [`dotnet`].

use std::path::PathBuf;

use crate::pattern::Pattern;
use crate::{Client, Error, Result};

pub(crate) mod dotnet;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as sys;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as sys;

/// Bytes read at a time by [`Process::scan_each`].
#[cfg(feature = "lazer")]
const SCAN_CHUNK: usize = 16 << 20;

pub struct Region {
    pub address: u64,
    pub size: usize,
    /// Also executable: where the .NET JIT puts compiled code.
    #[cfg_attr(not(feature = "stable"), allow(dead_code))]
    pub executable: bool,
    /// Private memory of the process, as opposed to shared memory and
    /// mapped files and devices. The .NET managed heap is private.
    #[cfg_attr(not(feature = "lazer"), allow(dead_code))]
    pub private: bool,
}

pub struct Process {
    handle: sys::Handle,
}

/// Reads of numbers and raw bytes. Each client uses some of them, so a build
/// with only one leaves some unused.
#[cfg_attr(not(all(feature = "stable", feature = "lazer")), allow(dead_code))]
impl Process {
    pub fn read_into(&self, address: u64, buf: &mut [u8]) -> Result<()> {
        self.handle.read(address, buf).map_err(|source| Error::ReadMemory { address, size: buf.len(), source })
    }

    fn read_array<const N: usize>(&self, address: u64) -> Result<[u8; N]> {
        let mut buf = [0u8; N];
        self.read_into(address, &mut buf)?;
        Ok(buf)
    }

    pub fn read_u8(&self, address: u64) -> Result<u8> {
        self.read_array(address).map(u8::from_le_bytes)
    }

    pub fn read_bool(&self, address: u64) -> Result<bool> {
        self.read_u8(address).map(|b| b != 0)
    }

    pub fn read_u16(&self, address: u64) -> Result<u16> {
        self.read_array(address).map(u16::from_le_bytes)
    }

    pub fn read_u64(&self, address: u64) -> Result<u64> {
        self.read_array(address).map(u64::from_le_bytes)
    }

    pub fn read_i64(&self, address: u64) -> Result<i64> {
        self.read_array(address).map(i64::from_le_bytes)
    }

    pub fn read_f64(&self, address: u64) -> Result<f64> {
        self.read_array(address).map(f64::from_le_bytes)
    }

    pub fn read_i32(&self, address: u64) -> Result<i32> {
        self.read_array(address).map(i32::from_le_bytes)
    }

    pub fn read_u32(&self, address: u64) -> Result<u32> {
        self.read_array(address).map(u32::from_le_bytes)
    }

    pub fn read_f32(&self, address: u64) -> Result<f32> {
        self.read_array(address).map(f32::from_le_bytes)
    }

    /// Reads `count` consecutive `i32` values in one call.
    pub fn read_i32_slice(&self, address: u64, count: usize) -> Result<Vec<i32>> {
        let mut buf = vec![0u8; count * 4];
        self.read_into(address, &mut buf)?;
        Ok(buf.as_chunks::<4>().0.iter().map(|&c| i32::from_le_bytes(c)).collect())
    }

    /// Reads `count` consecutive `f32` values in one call.
    pub fn read_f32_slice(&self, address: u64, count: usize) -> Result<Vec<f32>> {
        let mut buf = vec![0u8; count * 4];
        self.read_into(address, &mut buf)?;
        Ok(buf.as_chunks::<4>().0.iter().map(|&c| f32::from_le_bytes(c)).collect())
    }
}

impl Process {
    /// Running osu! processes, with the client each one runs.
    pub fn find_osu() -> Vec<(u32, Client)> {
        sys::find_osu()
    }

    /// The client process `pid` runs, or `None` if it can't be queried.
    pub fn client(pid: u32) -> Option<Client> {
        sys::client(pid)
    }

    pub fn open(pid: u32) -> Result<Self> {
        let handle = sys::Handle::open(pid).map_err(|source| Error::OpenProcess { pid, source })?;
        Ok(Self { handle })
    }

    pub fn is_alive(&self) -> bool {
        self.handle.is_alive()
    }

    /// Folder where the game is installed (the one containing `osu!.exe`).
    #[cfg(feature = "stable")]
    pub fn game_folder(&self) -> Option<PathBuf> {
        self.handle.game_folder()
    }

    /// Path of the process's executable.
    #[cfg(feature = "lazer")]
    pub fn executable(&self) -> Option<PathBuf> {
        self.handle.executable()
    }

    /// Converts a path as the game sees it into a path on this machine
    /// (under Wine, `D:\Songs` becomes the real folder behind the `D:` drive).
    pub fn host_path(&self, path: &str) -> PathBuf {
        self.handle.host_path(path)
    }

    /// Committed memory regions that are readable and writable.
    pub fn regions(&self) -> Vec<Region> {
        self.handle.regions()
    }

    /// Searches for several patterns, reading each region only once.
    /// Returns, for each pattern, the address where its match starts.
    ///
    /// Executable regions are searched first, since signatures are JIT code;
    /// with `code_only` the others are skipped, which reads about a third of
    /// the memory.
    ///
    /// Fails only if no region could be read at all (typically missing
    /// permissions); unreadable regions are otherwise skipped.
    #[cfg(feature = "stable")]
    pub fn scan_batch(&self, patterns: &[Pattern], code_only: bool) -> Result<Vec<Option<u64>>> {
        let mut results = vec![None; patterns.len()];
        let mut buf = Vec::new();
        let mut any_read = false;
        let mut first_error = None;

        let mut regions = self.regions();
        if code_only {
            regions.retain(|r| r.executable);
        }
        // Stable sort: executable regions first, each group in address order.
        regions.sort_by_key(|r| !r.executable);

        for region in regions {
            buf.resize(region.size, 0);
            if let Err(e) = self.read_into(region.address, &mut buf) {
                first_error.get_or_insert(e);
                continue;
            }
            any_read = true;

            for (pattern, result) in patterns.iter().zip(results.iter_mut()) {
                if result.is_some() {
                    continue;
                }
                if let Some(offset) = pattern.find_in(&buf) {
                    *result = Some(region.address + offset as u64);
                }
            }

            if results.iter().all(Option::is_some) {
                break;
            }
        }

        match first_error {
            Some(e) if !any_read => Err(e),
            _ => Ok(results),
        }
    }

    /// Calls `accept` with the address of each match of `pattern` in private
    /// memory, until it returns `Some`, and returns that value.
    ///
    /// Regions are read in chunks of [`SCAN_CHUNK`] bytes, so a large heap
    /// doesn't need a buffer of its size. Unreadable chunks are skipped.
    #[cfg(feature = "lazer")]
    pub fn scan_each<T>(&self, pattern: &Pattern, mut accept: impl FnMut(u64) -> Option<T>) -> Option<T> {
        let overlap = pattern.len().saturating_sub(1);
        let mut buf = Vec::new();

        for region in self.regions().into_iter().filter(|r| r.private) {
            let end = region.address + region.size as u64;
            let mut start = region.address;
            while start < end {
                let len = (end - start).min(SCAN_CHUNK as u64) as usize;
                buf.resize(len, 0);
                if self.read_into(start, &mut buf).is_ok() {
                    let mut from = 0;
                    while let Some(offset) = pattern.find_in(&buf[from..]) {
                        if let Some(found) = accept(start + (from + offset) as u64) {
                            return Some(found);
                        }
                        from += offset + 1;
                    }
                }
                // The next chunk starts early enough to catch a match across the boundary.
                if start + len as u64 >= end {
                    break;
                }
                start += (len - overlap) as u64;
            }
        }
        None
    }
}
