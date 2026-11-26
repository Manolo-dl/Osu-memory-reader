// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/stable.ts
//   packages/common/enums/osu.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust.

//! Profile of the logged-in user.

use crate::process::Process;
use crate::process::dotnet::DotNet32;
use crate::stable::{Addresses, Sig};
use crate::{BanchoStatus, LoginStatus, Result, Ruleset, User, country};

pub(crate) fn read(p: &Process, a: &Addresses) -> Result<Option<User>> {
    let profile = p.read_ptr_ptr(a.get(p, Sig::UserProfile)?)?;
    if profile == 0 {
        return Ok(None);
    }

    let country_id = p.read_i32(profile + 0x9c)?;
    Ok(Some(User {
        id: p.read_i32(profile + 0x70)?,
        name: p.read_cs_string_ptr(profile + 0x30)?,
        country_id,
        country_code: country::code(country_id).unwrap_or_default().to_string(),
        rank: p.read_i32(profile + 0x84)?,
        pp: p.read_i32(profile + 0x88)?,
        accuracy: p.read_f64(profile + 0x4)?,
        ranked_score: p.read_i64(profile + 0xc)?,
        play_count: p.read_i32(profile + 0x7c)?,
        level: p.read_f32(profile + 0x74)?,
        play_mode: Ruleset::from_id(p.read_i32(profile + 0x80)?),
        bancho_status: BanchoStatus::from_raw(i32::from(p.read_u8(profile + 0x8c)?)),
        login_status: LoginStatus::from_raw(p.read_ptr_ptr(a.get(p, Sig::LoginStatus)?)? as i32),
        background_colour: p.read_u32(profile + 0xac)?,
    }))
}
