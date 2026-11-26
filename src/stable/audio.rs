// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/stable.ts
//   packages/tosu/src/states/bassDensity.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust.

//! Music spectrum of the main menu.

use crate::process::Process;
use crate::process::dotnet::DotNet32;
use crate::stable::state::is_on;
use crate::stable::{self, Addresses};
use crate::{GameState, Result, SPECTRUM_BANDS};

pub(crate) fn read_spectrum(p: &Process, a: &Addresses) -> Result<Option<[f32; SPECTRUM_BANDS]>> {
    // Only the main menu's object has the spectrum at this offset.
    if !is_on(p, a, GameState::Menu)? {
        return Ok(None);
    }
    let ruleset = stable::ruleset(p, a)?;
    if ruleset == 0 {
        return Ok(None);
    }
    // [[Ruleset + 0x44] + 0x10]: float array with the FFT of the music.
    let array = p.read_ptr(p.read_ptr(ruleset + 0x44)? + 0x10)?;
    if array == 0 || p.read_i32(array + 0x4)? < SPECTRUM_BANDS as i32 {
        return Ok(None);
    }
    let values = p.read_f32_slice(array + 0x8, SPECTRUM_BANDS)?;
    Ok(values.try_into().ok())
}
