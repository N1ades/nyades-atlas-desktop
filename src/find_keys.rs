//! Suppress the WebView2 Find bar for this window's Ctrl+F only. Unlike
//! SetHandled(true), the per-event setting keeps delivering one normal DOM keydown.
//! There is no global hotkey, second IPC dispatch, or change to other accelerators.
use webview2_com::{
    AcceleratorKeyPressedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        ICoreWebView2AcceleratorKeyPressedEventArgs2, ICoreWebView2Controller,
    },
};
use windows_core::Interface;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_F, VK_MENU, VK_SHIFT,
};

fn is_find(key: u32, control: bool, shift: bool, alt: bool) -> bool {
    key == u32::from(VK_F) && control && !shift && !alt
}

pub fn install(controller: &ICoreWebView2Controller) -> windows_core::Result<()> {
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(|_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut key = 0;
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
        // All calls run inside the controller's synchronous, UI-thread callback.
        unsafe {
            args.VirtualKey(&mut key)?;
            if key != u32::from(VK_F) {
                return Ok(());
            }
            args.KeyEventKind(&mut kind)?;
            let down = |v: u16| GetKeyState(i32::from(v)) < 0;
            if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                && is_find(key, down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU))
            {
                if let Ok(event) = args.cast::<ICoreWebView2AcceleratorKeyPressedEventArgs2>() {
                    event.SetIsBrowserAcceleratorKeyEnabled(false)?;
                }
            }
        }
        Ok(())
    }));
    // This subscription is owned by this controller, not by the desktop or
    // process. Closing to tray destroys it; rebuilding the WebView installs once.
    let mut token = 0;
    unsafe { controller.add_AcceleratorKeyPressed(&handler, &mut token) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_plain_ctrl_f_belongs_to_atlas() {
        for key in 0..=255 {
            for modifiers in 0..8 {
                assert_eq!(
                    is_find(
                        key,
                        modifiers & 1 != 0,
                        modifiers & 2 != 0,
                        modifiers & 4 != 0
                    ),
                    key == 0x46 && modifiers == 1
                );
            }
        }
    }
}
