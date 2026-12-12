use std::{path::Path, sync::Mutex, ptr::{null, null_mut}};
use serde::Serialize;
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE,
        REG_SZ, REG_OPTION_NON_VOLATILE, RegOpenKeyExW, RegCreateKeyExW,
        RegQueryValueExW, RegSetValueExW, RegDeleteValueW, RegCloseKey,
    },
};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Nyades Atlas";
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, PartialEq, Eq)]
enum Change { None, Set, Remove }

fn quote_local(path: &Path) -> Result<String, String> {
    let raw = path.to_str().ok_or("Unsupported path encoding")?;
    let s = raw.strip_prefix(r"\\?\").unwrap_or(raw);
    let b = s.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\'
        || s.chars().any(|c| c == '"' || c.is_control()) {
        return Err("Autostart requires an absolute local Windows path".into());
    }
    // Windows command-line parsing requires doubled trailing backslashes
    // immediately before a closing quote.
    let trailing = s.bytes().rev().take_while(|&c| c == b'\\').count();
    Ok(format!("\"{s}{}\"", "\\".repeat(trailing)))
}

fn launch_command(exe: &Path, vault: &Path) -> Result<String, String> {
    let command = format!("{} --vault {} --background", quote_local(exe)?, quote_local(vault)?);
    // Windows Run values are limited to 260 characters.
    if command.encode_utf16().count() >= 260 {
        return Err("Autostart command exceeds the Windows Run length limit".into());
    }
    Ok(command)
}

fn transition(current: Option<&str>, expected: &str, enabled: bool) -> Result<Change, String> {
    match (current, enabled) {
        (None, false) => Ok(Change::None),
        (None, true) => Ok(Change::Set),
        (Some(s), true) if s == expected => Ok(Change::None),
        (Some(s), false) if s == expected => Ok(Change::Remove),
        _ => Err("A different Nyades Atlas startup entry already exists; it was not changed".into()),
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Status {
    pub enabled: bool,
    pub conflict: bool,
}

enum Slot { Missing, Text(String), Other }
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) { unsafe { RegCloseKey(self.0); } }
}
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn reg_error(code: u32) -> String { std::io::Error::from_raw_os_error(code as i32).to_string() }
fn open(write: bool, create: bool) -> Result<Option<Key>, String> {
    let path = wide(KEY);
    let mut key: HKEY = null_mut();
    let access = KEY_QUERY_VALUE | if write { KEY_SET_VALUE } else { 0 };
    let code = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, access, &mut key) };
    if code == ERROR_SUCCESS { return Ok(Some(Key(key))); }
    if code != ERROR_FILE_NOT_FOUND { return Err(reg_error(code)); }
    if !create { return Ok(None); }
    let code = unsafe {
        RegCreateKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, null(), REG_OPTION_NON_VOLATILE,
            access, null(), &mut key, null_mut())
    };
    if code == ERROR_SUCCESS { Ok(Some(Key(key))) } else { Err(reg_error(code)) }
}
fn read(key: Option<&Key>) -> Result<Slot, String> {
    let Some(key) = key else { return Ok(Slot::Missing) };
    let name = wide(NAME);
    let mut kind = 0;
    let mut size = 0;
    let code = unsafe { RegQueryValueExW(key.0, name.as_ptr(), null(), &mut kind, null_mut(), &mut size) };
    if code == ERROR_FILE_NOT_FOUND { return Ok(Slot::Missing); }
    if code != ERROR_SUCCESS { return Err(reg_error(code)); }
    if kind != REG_SZ || size < 2 || size > 2048 || size % 2 != 0 { return Ok(Slot::Other); }
    let mut data = vec![0u16; (size / 2) as usize];
    let code = unsafe {
        RegQueryValueExW(key.0, name.as_ptr(), null(), &mut kind, data.as_mut_ptr().cast(), &mut size)
    };
    if code != ERROR_SUCCESS { return Err(reg_error(code)); }
    if kind != REG_SZ || size < 2 || size % 2 != 0 || size as usize > data.len()*2 { return Ok(Slot::Other); }
    data.truncate(size as usize/2);
    if data.pop() != Some(0) || data.contains(&0) { return Ok(Slot::Other); }
    Ok(String::from_utf16(&data).map(Slot::Text).unwrap_or(Slot::Other))
}
fn classify(slot: Slot, expected: &str) -> Status {
    match slot {
        Slot::Missing => Status { enabled: false, conflict: false },
        Slot::Text(s) if s == expected => Status { enabled: true, conflict: false },
        _ => Status { enabled: false, conflict: true },
    }
}
fn expected(vault: &Path) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    launch_command(&exe, vault)
}
pub fn status(vault: &Path) -> Result<Status, String> {
    let _guard = LOCK.lock().map_err(|_| "Autostart state unavailable")?;
    let expected = expected(vault)?;
    let key = open(false, false)?;
    Ok(classify(read(key.as_ref())?, &expected))
}
pub fn set(vault: &Path, enabled: bool) -> Result<Status, String> {
    let _guard = LOCK.lock().map_err(|_| "Autostart state unavailable")?;
    let expected = expected(vault)?;
    let key = open(true, enabled)?;
    let slot = read(key.as_ref())?;
    let current = match &slot {
        Slot::Missing => None,
        Slot::Text(s) => Some(s.as_str()),
        Slot::Other => return Err("A different Nyades Atlas startup entry already exists; it was not changed".into()),
    };
    let change = transition(current, &expected, enabled)?;
    let name = wide(NAME);
    match change {
        Change::None => {},
        Change::Set => {
            let key = key.as_ref().ok_or("Cannot open Windows Run key")?;
            let data = wide(&expected);
            let code = unsafe { RegSetValueExW(key.0, name.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len()*2) as u32) };
            if code != ERROR_SUCCESS { return Err(reg_error(code)); }
        },
        Change::Remove => {
            let key = key.as_ref().ok_or("Cannot open Windows Run key")?;
            let code = unsafe { RegDeleteValueW(key.0, name.as_ptr()) };
            if code != ERROR_SUCCESS { return Err(reg_error(code)); }
        },
    }
    let result = classify(read(key.as_ref())?, &expected);
    if result.conflict || result.enabled != enabled {
        return Err("Could not verify the Windows startup entry".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_keeps_quoted_executable_and_selected_vault_with_background() {
        let expected = r#""C:\Example Apps\Atlas\Atlas.exe" --vault "C:\Example Data\Project Notes" --background"#;
        assert_eq!(launch_command(Path::new(r"C:\Example Apps\Atlas\Atlas.exe"), Path::new(r"C:\Example Data\Project Notes")).unwrap(), expected);
    }

    #[test]
    fn extended_local_path_is_normalized_and_trailing_slash_is_quoted() {
        assert_eq!(launch_command(Path::new(r"\\?\C:\A B\Atlas.exe"), Path::new(r"C:\")).unwrap(), r#""C:\A B\Atlas.exe" --vault "C:\\" --background"#);
    }

    #[test]
    fn relative_or_nonlocal_or_invalid_or_too_long_path_is_refused() {
        let exe = Path::new(r"C:\Atlas.exe");
        for bad in [r"relative\Vault", r"\\server\share\Vault", "C:\\bad\"quote", "C:\\bad\nline"] {
            assert!(launch_command(exe, Path::new(bad)).is_err(), "{bad:?}");
        }
        let long = format!(r"C:\{}", "x".repeat(250));
        assert!(launch_command(exe, Path::new(&long)).is_err());
    }

    #[test]
    fn disabled_missing_entry_is_noop_and_enable_sets_once() {
        assert_eq!(transition(None, "expected", false).unwrap(), Change::None);
        assert_eq!(transition(None, "expected", true).unwrap(), Change::Set);
        assert_eq!(transition(Some("expected"), "expected", true).unwrap(), Change::None);
    }

    #[test]
    fn disable_removes_only_the_exact_managed_entry() {
        assert_eq!(transition(Some("expected"), "expected", false).unwrap(), Change::Remove);
        assert!(transition(Some("different"), "expected", true).is_err());
        assert!(transition(Some("different"), "expected", false).is_err());
    }
}
