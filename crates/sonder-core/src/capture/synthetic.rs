//! Deterministic animated sources used for demos, UI tests, and the engine's
//! end-to-end tests. They depend on no devices or permissions.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::capture::slots::{AudioSlot, FrameSlot};
use crate::frame::RgbaFrame;

pub const DEMO_SCREEN_SIZE: (u32, u32) = (960, 540);
pub const DEMO_CAMERA_SIZE: (u32, u32) = (640, 360);
pub const DEMO_FPS: u64 = 24;
pub const DEMO_AUDIO_RATE: u32 = 48_000;

#[derive(Clone, Copy)]
struct Color {
    r: f32,
    g: f32,
    b: f32,
}

impl Color {
    const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: r as f32,
            g: g as f32,
            b: b as f32,
        }
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
    }
}

fn put(buf: &mut [u8], width: u32, height: u32, x: i32, y: i32, color: Color, alpha: f32) {
    if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
        return;
    }
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let idx = ((y as u32 * width + x as u32) * 4) as usize;
    let inv = 1.0 - alpha;
    buf[idx] = (buf[idx] as f32 * inv + color.r * alpha).clamp(0.0, 255.0) as u8;
    buf[idx + 1] = (buf[idx + 1] as f32 * inv + color.g * alpha).clamp(0.0, 255.0) as u8;
    buf[idx + 2] = (buf[idx + 2] as f32 * inv + color.b * alpha).clamp(0.0, 255.0) as u8;
    buf[idx + 3] = 255;
}

/// Signed distance to a rounded rectangle. Negative inside.
fn rounded_rect_distance(x: f32, y: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (x - cx).abs() - (hw - r);
    let qy = (y - cy).abs() - (hh - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

fn fill_rounded_rect(
    buf: &mut [u8],
    width: u32,
    height: u32,
    cx: f32,
    cy: f32,
    hw: f32,
    hh: f32,
    radius: f32,
    color: Color,
    alpha: f32,
) {
    let x0 = (cx - hw - 1.0).floor().max(0.0) as i32;
    let y0 = (cy - hh - 1.0).floor().max(0.0) as i32;
    let x1 = (cx + hw + 1.0).ceil().min(width as f32) as i32;
    let y1 = (cy + hh + 1.0).ceil().min(height as f32) as i32;
    let radius = radius.min(hw).min(hh);
    for y in y0..y1 {
        for x in x0..x1 {
            let d = rounded_rect_distance(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hw, hh, radius);
            let coverage = (0.5 - d).clamp(0.0, 1.0);
            if coverage > 0.0 {
                put(buf, width, height, x, y, color, alpha * coverage);
            }
        }
    }
}

fn fill_circle(
    buf: &mut [u8],
    width: u32,
    height: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    color: Color,
    alpha: f32,
) {
    let x0 = (cx - radius - 1.0).floor().max(0.0) as i32;
    let y0 = (cy - radius - 1.0).floor().max(0.0) as i32;
    let x1 = (cx + radius + 1.0).ceil().min(width as f32) as i32;
    let y1 = (cy + radius + 1.0).ceil().min(height as f32) as i32;
    for y in y0..y1 {
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let coverage = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            if coverage > 0.0 {
                put(buf, width, height, x, y, color, alpha * coverage);
            }
        }
    }
}

fn stroke_circle(
    buf: &mut [u8],
    width: u32,
    height: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    thickness: f32,
    color: Color,
    alpha: f32,
) {
    let outer = radius + thickness * 0.5;
    let inner = (radius - thickness * 0.5).max(0.0);
    let x0 = (cx - outer - 1.0).floor().max(0.0) as i32;
    let y0 = (cy - outer - 1.0).floor().max(0.0) as i32;
    let x1 = (cx + outer + 1.0).ceil().min(width as f32) as i32;
    let y1 = (cy + outer + 1.0).ceil().min(height as f32) as i32;
    for y in y0..y1 {
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            let coverage = (outer - d + 0.5).clamp(0.0, 1.0) * (d - inner + 0.5).clamp(0.0, 1.0);
            if coverage > 0.0 {
                put(buf, width, height, x, y, color, alpha * coverage);
            }
        }
    }
}

