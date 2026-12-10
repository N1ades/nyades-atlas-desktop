use std::{
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_FAILED, WAIT_TIMEOUT},
    Storage::FileSystem::{
        FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification, FindFirstChangeNotificationW,
        FindNextChangeNotification,
    },
    System::Threading::WaitForMultipleObjects,
};
struct Sub(HANDLE);
impl Drop for Sub {
    fn drop(&mut self) {
        unsafe {
            FindCloseChangeNotification(self.0);
        }
    }
}
fn subscribe(root: &Path) -> Result<Vec<Sub>, String> {
    let mut channels = vec![];
    for folder in [
        "Graph",
        "Notes",
        "Sources",
        "Maps",
        "Assets",
        "Workbench",
    ] {
        let p = root.join(folder);
        if !p.is_dir() {
            continue;
        }
        let name: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
        let h = unsafe {
            FindFirstChangeNotificationW(
                name.as_ptr(),
                1,
                FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_LAST_WRITE
                    | FILE_NOTIFY_CHANGE_SIZE,
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(format!(
                "Наблюдение за {folder}: {}",
                std::io::Error::last_os_error()
            ));
        }
        channels.push(Sub(h))
    }
    if channels.is_empty() {
        return Err("Нет каталогов для наблюдения".into());
    }
    Ok(channels)
}
fn observe(
    root: &Path,
    tx: mpsc::Sender<Result<(), String>>,
    ready: mpsc::Sender<Result<(), String>>,
) {
    let subs = match subscribe(root) {
        Ok(v) => v,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let h: Vec<_> = subs.iter().map(|s| s.0).collect();
    let _ = ready.send(Ok(()));
    let mut dirty = false;
    loop {
        let r = unsafe {
            WaitForMultipleObjects(
                h.len() as _,
                h.as_ptr(),
                0,
                if dirty { 260 } else { u32::MAX },
            )
        };
        if r == WAIT_TIMEOUT {
            dirty = false;
            if tx.send(Ok(())).is_err() {
                return;
            }
            continue;
        }
        if r == WAIT_FAILED
            || r as usize >= h.len()
            || unsafe { FindNextChangeNotification(h[r as usize]) } == 0
        {
            let _ = tx.send(Err(
                "Наблюдение остановилось: обнови вручную или перезапусти Atlas".into(),
            ));
            return;
        }
        dirty = true
    }
}
pub fn start(root: &Path) -> Result<Receiver<Result<(), String>>, String> {
    let p = root.to_owned();
    let (tx, rx) = mpsc::channel();
    let (rt, rr) = mpsc::channel();
    thread::spawn(move || observe(&p, tx, rt));
    rr.recv_timeout(Duration::from_secs(8))
        .map_err(|_| "Не удалось запустить наблюдение".to_string())??;
    Ok(rx)
}
