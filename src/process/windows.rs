// SPDX-License-Identifier: LGPL-3.0-only
// Copyright (C) 2026 Manolo-dl
//
// Based on tosu v4.26.3 (https://github.com/tosuapp/tosu):
//   packages/tsprocess/lib/memory/memory_windows.cc
// Copyright (C) 2023-2026 Mikhail Babynichev and contributors.
// Modified in October-November 2026: ported from C++ to Rust; added lazer
// detection.

//! Windows backend: Toolhelp snapshots, `ReadProcessMemory` and `VirtualQueryEx`.

use std::ffi::c_void;
use std::io;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, STILL_ACTIVE};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_READWRITE, VirtualQueryEx,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, IsWow64Process, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ, QueryFullProcessImageNameW,
};

use crate::Client;

/// Finds osu! processes. Both clients are `osu!.exe`; lazer can also be
/// `osulazer.exe`.
pub fn find_osu() -> Vec<(u32, Client)> {
    let mut found = Vec::new();

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return found;
        }

        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;

        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
                let pid = entry.th32ProcessID;
                if exe.eq_ignore_ascii_case("osu!.exe") {
                    found.push((pid, client_by_bitness(pid)));
                } else if exe.eq_ignore_ascii_case("osulazer.exe") {
                    found.push((pid, Client::Lazer));
                }

                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }

        CloseHandle(snapshot);
    }

    found
}

/// The client `pid` runs, or `None` if it can't be opened.
pub fn client(pid: u32) -> Option<Client> {
    is_wow64(pid).map(|wow64| if wow64 { Client::Stable } else { Client::Lazer })
}

/// stable is a 32-bit program, so it runs under WoW64 (also on ARM64, where
/// x86 programs are emulated); lazer is native 64-bit. As in tosu, a process
/// that can't be queried is taken as stable.
fn client_by_bitness(pid: u32) -> Client {
    client(pid).unwrap_or(Client::Stable)
}

fn is_wow64(pid: u32) -> Option<bool> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut wow64 = 0;
        let ok = IsWow64Process(handle, &mut wow64);
        CloseHandle(handle);
        (ok != 0).then_some(wow64 != 0)
    }
}

pub struct Handle(HANDLE);

impl Handle {
    pub fn open(pid: u32) -> io::Result<Self> {
        let handle = unsafe { OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, 0, pid) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }

    pub fn is_alive(&self) -> bool {
        let mut code = 0u32;
        unsafe { GetExitCodeProcess(self.0, &mut code) != 0 && code == STILL_ACTIVE as u32 }
    }

    /// Parent folder of the process executable.
    #[cfg(feature = "stable")]
    pub fn game_folder(&self) -> Option<PathBuf> {
        self.executable()?.parent().map(PathBuf::from)
    }

    pub fn executable(&self) -> Option<PathBuf> {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(self.0, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) };
        if ok == 0 {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }

    /// Paths in memory are already native paths.
    pub fn host_path(&self, path: &str) -> PathBuf {
        PathBuf::from(path)
    }

    pub fn read(&self, address: u64, buf: &mut [u8]) -> io::Result<()> {
        let mut read = 0usize;
        let ok = unsafe {
            ReadProcessMemory(
                self.0,
                address as *const c_void,
                buf.as_mut_ptr().cast(),
                buf.len(),
                &mut read,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if read != buf.len() {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        Ok(())
    }

    /// Committed regions that are readable and writable, walked with `VirtualQueryEx`.
    pub fn regions(&self) -> Vec<super::Region> {
        let mut regions = Vec::new();
        let mut address = 0usize;

        loop {
            let mut info: MEMORY_BASIC_INFORMATION = unsafe { zeroed() };
            let written = unsafe {
                VirtualQueryEx(
                    self.0,
                    address as *const c_void,
                    &mut info,
                    size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if written == 0 {
                break;
            }

            let writable = info.Protect & (PAGE_READWRITE | PAGE_EXECUTE_READWRITE) != 0;
            let guarded = info.Protect & PAGE_GUARD != 0;
            if info.State == MEM_COMMIT && writable && !guarded {
                regions.push(super::Region {
                    address: info.BaseAddress as u64,
                    size: info.RegionSize,
                    executable: info.Protect & PAGE_EXECUTE_READWRITE != 0,
                    private: info.Type == MEM_PRIVATE,
                });
            }

            match (info.BaseAddress as usize).checked_add(info.RegionSize) {
                Some(next) if next > address => address = next,
                _ => break,
            }
        }

        regions
    }
}

// SAFETY: a process handle is just a kernel object reference; the Win32 calls
// used here are safe to make from any thread.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