fn gradient_backdrop(width: u32, height: u32, t: f32, camera: bool) -> Vec<u8> {
    let mut buf = vec![0u8; (width * height * 4) as usize];
    // Palette: #09251c deep green, #A55704 burnt orange, #F3D2AF peach, #F8EADC cream.
    let top = if camera {
        Color::rgb(9, 37, 28)
    } else {
        Color::rgb(4, 17, 12)
    };
    let bottom = if camera {
        Color::rgb(165, 87, 4)
    } else {
        Color::rgb(124, 66, 3)
    };
    let drift = (t * 0.11).sin() * 0.5 + 0.5;
    let glow = Color::rgb(243, 210, 175);

    for y in 0..height {
        let v = y as f32 / (height - 1).max(1) as f32;
        let row_color = mix(top, bottom, v.powf(1.15));
        for x in 0..width {
            let u = x as f32 / (width - 1).max(1) as f32;
            // A soft moving sun/glow gives the demo a living, warm surface.
            let gx = 0.18 + drift * 0.64;
            let gy = 0.22 + 0.08 * (t * 0.17).sin();
            let dx = (u - gx) * (width as f32 / height as f32);
            let dy = v - gy;
            let glow_amount = (-(dx * dx + dy * dy) * 3.6).exp() * 0.34;
            let vignette = 1.0 - 0.34 * ((u - 0.5).powi(2) + (v - 0.5).powi(2));
            let c = mix(row_color, glow, glow_amount);
            let idx = ((y * width + x) * 4) as usize;
            buf[idx] = (c.r * vignette).clamp(0.0, 255.0) as u8;
            buf[idx + 1] = (c.g * vignette).clamp(0.0, 255.0) as u8;
            buf[idx + 2] = (c.b * vignette).clamp(0.0, 255.0) as u8;
            buf[idx + 3] = 255;
        }
    }
    buf
}

fn draw_tide_rings(buf: &mut [u8], width: u32, height: u32, t: f32, strength: f32) {
    let base_x = width as f32 * 0.18;
    let base_y = height as f32 * 0.86;
    let max_r = height as f32 * 1.05;
    let spacing = height as f32 * 0.085;
    let phase = (t * 0.42) % spacing;
    let mut r = spacing - phase;
    let mut i = 0;
    while r < max_r {
        let fade = (1.0 - r / max_r).clamp(0.0, 1.0);
        let color = if i % 2 == 0 {
            Color::rgb(248, 234, 220)
        } else {
            Color::rgb(243, 210, 175)
        };
        stroke_circle(
            buf,
            width,
            height,
            base_x,
            base_y,
            r,
            2.0,
            color,
            strength * (0.08 + 0.13 * fade),
        );
        r += spacing;
        i += 1;
    }
}

