// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/lazer.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust; objects are
// copied in one read instead of field by field.

//! Finding the game object, and reading .NET objects and collections.

use std::ops::Range;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::offsets::LazerOffsets;
use crate::pattern::Pattern;
use crate::process::Process;
use crate::process::dotnet::DotNet64;
use crate::{Error, Result};

/// Bytes of `osu.Game.Graphics.Containers.ScalingContainer`: two flags and its
/// target draw size, 1024×768 as floats. The game object holds one, so a match
/// leads to it (see [`from_anchor`]).
const ANCHOR: &str = "01 01 00 00 00 00 80 44 00 00 40 44";

/// Distances from the match back to the game's `ExternalLinkOpener` pointer.
/// It moves between lazer versions and no offsets file has it, so tosu tries
/// each and keeps the one that leads to the game object.
const LINK_OPENER_DELTAS: [u64; 7] = [0x24, 0x28, 0x2c, 0x20, 0x30, 0x1c, 0x34];

/// Wait after a search that didn't find the game object; doubles each time.
const FIRST_RESCAN_DELAY: Duration = Duration::from_secs(5);
const MAX_RESCAN_DELAY: Duration = Duration::from_secs(60);

/// More items than this means a stale pointer.
pub(crate) const MAX_ITEMS: i32 = 100_000;

/// Where the game object (`OsuGameDesktop`) is. The .NET garbage collector can
/// move it, so it is checked on every use and searched for again when it no
/// longer is there.
pub(crate) struct GameBase {
    address: AtomicU64,
    /// Where the last search matched, tried first when searching again.
    anchor: AtomicU64,
    rescan: Mutex<Rescan>,
}

struct Rescan {
    not_before: Instant,
    delay: Duration,
}

impl GameBase {
    /// Searches the process memory for the game object.
    ///
    /// # Errors
    ///
    /// [`Error::PatternNotFound`] if it isn't there yet (the game is loading)
    /// or the offsets don't match the running version.
    pub(crate) fn find(p: &Process, o: &LazerOffsets) -> Result<Self> {
        let pattern = Pattern::parse(ANCHOR);
        let (anchor, address) =
            p.scan_each(&pattern, |anchor| from_anchor(p, o, anchor).map(|address| (anchor, address))).ok_or(NOT_FOUND)?;
        Ok(Self {
            address: AtomicU64::new(address),
            anchor: AtomicU64::new(anchor),
            rescan: Mutex::new(Rescan { not_before: Instant::now(), delay: FIRST_RESCAN_DELAY }),
        })
    }

    /// The address last found, not checked.
    pub(crate) fn address(&self) -> u64 {
        self.address.load(Ordering::Relaxed)
    }

    /// Finds the game object again after it moved: first from the last match,
    /// which usually still leads to it, then with a full search, at most once
    /// per wait.
    pub(crate) fn refind(&self, p: &Process, o: &LazerOffsets) -> Result<u64> {
        if let Some(address) = from_anchor(p, o, self.anchor.load(Ordering::Relaxed)) {
            self.address.store(address, Ordering::Relaxed);
            return Ok(address);
        }

        let mut rescan = self.rescan.lock().unwrap_or_else(|e| e.into_inner());
        // Another thread may have found it while this one waited for the lock.
        let current = self.address();
        if is_game_base(p, o, current) {
            return Ok(current);
        }
        if Instant::now() < rescan.not_before {
            return Err(NOT_FOUND);
        }

        let found = Self::find(p, o);
        match &found {
            Ok(game) => {
                self.address.store(game.address(), Ordering::Relaxed);
                self.anchor.store(game.anchor.load(Ordering::Relaxed), Ordering::Relaxed);
                rescan.delay = FIRST_RESCAN_DELAY;
            }
            Err(_) => {
                rescan.not_before = Instant::now() + rescan.delay;
                rescan.delay = (rescan.delay * 2).min(MAX_RESCAN_DELAY);
            }
        }
        found.map(|game| game.address())
    }
}

const NOT_FOUND: Error = Error::PatternNotFound { name: "gameBase" };

/// Follows a match of [`ANCHOR`] to the game object:
/// `ExternalLinkOpener` → its `APIAccess` → the game.
fn from_anchor(p: &Process, o: &LazerOffsets, anchor: u64) -> Option<u64> {
    let f = &o.fields;
    LINK_OPENER_DELTAS.iter().find_map(|&delta| {
        let opener = p.read_ptr(anchor.checked_sub(delta)?).ok()?;
        let api = p.read_ptr(opener.checked_add(f.external_link_opener.api)?).ok()?;
        let game = p.read_ptr(api.checked_add(f.api_access.game)?).ok()?;
        is_game_base(p, o, game).then_some(game)
    })
}

