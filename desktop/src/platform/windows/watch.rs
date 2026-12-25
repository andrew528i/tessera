use std::ptr;
use std::sync::OnceLock;
use std::thread;

use tessera_core::windows::wide;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetMessageW, MSG, PBT_APMSUSPEND, RegisterClassW, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_POWERBROADCAST, WM_SETTINGCHANGE, WM_WTSSESSION_CHANGE, WNDCLASSW, WTS_CONSOLE_DISCONNECT, WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK,
};

use super::target;
use crate::platform::{Event, Sink};

const CLASS: &str = "TesseraWatcher";

static EVENTS: OnceLock<Sink> = OnceLock::new();

pub fn start(sink: Sink) {
    if EVENTS.set(sink).is_err() {
        return;
    }
    thread::spawn(|| unsafe {
        let class = wide(CLASS);
        let definition = WNDCLASSW { lpfnWndProc: Some(received), lpszClassName: class.as_ptr(), ..Default::default() };
        RegisterClassW(&definition);
        let window = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null());
        if window.is_null() || WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) == 0 {
            eprintln!("Windows does not report when it is locked: {}", std::io::Error::last_os_error());
        }
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, ptr::null_mut(), Some(activated), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        report_target();
        report_motion();
        let mut message = MSG::default();
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    });
}

fn send(event: Event) {
    if let Some(sink) = EVENTS.get() {
        sink(event);
    }
}

pub fn report_target() {
    if let Some(target) = target::report() {
        send(target);
    }
}

fn report_motion() {
    let mut animated = 1i32;
    if unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, ptr::from_mut(&mut animated).cast(), 0) } != 0 {
        send(Event::ReducedMotion(animated == 0));
    }
}

fn locks(message: u32, reason: u32) -> bool {
    match message {
        WM_WTSSESSION_CHANGE => [WTS_SESSION_LOCK, WTS_CONSOLE_DISCONNECT, WTS_REMOTE_DISCONNECT].contains(&reason),
        WM_POWERBROADCAST => reason == PBT_APMSUSPEND,
        _ => false,
    }
}

unsafe extern "system" fn activated(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    report_target();
}

unsafe extern "system" fn received(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    if locks(message, first as u32) {
        send(Event::Locked);
    }
    if message == WM_SETTINGCHANGE {
        report_motion();
        send(Event::SystemDark(super::system_dark()));
    }
    unsafe { DefWindowProcW(window, message, first, second) }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PBT_APMRESUMEAUTOMATIC, WTS_SESSION_UNLOCK};

    use super::*;

    #[test]
    fn locking_switching_users_and_sleep_lock_the_vault() {
        for reason in [WTS_SESSION_LOCK, WTS_CONSOLE_DISCONNECT, WTS_REMOTE_DISCONNECT] {
            assert!(locks(WM_WTSSESSION_CHANGE, reason));
        }
        assert!(locks(WM_POWERBROADCAST, PBT_APMSUSPEND));
        assert!(!locks(WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK));
        assert!(!locks(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC));
    }
}
