// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl

//! osu! lazer: field offsets, the game object, and the readers of each piece
//! of data.

mod beatmap;
mod game;
mod mods;
mod offsets;
mod reader;
mod state;

pub use offsets::LazerOffsets;
pub use reader::LazerReader;
