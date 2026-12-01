// SPDX-License-Identifier: GPL-3.0-only
// Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
// Copyright (C) 2026 bratietokone
// Original project: https://github.com/bratietokone/JPatch2

use chrono::NaiveDateTime;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use winapi::um::winbase::{GetPrivateProfileStringW, WritePrivateProfileStringW};

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}
fn wide_str(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[derive(Debug, Clone)]
pub enum LastUpdate {
    Valid(NaiveDateTime),
    Missing(String),
}

pub fn read_last_update(path: &Path) -> LastUpdate {
    if !path.is_file() {
        return LastUpdate::Missing("BIN\\run.ini отсутствует".to_string());
    }

    let section = wide_str("common");
    let key = wide_str("LAST_UPDATE");
    let default = wide_str("__JPATCH2_MISSING__");
    let file = wide(path.as_os_str());
    let mut buf = vec![0u16; 1024];

    let n = unsafe {
        GetPrivateProfileStringW(
            section.as_ptr(),
            key.as_ptr(),
            default.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            file.as_ptr(),
        )
    } as usize;

    let value = String::from_utf16_lossy(&buf[..n]).trim().to_string();
    if value == "__JPATCH2_MISSING__" || value.is_empty() {
        return LastUpdate::Missing("[common] LAST_UPDATE отсутствует".to_string());
    }

    match parse_last_update(&value) {
        Some(dt) => LastUpdate::Valid(dt),
        None => LastUpdate::Missing(format!("LAST_UPDATE имеет неверный формат: {}", value)),
    }
}

pub fn parse_last_update(value: &str) -> Option<NaiveDateTime> {
    const FORMATS: &[&str] = &[
        "%d/%m/%Y %H:%M:%S",
        "%d.%m.%Y %H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
    ];
    for fmt in FORMATS {
        if let Ok(v) = NaiveDateTime::parse_from_str(value.trim(), fmt) {
            return Some(v);
        }
    }
    None
}

pub fn write_last_update(path: &Path, value: NaiveDateTime) -> Result<(), String> {
    let section = wide_str("common");
    let key = wide_str("LAST_UPDATE");
    let value = wide_str(&value.format("%d/%m/%Y %H:%M:%S").to_string());
    let file = wide(path.as_os_str());
    let ok = unsafe {
        WritePrivateProfileStringW(
            section.as_ptr(),
            key.as_ptr(),
            value.as_ptr(),
            file.as_ptr(),
        )
    };
    if ok == 0 {
        Err(format!(
            "Не удалось записать LAST_UPDATE в {}",
            path.display()
        ))
    } else {
        Ok(())
    }
}