fn draw_screen_pattern(t: f32, width: u32, height: u32) -> Vec<u8> {
    let mut buf = gradient_backdrop(width, height, t, false);
    draw_tide_rings(&mut buf, width, height, t, 1.0);

    // Small star-like dust specks kept on a repeating grid.
    let cream = Color::rgb(248, 234, 220);
    for i in 0..26 {
        let fx = ((i * 73) % 97) as f32 / 97.0;
        let fy = ((i * 41) % 89) as f32 / 89.0;
        let tw = 0.35 + 0.35 * (t * (0.6 + (i % 5) as f32 * 0.11) + i as f32).sin();
        fill_circle(
            &mut buf,
            width,
            height,
            fx * width as f32,
            fy * height as f32,
            1.4 + (i % 3) as f32 * 0.5,
            cream,
            tw.abs() * 0.5,
        );
    }

    // A mock capture card window.
    let card_x = width as f32 * 0.62;
    let card_y = height as f32 * 0.47;
    let card_w = width as f32 * 0.27;
    let card_h = height as f32 * 0.36;
    let bob = (t * 0.3).sin() * height as f32 * 0.012;
    let cy = card_y + bob;

    fill_rounded_rect(
        &mut buf,
        width,
        height,
        card_x,
        cy + height as f32 * 0.018,
        card_w,
        card_h,
        height as f32 * 0.055,
        Color::rgb(2, 10, 7),
        0.4,
    );
    fill_rounded_rect(
        &mut buf,
        width,
        height,
        card_x,
        cy,
        card_w,
        card_h,
        height as f32 * 0.055,
        Color::rgb(9, 37, 28),
        0.94,
    );

    // Window chrome dots.
    let dot_y = cy - card_h + height as f32 * 0.045;
    let dot_x = card_x - card_w + width as f32 * 0.035;
    for (i, color) in [
        Color::rgb(165, 87, 4),
        Color::rgb(243, 210, 175),
        Color::rgb(248, 234, 220),
    ]
    .into_iter()
    .enumerate()
    {
        fill_circle(
            &mut buf,
            width,
            height,
            dot_x + i as f32 * width as f32 * 0.018,
            dot_y,
            height as f32 * 0.0075,
            color,
            0.95,
        );
    }

    // Soft preview thumbnail inside the card.
    let thumb_x = card_x;
    let thumb_y = cy - card_h * 0.18;
    let thumb_w = card_w * 0.84;
    let thumb_h = card_h * 0.58;
    fill_rounded_rect(
        &mut buf,
        width,
        height,
        thumb_x,
        thumb_y,
        thumb_w,
        thumb_h,
        height as f32 * 0.03,
        Color::rgb(124, 66, 3),
        1.0,
    );
    // A little rising sun inside the thumbnail.
    let sun_y = thumb_y + thumb_h * 0.22 - (t * 0.25).sin() * thumb_h * 0.05;
    fill_circle(
        &mut buf,
        width,
        height,
        thumb_x + thumb_w * 0.22,
        sun_y,
        thumb_h * 0.22,
        Color::rgb(248, 234, 220),
        0.94,
    );
    // Horizon strokes.
    for i in 0..4 {
        let yy = thumb_y + thumb_h * (0.42 + i as f32 * 0.11);
        fill_rounded_rect(
            &mut buf,
            width,
            height,
            thumb_x + thumb_w * (0.1 + i as f32 * 0.06),
            yy,
            thumb_w * (0.52 - i as f32 * 0.07),
            1.8,
            1.8,
            Color::rgb(243, 210, 175),
            0.42 - i as f32 * 0.06,
        );
    }

    // Text placeholder lines under the thumbnail.
    let line_base = cy + card_h * 0.34;
    fill_rounded_rect(
        &mut buf,
        width,
        height,
        card_x - card_w * 0.28,
        line_base,
        card_w * 0.32,
        height as f32 * 0.009,
        99.0,
        cream,
        0.68,
    );
    fill_rounded_rect(
        &mut buf,
        width,
        height,
        card_x - card_w * 0.36,
        line_base + height as f32 * 0.04,
        card_w * 0.24,
        height as f32 * 0.007,
        99.0,
        cream,
        0.32,
    );
    fill_rounded_rect(
        &mut buf,
        width,
        height,
        card_x - card_w * 0.42,
        line_base + height as f32 * 0.075,
        card_w * 0.18,
        height as f32 * 0.007,
        99.0,
        cream,
        0.2,
    );

    // A slow, breathing waveform bar along the bottom, like a quiet recording.
    let bar_y = height as f32 * 0.86;
    let bar_w = width as f32 * 0.42;
    let bar_x = width as f32 * 0.08;
    fill_rounded_rect(
        &mut buf,
        width,
        height,
        bar_x + bar_w * 0.5,
        bar_y,
        bar_w * 0.5,
        height as f32 * 0.003,
        99.0,
        cream,
        0.14,
    );
    let progress = (t * 0.055).fract();
    fill_rounded_rect(
        &mut buf,
        width,
        height,
        bar_x + bar_w * progress * 0.5,
        bar_y,
        bar_w * progress * 0.5,
        height as f32 * 0.003,
        99.0,
        Color::rgb(243, 210, 175),
        0.85,
    );
    fill_circle(
        &mut buf,
        width,
        height,
        bar_x + bar_w * progress,
        bar_y,
        height as f32 * 0.009,
        Color::rgb(248, 234, 220),
        0.95,
    );

    buf
}

fn draw_camera_pattern(t: f32, width: u32, height: u32) -> Vec<u8> {
    let mut buf = gradient_backdrop(width, height, t + 2.0, true);
    let cream = Color::rgb(248, 234, 220);

    // Bokeh-like discs drifting slowly.
    for i in 0..8 {
        let fx = ((i * 47) % 83) as f32 / 83.0;
        let fy = ((i * 29) % 71) as f32 / 71.0;
        let x = fx * width as f32 + (t * 0.13 + i as f32).sin() * width as f32 * 0.025;
        let y = fy * height as f32 + (t * 0.17 + i as f32 * 1.7).cos() * height as f32 * 0.04;
        let r = height as f32 * (0.028 + (i % 4) as f32 * 0.012);
        fill_circle(
            &mut buf,
            width,
            height,
            x,
            y,
            r,
            Color::rgb(243, 210, 175),
            0.14 + 0.05 * (i % 3) as f32,
        );
    }

    // A calm abstract portrait: shoulders and head, like a camera standby card.
    let breath = (t * 0.8).sin() * height as f32 * 0.008;
    fill_rounded_rect(
        &mut buf,
        width,
        height,
        width as f32 * 0.5,
        height as f32 * 0.98 + breath,
        width as f32 * 0.32,
        height as f32 * 0.34,
        height as f32 * 0.24,
        Color::rgb(4, 17, 12),
        0.92,
    );
    fill_circle(
        &mut buf,
        width,
        height,
        width as f32 * 0.5,
        height as f32 * 0.43 + breath,
        height as f32 * 0.17,
        Color::rgb(243, 210, 175),
        0.96,
    );
    // A small wave motif on the shoulder.
    let ring_phase = (t * 0.7) % 1.0;
    stroke_circle(
        &mut buf,
        width,
        height,
        width as f32 * 0.5,
        height as f32 * 0.78,
        height as f32 * (0.06 + ring_phase * 0.11),
        2.0,
        cream,
        0.42 * (1.0 - ring_phase),
    );
    stroke_circle(
        &mut buf,
        width,
        height,
        width as f32 * 0.5,
        height as f32 * 0.78,
        height as f32 * (0.03 + ring_phase * 0.05),
        2.0,
        cream,
        0.28 * (1.0 - ring_phase),
    );

    draw_tide_rings(&mut buf, width, height, t + 5.0, 0.7);
    buf
}

