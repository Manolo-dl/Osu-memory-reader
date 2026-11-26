// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tosu/src/memory/lazer.ts
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in November 2026: ported from TypeScript to Rust; the screen is
// identified from one copy of it and of the game object.

//! Global game state: screen, clocks and chat.

use super::game::{Game, Object, bindable_i32, bindable_ref};
use crate::process::dotnet::DotNet64;
use crate::{ChatStatus, GameState, Result};

/// The screen on top of the game's screen stack, or `0` if there is none.
pub(crate) fn current_screen(g: &Game) -> Result<u64> {
    let stack = g.p.read_ptr(g.ptr(g.o.fields.osu_game.screen_stack)? + g.o.fields.screen_stack.stack)?;
    if stack == 0 {
        return Ok(0);
    }
    // Stack<T>: items array at +0x8, size at +0x10.
    let mut header = [0u8; 12];
    g.p.read_into(stack + 0x8, &mut header)?;
    let items = u64::from_le_bytes(header[0..8].try_into().unwrap_or_default());
    let size = i32::from_le_bytes(header[8..12].try_into().unwrap_or_default());
    if size <= 0 {
        return Ok(0);
    }
    g.p.read_ptr(items + 0x10 + 0x8 * (size as u64 - 1))
}

/// A screen identified by the services it holds: each kind of screen keeps
/// references to some of the game's (its API, score manager...) at its own
/// offsets, so finding them there tells the kind.
pub(crate) struct Screen<'a> {
    object: Object<'a>,
}

impl<'a> Screen<'a> {
    pub(crate) fn read(g: &'a Game) -> Result<Option<Self>> {
        let address = current_screen(g)?;
        if address == 0 {
            return Ok(None);
        }
        Ok(Some(Self { object: Object::read(g.p, address, g.o.fields.screen_span()) }))
    }

    /// Whether the screen holds the game's `game_field` at `screen_field`.
    fn holds(&self, g: &Game, screen_field: u64, game_field: u64) -> Result<bool> {
        let service = g.ptr(game_field)?;
        Ok(service != 0 && self.object.ptr(screen_field)? == service)
    }

    /// Playing (`SubmittingPlayer`) or watching a replay (`Player`).
    pub(crate) fn is_player(&self, g: &Game) -> Result<bool> {
        let f = &g.o.fields;
        let b = &f.osu_game_base;
        Ok((self.holds(g, f.submitting_player.api, b.api)?
            && self.holds(g, f.submitting_player.spectator_client, b.spectator_client)?)
            || (self.holds(g, f.player.api, b.api)? && self.holds(g, f.player.score_manager, b.score_manager)?))
    }

    fn is_player_loader(&self, g: &Game) -> Result<bool> {
        let f = &g.o.fields;
        Ok(self.holds(g, f.osu_screen.logo, f.osu_game.osu_logo)?
            && self.holds(g, f.player_loader.leaderboard_manager, f.osu_game_base.leaderboard_manager)?)
    }

    fn is_song_select(&self, g: &Game) -> Result<bool> {
        // Song select holds the game object itself.
        Ok(self.object.ptr(g.o.fields.song_select.game)? == g.object.address())
    }

    fn is_result_screen(&self, g: &Game) -> Result<bool> {
        let f = &g.o.fields;
        Ok(self.holds(g, f.solo_results_screen.api, f.osu_game_base.api)?
            && self.holds(g, f.osu_screen.logo, f.osu_game.osu_logo)?)
    }

    fn is_editor(&self, g: &Game) -> Result<bool> {
        let f = &g.o.fields;
        Ok(self.holds(g, f.editor.api, f.osu_game_base.api)? && self.holds(g, f.editor.realm, f.osu_game_base.realm)?)
    }

    /// The multiplayer lounge (the room list).
    fn is_multiplayer_lounge(&self, g: &Game) -> Result<bool> {
        let f = &g.o.fields;
        Ok(self.holds(g, f.online_play_screen.api, f.osu_game_base.api)?
            && self.holds(g, f.multiplayer_screen.client, f.osu_game_base.multiplayer_client)?)
    }
}

/// Whether the multiplayer client is connected, and its room (`0` outside one).
fn multiplayer_room(g: &Game) -> Result<(bool, u64)> {
    let f = &g.o.fields;
    let client = g.ptr(f.osu_game_base.multiplayer_client)?;
    if client == 0 {
        return Ok((false, 0));
    }
    let connected = g.p.read_ptr(client + f.online_multiplayer_client.is_connected)?;
    let connected = connected != 0 && g.p.read_u8(connected + 0x40)? == 1;
    Ok((connected, g.p.read_ptr(client + f.multiplayer_client.room)?))
}

/// The screen as a stable [`GameState`], as tosu maps it: lazer has no number
/// for its screens, and the ones without an equivalent are `Menu`.
pub(crate) fn status(g: &Game) -> Result<GameState> {
    let Some(screen) = Screen::read(g)? else {
        return Ok(GameState::Menu);
    };

    let state = if screen.is_player(g)? || screen.is_player_loader(g)? {
        GameState::Play
    } else if screen.is_song_select(g)? {
        GameState::SelectPlay
    } else if screen.is_result_screen(g)? {
        GameState::ResultScreen
    } else if screen.is_editor(g)? {
        GameState::Edit
    } else {
        match multiplayer_room(g)? {
            (true, 0) if screen.is_multiplayer_lounge(g)? => GameState::SelectMulti,
            (true, room) if room != 0 => GameState::Lobby,
            _ => GameState::Menu,
        }
    };
    Ok(state)
}

/// The beatmap clock's final source.
fn clock_source(g: &Game) -> Result<u64> {
    let f = &g.o.fields;
    let clock = g.ptr(f.osu_game_base.beatmap_clock)?;
    g.p.read_ptr(clock + f.framed_beatmap_clock.final_clock_source)
}

pub(crate) fn play_time(g: &Game) -> Result<i32> {
    let time = g.p.read_f64(clock_source(g)? + g.o.fields.framed_clock.current_time)?;
    Ok(if time.is_finite() { time.round() as i32 } else { 0 })
}

pub(crate) fn audio_length(g: &Game) -> Result<f64> {
    let f = &g.o.fields;
    let clock = g.ptr(f.osu_game_base.beatmap_clock)?;
    let decoupled = g.p.read_ptr(clock + f.framed_beatmap_clock.decoupled_track)?;
    let track = g.p.read_ptr(decoupled + f.decoupling_framed_clock.source)?;
    g.p.read_f64(track + f.track.length)
}

pub(crate) fn chat_status(g: &Game) -> Result<ChatStatus> {
    let f = &g.o.fields;
    let overlay = g.ptr(f.osu_game.chat_overlay)?;
    let state = g.p.read_ptr(overlay + f.chat_overlay.state)?;
    // Visibility: 0 hidden, 1 visible, as stable's first two values.
    Ok(ChatStatus::from_raw(bindable_i32(g.p, state)?))
}

/// Ids of the selected ruleset, `0..=3` for the official ones.
pub(crate) fn ruleset_id(g: &Game) -> Result<i32> {
    let f = &g.o.fields;
    let bindable = g.ptr(f.osu_game_desktop.ruleset)?;
    let info = bindable_ref(g.p, bindable)?;
    g.p.read_i32(info + f.ruleset_info.online_id)
}
