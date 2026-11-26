// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/stable.ts
//   packages/tosu/src/utils/calculators.ts
//   packages/tosu/src/states/gameplay.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust.

//! The play in progress: score, key overlay and hit errors.

use crate::process::Process;
use crate::process::dotnet::DotNet32;
use crate::stable::state::is_on;
use crate::stable::{self, Addresses, Sig};
use crate::{GameState, Gameplay, Hits, KeyOverlay, KeyState, Mods, Result, Ruleset};

/// Pointers of the play in progress: (ruleset, gameplay base, score base).
fn play_bases(p: &Process, a: &Addresses) -> Result<Option<(u64, u64, u64)>> {
    if !is_on(p, a, GameState::Play)? {
        return Ok(None);
    }
    let ruleset = stable::ruleset(p, a)?;
    if ruleset == 0 {
        return Ok(None);
    }
    let gameplay_base = p.read_ptr(ruleset + 0x64)?;
    if gameplay_base == 0 {
        return Ok(None);
    }
    let score_base = p.read_ptr(gameplay_base + 0x38)?;
    if score_base == 0 {
        return Ok(None);
    }
    Ok(Some((ruleset, gameplay_base, score_base)))
}

/// Judgements of a score object (gameplay, results and leaderboard share the layout).
pub(crate) fn read_hits(p: &Process, score: u64) -> Result<Hits> {
    Ok(Hits {
        n100: p.read_u16(score + 0x88)?.into(),
        n300: p.read_u16(score + 0x8a)?.into(),
        n50: p.read_u16(score + 0x8c)?.into(),
        n_geki: p.read_u16(score + 0x8e)?.into(),
        n_katu: p.read_u16(score + 0x90)?.into(),
        n_miss: p.read_u16(score + 0x92)?.into(),
    })
}

pub(crate) fn read(p: &Process, a: &Addresses) -> Result<Option<Gameplay>> {
    let Some((ruleset, gameplay_base, score_base)) = play_bases(p, a)? else {
        return Ok(None);
    };
    let hp_bar = p.read_ptr(gameplay_base + 0x40)?;
    if hp_bar == 0 {
        return Ok(None);
    }

    let score_processor = p.read_ptr(score_base + 0x54)?;
    let mut mods = Mods::from_bits(stable::read_mods(p, p.read_ptr(score_base + 0x1c)?)?);
    // ScoreV2 is not in the mods when it is the room's win condition.
    if score_processor != 0 {
        mods |= Mods::SCORE_V2;
    }
    let score = if score_processor == 0 { p.read_i32(score_base + 0x78)? } else { p.read_i32(ruleset + 0xf8)? };

    let hp = p.read_f64(hp_bar + 0x1c)?;
    let hp_smooth = p.read_f64(hp_bar + 0x14)?;
    let base = a.get(p, Sig::Base)?;

    Ok(Some(Gameplay {
        player_name: p.read_cs_string_ptr(score_base + 0x28)?,
        mode: Ruleset::from_id(p.read_i32(score_base + 0x64)?),
        mods,
        score,
        accuracy: p.read_f64(p.read_ptr(gameplay_base + 0x48)? + 0xc)?,
        combo: p.read_u16(score_base + 0x94)?.into(),
        max_combo: p.read_u16(score_base + 0x68)?.into(),
        hp,
        hp_smooth: if hp_smooth.is_finite() { hp_smooth } else { 0.0 },
        failed: hp <= 0.0,
        retries: p.read_i32(p.read_ptr(base - 0x33)? + 0x8)?,
        hits: read_hits(p, score_base)?,
    }))
}

pub(crate) fn read_key_overlay(p: &Process, a: &Addresses) -> Result<Option<KeyOverlay>> {
    if !is_on(p, a, GameState::Play)? {
        return Ok(None);
    }
    let ruleset = stable::ruleset(p, a)?;
    if ruleset == 0 {
        return Ok(None);
    }
    let overlay = p.read_ptr(ruleset + 0xac)?;
    if overlay == 0 {
        return Ok(None);
    }
    // [[Overlay + 0x10] + 0x4]: array of the four buttons.
    let buttons = p.read_ptr(p.read_ptr(overlay + 0x10)? + 0x4)?;
    if buttons == 0 || p.read_i32(buttons + 0x4)? < 4 {
        return Ok(None);
    }

    let key = |i: u64| -> Result<KeyState> {
        let button = p.read_ptr(buttons + 0x8 + 0x4 * i)?;
        Ok(KeyState { pressed: p.read_bool(button + 0x1c)?, count: p.read_i32(button + 0x14)?.max(0) as u32 })
    };
    Ok(Some(KeyOverlay { k1: key(0)?, k2: key(1)?, m1: key(2)?, m2: key(3)? }))
}

/// More than this many errors means the list pointer is stale.
const MAX_HIT_ERRORS: i32 = 100_000;

pub(crate) fn read_hit_errors(p: &Process, a: &Addresses, start: usize) -> Result<Option<Vec<i32>>> {
    let Some((_, _, score_base)) = play_bases(p, a)? else {
        return Ok(None);
    };
    // List<int>: items array at +0x4, count at +0xC.
    let list = p.read_ptr(score_base + 0x38)?;
    if list == 0 {
        return Ok(None);
    }
    let items = p.read_ptr(list + 0x4)?;
    let count = p.read_i32(list + 0xc)?;
    if items == 0 || !(0..=MAX_HIT_ERRORS).contains(&count) {
        return Ok(None);
    }

    let count = count as usize;
    if start >= count {
        return Ok(Some(Vec::new()));
    }
    let errors = p.read_i32_slice(items + 0x8 + 0x4 * start as u64, count - start)?;
    // Values far outside any hit window are garbage from a stale list.
    Ok(Some(errors.into_iter().take_while(|e| e.abs() <= 10_000).collect()))
}
