//! Reads every pen sample from `WM_POINTER` messages through an `HWND` subclass hook.
//! winit keeps handling the same messages for clicks; it has no tilt or eraser and reports
//! one pressure for a whole batch of samples.

use crate::{InputSource, PenQueue, PointerEvent, PointerPhase};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::Pointer::{
    GetPointerDeviceRects, GetPointerPenInfoHistory, POINTER_FLAG_DOWN, POINTER_FLAG_INCONTACT,
    POINTER_FLAG_UP, POINTER_PEN_INFO,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    PEN_FLAG_ERASER, PEN_FLAG_INVERTED, PEN_MASK_PRESSURE, WM_NCDESTROY, WM_POINTERDOWN,
    WM_POINTERUP, WM_POINTERUPDATE,
};

const SUBCLASS_ID: usize = 0x4649_4E4B; // "FINK"

/// All coalesced samples of the current pointer message, oldest first. Empty for touch.
unsafe fn pen_history(hwnd: HWND, pointer_id: u32) -> Vec<PointerEvent> {
    let mut count = 0;
    let _ = GetPointerPenInfoHistory(pointer_id, &mut count, None);
    let mut infos = vec![POINTER_PEN_INFO::default(); count as usize];
    if count == 0
        || GetPointerPenInfoHistory(pointer_id, &mut count, Some(infos.as_mut_ptr())).is_err()
    {
        return Vec::new();
    }
    infos.truncate(count as usize);
    let mut origin = POINT::default();
    let _ = ClientToScreen(hwnd, &mut origin);
    let (mut device, mut display) = (RECT::default(), RECT::default());
    let rects = GetPointerDeviceRects(infos[0].pointerInfo.sourceDevice, &mut device, &mut display)
        .is_ok()
        .then_some((device, display));
    infos
        .iter()
        .rev()
        .map(|info| pen_event(info, origin, rects))
        .collect()
}

/// Convert one sample to window pixels. `rects` are the tablet (himetric) and display areas.
fn pen_event(info: &POINTER_PEN_INFO, origin: POINT, rects: Option<(RECT, RECT)>) -> PointerEvent {
    let p = &info.pointerInfo;
    let pixel = (
        f64::from(p.ptPixelLocationRaw.x),
        f64::from(p.ptPixelLocationRaw.y),
    );
    // Himetric is finer than a pixel. Some drivers report a tablet area that does not match
    // the screen mapping, so it is only trusted when both positions agree.
    let (x, y) = rects
        .map(|(dev, disp)| {
            let scale = |v: i32, d: (i32, i32), s: (i32, i32)| {
                f64::from(s.0) + f64::from(v) * f64::from(s.1 - s.0) / f64::from(d.1 - d.0)
            };
            let h = p.ptHimetricLocationRaw;
            (
                scale(h.x, (dev.left, dev.right), (disp.left, disp.right)),
                scale(h.y, (dev.top, dev.bottom), (disp.top, disp.bottom)),
            )
        })
        .filter(|fine| (fine.0 - pixel.0).abs() < 2.0 && (fine.1 - pixel.1).abs() < 2.0)
        .unwrap_or(pixel);
    let has = |flag| p.pointerFlags.0 & flag != 0;
    PointerEvent {
        pointer_id: p.pointerId,
        source: InputSource::Pen,
        phase: if has(POINTER_FLAG_DOWN.0) {
            PointerPhase::Down
        } else if has(POINTER_FLAG_UP.0) {
            PointerPhase::Up
        } else if has(POINTER_FLAG_INCONTACT.0) {
            PointerPhase::Move
        } else {
            PointerPhase::Hover
        },
        x: x - f64::from(origin.x),
        y: y - f64::from(origin.y),
        pressure: if info.penMask & PEN_MASK_PRESSURE != 0 {
            f64::from(info.pressure) / 1024.0
        } else {
            0.5
        },
        tilt_x: f64::from(info.tiltX),
        tilt_y: f64::from(info.tiltY),
        twist: f64::from(info.rotation),
        eraser_tip: info.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0,
        time_ms: 0.0, // the app stamps samples with its own frame clock
    }
}

unsafe extern "system" fn pointer_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    ref_data: usize,
) -> LRESULT {
    let queue = ref_data as *const Mutex<Vec<PointerEvent>>;
    if matches!(msg, WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP) {
        let samples = pen_history(hwnd, (wparam.0 & 0xffff) as u32);
        if let Ok(mut guard) = (*queue).lock() {
            guard.extend(samples);
        }
    }
    if msg == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(pointer_subclass_proc), subclass_id);
        drop(Arc::from_raw(queue));
    }
    // Always forward so winit's IME (WM_IME_*) and window lifecycle keep working.
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

/// Start filling `queue` with pen samples for the window.
///
/// # Safety
/// `hwnd_raw` must be a live window owned by the calling thread.
pub unsafe fn install_pointer_subclass(hwnd_raw: isize, queue: PenQueue) -> bool {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let raw = Arc::into_raw(queue);
    let ok =
        SetWindowSubclass(hwnd, Some(pointer_subclass_proc), SUBCLASS_ID, raw as usize).as_bool();
    if !ok {
        drop(Arc::from_raw(raw));
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pen_samples_map_to_window_pixels() {
        let rect = |right, bottom| RECT {
            left: 0,
            top: 0,
            right,
            bottom,
        };
        let mut info = POINTER_PEN_INFO::default();
        info.pointerInfo.pointerFlags = POINTER_FLAG_DOWN | POINTER_FLAG_INCONTACT;
        info.pointerInfo.ptPixelLocationRaw = POINT { x: 500, y: 300 };
        info.pointerInfo.ptHimetricLocationRaw = POINT { x: 5005, y: 3002 };
        info.penMask = PEN_MASK_PRESSURE;
        info.pressure = 512;
        info.tiltX = -30;
        info.penFlags = PEN_FLAG_ERASER;
        let origin = POINT { x: 100, y: 50 };

        let e = pen_event(&info, origin, Some((rect(19200, 10800), rect(1920, 1080))));
        assert!((e.x - 400.5).abs() < 1e-6 && (e.y - 250.2).abs() < 1e-6);
        assert_eq!((e.phase, e.pressure), (PointerPhase::Down, 0.5));
        assert!(e.eraser_tip && e.tilt_x == -30.0);

        // A tablet area that does not match the screen, or none at all: use the pixel.
        for rects in [
            Some((rect(9600, 5400), rect(1920, 1080))),
            Some((rect(0, 0), rect(1920, 1080))),
            None,
        ] {
            let e = pen_event(&info, origin, rects);
            assert_eq!((e.x, e.y), (400.0, 250.0));
        }

        info.pointerInfo.pointerFlags = POINTER_FLAG_UP;
        info.pressure = 0;
        let e = pen_event(&info, origin, None);
        assert_eq!((e.phase, e.pressure), (PointerPhase::Up, 0.0));
        info.pointerInfo.pointerFlags = Default::default();
        assert_eq!(pen_event(&info, origin, None).phase, PointerPhase::Hover);
    }
}
