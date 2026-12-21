//! Direct Windows `WM_POINTER` pen history reader and `HWND` subclass hook
//! for 240Hz coalesced stylus input with zero interference to `WM_IME_*`.

use crate::{InputSource, PointerEvent, PointerPhase};
use std::sync::{Arc, Mutex};
use thiserror::Error;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::Pointer::{GetPointerPenInfoHistory, POINTER_PEN_INFO};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::WM_NCDESTROY;

const WM_POINTERUPDATE: u32 = 0x0245;
const WM_POINTERDOWN: u32 = 0x0246;
const WM_POINTERUP: u32 = 0x0247;
const PEN_FLAG_ERASER: u32 = 0x0000_0004;
const SUBCLASS_ID: usize = 0x4649_4E4B; // "FINK"

pub type Win32PenQueue = Arc<Mutex<Vec<PointerEvent>>>;

#[derive(Debug, Error)]
pub enum Win32PenError {
    #[error("Windows pointer API error: {0}")]
    Api(#[from] windows::core::Error),
}

/// Read all coalesced `POINTER_PEN_INFO` entries for `pointer_id` in chronological order.
pub fn fetch_pointer_pen_history(
    pointer_id: u32,
    phase: PointerPhase,
    origin_x: f64,
    origin_y: f64,
    zoom: f64,
) -> Result<Vec<PointerEvent>, Win32PenError> {
    unsafe {
        let mut count: u32 = 0;
        let _ = GetPointerPenInfoHistory(pointer_id, &mut count, None);
        if count == 0 {
            return Ok(Vec::new());
        }
        let mut buf = vec![POINTER_PEN_INFO::default(); count as usize];
        GetPointerPenInfoHistory(pointer_id, &mut count, Some(buf.as_mut_ptr()))?;
        buf.truncate(count as usize);

        let inv_zoom = if zoom > 0.0 { 1.0 / zoom } else { 1.0 };
        let events = buf
            .into_iter()
            .rev()
            .map(|info| {
                let pt = info.pointerInfo.ptPixelLocation;
                let pressure = (info.pressure as f64 / 1024.0).clamp(0.03, 1.0);
                PointerEvent {
                    pointer_id,
                    source: InputSource::Pen,
                    phase,
                    x: (pt.x as f64 - origin_x) * inv_zoom,
                    y: (pt.y as f64 - origin_y) * inv_zoom,
                    pressure,
                    tilt_x: info.tiltX as f64,
                    tilt_y: info.tiltY as f64,
                    twist: info.rotation as f64,
                    eraser_tip: (info.penFlags & PEN_FLAG_ERASER) != 0,
                    time_ms: info.pointerInfo.dwTime as f64,
                }
            })
            .collect();
        Ok(events)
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
    let phase = match msg {
        WM_POINTERDOWN => Some(PointerPhase::Down),
        WM_POINTERUPDATE => Some(PointerPhase::Move),
        WM_POINTERUP => Some(PointerPhase::Up),
        _ => None,
    };
    if let Some(p) = phase {
        let pointer_id = (wparam.0 & 0xffff) as u32;
        if let Ok(events) = fetch_pointer_pen_history(pointer_id, p, 0.0, 0.0, 1.0) {
            if !events.is_empty() && ref_data != 0 {
                let queue = &*(ref_data as *const Mutex<Vec<PointerEvent>>);
                if let Ok(mut guard) = queue.lock() {
                    guard.extend(events);
                }
            }
        }
    }
    if msg == WM_NCDESTROY && ref_data != 0 {
        let _ = RemoveWindowSubclass(hwnd, Some(pointer_subclass_proc), subclass_id);
        drop(Arc::from_raw(ref_data as *const Mutex<Vec<PointerEvent>>));
    }
    // Always forward so winit's IME (WM_IME_*) and window lifecycle keep working.
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

/// Install the `WM_POINTER` subclass hook on the `HWND` created by `winit`/`eframe`.
/// Must be called on the UI thread that owns `hwnd`.
pub fn install_pointer_subclass(hwnd_raw: *mut core::ffi::c_void, queue: Win32PenQueue) -> bool {
    let hwnd = HWND(hwnd_raw);
    let raw_ptr = Arc::into_raw(queue) as usize;
    unsafe {
        let ok =
            SetWindowSubclass(hwnd, Some(pointer_subclass_proc), SUBCLASS_ID, raw_ptr).as_bool();
        if !ok {
            drop(Arc::from_raw(raw_ptr as *const Mutex<Vec<PointerEvent>>));
        }
        ok
    }
}