/// Whether `address` holds the game object: its method table starts with the
/// type's flags and size, which the offsets file records as `GameBaseVtable`.
fn is_game_base(p: &Process, o: &LazerOffsets, address: u64) -> bool {
    address != 0 && p.read_ptr(address).is_ok_and(|table| table != 0 && is_game_table(p, o, table))
}

fn is_game_table(p: &Process, o: &LazerOffsets, table: u64) -> bool {
    p.read_u64(table).is_ok_and(|header| header == o.game_base_vtable)
}

/// The part of an object the readers need, copied in one read. Fields outside
/// it, or all of them if the copy failed (the object ends right before an
/// unmapped page, for example), are read from the process directly.
pub(crate) struct Object<'a> {
    p: &'a Process,
    base: u64,
    span: Range<u64>,
    bytes: Vec<u8>,
}

impl<'a> Object<'a> {
    pub(crate) fn read(p: &'a Process, base: u64, span: Range<u64>) -> Self {
        let mut bytes = vec![0; (span.end - span.start) as usize];
        if base == 0 || p.read_into(base + span.start, &mut bytes).is_err() {
            bytes.clear();
        }
        Self { p, base, span, bytes }
    }

    pub(crate) fn address(&self) -> u64 {
        self.base
    }

    fn copied<const N: usize>(&self, offset: u64) -> Option<[u8; N]> {
        let start = offset.checked_sub(self.span.start)? as usize;
        self.bytes.get(start..start + N)?.try_into().ok()
    }

    pub(crate) fn ptr(&self, offset: u64) -> Result<u64> {
        match self.copied(offset) {
            Some(bytes) => Ok(u64::from_le_bytes(bytes)),
            None => self.p.read_ptr(self.base + offset),
        }
    }
}

/// The game object for one call: copied once, then checked to still be it.
pub(crate) struct Game<'a> {
    pub(crate) p: &'a Process,
    pub(crate) o: &'a LazerOffsets,
    pub(crate) object: Object<'a>,
}

impl<'a> Game<'a> {
    pub(crate) fn read(p: &'a Process, o: &'a LazerOffsets, base: &GameBase) -> Result<Self> {
        let span = o.fields.game_span();
        let object = Object::read(p, base.address(), span.clone());
        if object.ptr(0).is_ok_and(|table| table != 0 && is_game_table(p, o, table)) {
            return Ok(Self { p, o, object });
        }
        let address = base.refind(p, o)?;
        Ok(Self { p, o, object: Object::read(p, address, span) })
    }

    /// A pointer field of the game object.
    pub(crate) fn ptr(&self, offset: u64) -> Result<u64> {
        self.object.ptr(offset)
    }
}

/// The value of a `Bindable<T>` whose `T` is a reference type.
pub(crate) fn bindable_ref(p: &Process, bindable: u64) -> Result<u64> {
    p.read_ptr(bindable + 0x20)
}

/// The value of a `Bindable<T>` whose `T` is a 4-byte value (an enum, an int).
pub(crate) fn bindable_i32(p: &Process, bindable: u64) -> Result<i32> {
    p.read_i32(bindable + 0x40)
}

/// Element pointers of a `List<T>` or a `T[]` of references, read in one call.
/// Empty for a null or stale pointer.
pub(crate) fn list_items(p: &Process, list: u64) -> Result<Vec<u64>> {
    if list == 0 {
        return Ok(Vec::new());
    }
    // A List<T> has its items array at +0x8 and size at +0x10. An array has its
    // length at +0x8 and the first element (a pointer, so a huge number) at
    // +0x10: tosu tells them apart by that.
    let mut header = [0u8; 16];
    p.read_into(list + 0x8, &mut header)?;
    let first = i32::from_le_bytes(header[8..12].try_into().unwrap_or_default());
    let (items, count) = if first > 10_000_000 {
        (list, i32::from_le_bytes(header[0..4].try_into().unwrap_or_default()))
    } else {
        (u64::from_le_bytes(header[0..8].try_into().unwrap_or_default()), first)
    };
    array_items(p, items, count)
}

/// The first `count` element pointers of the array at `array`.
pub(crate) fn array_items(p: &Process, array: u64, count: i32) -> Result<Vec<u64>> {
    if array == 0 || !(0..=MAX_ITEMS).contains(&count) {
        return Ok(Vec::new());
    }
    let mut buf = vec![0u8; count as usize * 8];
    p.read_into(array + 0x10, &mut buf)?;
    Ok(buf.as_chunks::<8>().0.iter().map(|&c| u64::from_le_bytes(c)).collect())
}