pub fn demo_frame(camera: bool, t: f32, width: u32, height: u32) -> RgbaFrame {
    let data = if camera {
        draw_camera_pattern(t, width, height)
    } else {
        draw_screen_pattern(t, width, height)
    };
    RgbaFrame::new(width, height, data)
}

/// Spawn a thread that publishes deterministic frames at 24 fps until `stop`
/// becomes true. The thread ends on its own and is intentionally detached.
pub fn spawn_video_demo(
    slot: Arc<FrameSlot>,
    stop: Arc<AtomicBool>,
    camera: bool,
) -> thread::JoinHandle<()> {
    thread::Builder::new()
        .name(if camera {
            "demo-camera".into()
        } else {
            "demo-screen".into()
        })
        .spawn(move || {
            let (w, h) = if camera {
                DEMO_CAMERA_SIZE
            } else {
                DEMO_SCREEN_SIZE
            };
            let start = Instant::now();
            let interval = Duration::from_micros(1_000_000 / DEMO_FPS);
            let mut next = Instant::now();
            while !stop.load(Ordering::Relaxed) {
                let frame = demo_frame(camera, start.elapsed().as_secs_f32(), w, h);
                slot.publish(frame);
                next += interval;
                let now = Instant::now();
                if next > now {
                    thread::sleep(next - now);
                } else if now.duration_since(next) > Duration::from_millis(200) {
                    // Never build a backlog; demo sources are best-effort.
                    next = now;
                }
            }
        })
        .expect("spawn demo video thread")
}

/// Gentle, deterministic demo audio: a soft two-tone hum with slow swells.
pub fn spawn_audio_demo(slot: Arc<AudioSlot>, stop: Arc<AtomicBool>) -> thread::JoinHandle<()> {
    slot.set_sample_rate(DEMO_AUDIO_RATE);
    thread::Builder::new()
        .name("demo-microphone".into())
        .spawn(move || {
            let start = Instant::now();
            let mut sample_cursor: u64 = 0;
            let mut next = Instant::now();
            while !stop.load(Ordering::Relaxed) {
                let t = start.elapsed().as_secs_f32();
                let mut block = [0.0f32; 960];
                for sample in &mut block {
                    let ts = sample_cursor as f32 / DEMO_AUDIO_RATE as f32;
                    let swell = 0.5 + 0.5 * (t * 0.9).sin();
                    let fundamental = (ts * 196.0 * std::f32::consts::TAU).sin();
                    let fifth = (ts * 293.66 * std::f32::consts::TAU).sin();
                    let chime = ((ts * 0.5).fract() * 8.0).sin().max(0.0).powi(4)
                        * (ts * 587.33 * std::f32::consts::TAU).sin();
                    *sample = 0.035 * (0.7 * fundamental + 0.3 * fifth) * (0.35 + 0.65 * swell)
                        + 0.022 * chime;
                    sample_cursor += 1;
                }
                slot.push(&block);
                next += Duration::from_millis(20);
                let now = Instant::now();
                if next > now {
                    thread::sleep(next - now);
                } else {
                    next = now;
                }
            }
        })
        .expect("spawn demo audio thread")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_screen_and_camera_frames_have_expected_dimensions() {
        let screen = demo_frame(false, 1.0, 480, 270);
        assert_eq!(screen.data.len(), 480 * 270 * 4);
        assert!(screen
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| px[3] == 255));
        let camera = demo_frame(true, 1.0, 320, 180);
        assert_eq!(camera.data.len(), 320 * 180 * 4);
    }

    #[test]
    fn demo_frames_change_over_time() {
        let a = demo_frame(false, 0.0, 320, 180);
        let b = demo_frame(false, 1.0, 320, 180);
        assert_ne!(a.pixels(), b.pixels());
    }
}
