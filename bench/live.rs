//! Put into the released source by `prepare.mjs`: with `BENCH_LIVE` set, the app gets the wheel and
//! the pen from here, in its real window, and prints the time between its frames.

use eframe::egui::{self, pos2, vec2, Event, Modifiers, MouseWheelUnit, PointerButton};
use std::sync::Mutex;
use std::time::Instant;

static FRAMES: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
const WARM: usize = 90;
const EACH: usize = 360;

pub fn drive(ctx: &egui::Context, input: &mut egui::RawInput) {
    if std::env::var_os("BENCH_LIVE").is_none() {
        return;
    }
    ctx.request_repaint();
    let mut frames = FRAMES.lock().unwrap();
    frames.push(Instant::now());
    let n = frames.len();
    let modifiers = Modifiers::NONE;
    let screen = ctx.screen_rect();
    let middle = screen.center();
    let button = |pos, pressed| {
        let button = PointerButton::Primary;
        vec![Event::PointerMoved(pos), Event::PointerButton { pos, button, pressed, modifiers }]
    };
    input.events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerGone));
    if n < WARM {
        input.events.push(Event::PointerMoved(middle));
    } else if n < WARM + EACH {
        // Down and up again.
        let y = if n < WARM + EACH / 2 { -30. } else { 30. };
        let unit = MouseWheelUnit::Point;
        input.events.push(Event::MouseWheel { unit, delta: vec2(0., y), modifiers });
    } else {
        let step = n - WARM - EACH;
        let (stroke, part) = (step / 45, step % 45);
        let at = |k: f32| {
            let u = (part as f32 + k) / 45.;
            pos2(middle.x - 200. + u * 400., 260. + (stroke % 8) as f32 * 50. + (u * 40.).sin() * 9.)
        };
        input.events.extend(match part {
            0 => button(at(0.), true),
            40 => button(at(0.), false),
            1..=39 => (0..4).map(|k| Event::PointerMoved(at(k as f32 / 4.))).collect(),
            _ => vec![],
        });
    }
    if n == WARM + 2 * EACH {
        for (id, from) in [("live_scroll", WARM), ("live_write", WARM + EACH)] {
            let times = frames[from..from + EACH - 1].windows(2);
            let mut times: Vec<f64> = times.map(|t| (t[1] - t[0]).as_secs_f64() * 1e3).collect();
            let fps = times.len() as f64 * 1e3 / times.iter().sum::<f64>();
            times.sort_by(f64::total_cmp);
            let slow = times[times.len() * 99 / 100];
            println!("BENCH {{\"id\":\"{id}_fps\",\"x\":0,\"unit\":\"fps\",\"value\":{fps:.2}}}");
            println!("BENCH {{\"id\":\"{id}_p99\",\"x\":0,\"unit\":\"ms\",\"value\":{slow:.2}}}");
        }
        std::process::exit(0);
    }
}
