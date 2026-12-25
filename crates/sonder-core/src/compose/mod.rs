//! CPU compositor and preview encoder.
//!
//! The compositor owns the "look" of a recording: a deep-green to burnt-orange
//! tide backdrop, a rounded screen card, an optional camera picture-in-picture,
//! and native detection boxes. It consumes RGBA frames and produces RGBA, NV12
//! (for FFmpeg), and JPEG previews.

use std::sync::OnceLock;

use anyhow::{anyhow, Result};
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use jpeg_encoder::{ColorType, Encoder};
use rayon::prelude::*;
use rayon::ThreadPool;

use crate::config::PipCorner;
use crate::frame::RgbaFrame;

pub const PREVIEW_WIDTH: u32 = 640;
pub const PREVIEW_HEIGHT: u32 = 360;

/// Dedicated 2-thread pool for per-frame resize and NV12 conversion. Keeping
/// this off rayon's default all-core pool prevents recording from saturating
/// every CPU thread while leaving headroom for capture and the OS.
fn parallel_pool() -> &'static ThreadPool {
    static POOL: OnceLock<ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .thread_name(|index| format!("sonder-compose-{index}"))
            .build()
            .expect("build compose thread pool")
    })
}

/// Camera picture-in-picture dimensions for a stage size. Camera capture uses
/// the same value on Linux so FFmpeg can deliver frames at their final size.
pub fn pip_size(width: u32, _height: u32) -> (u32, u32) {
    let pip_w = (width as f32 * 0.228).round() as u32;
    let pip_h = ((pip_w as f32 * 9.0 / 16.0).round() as u32).max(2);
    (pip_w, pip_h)
}

/// Standalone preview encoder so JPEG resizing can run on its own worker
/// thread, off the recording's critical path.
pub struct PreviewEncoder {
    resizer: Resizer,
    rgba: Vec<u8>,
    jpeg: Vec<u8>,
}

impl Default for PreviewEncoder {
    fn default() -> Self {
        Self::new()
    }
}

impl PreviewEncoder {
    pub fn new() -> Self {
        Self {
            resizer: Resizer::new(),
            rgba: Vec::new(),
            jpeg: Vec::new(),
        }
    }

    pub fn encode(&mut self, stage: &[u8], width: u32, height: u32, quality: u8) -> Result<&[u8]> {
        let src = ImageRef::new(width, height, stage, PixelType::U8x4)?;
        let mut dst = Image::new(PREVIEW_WIDTH, PREVIEW_HEIGHT, PixelType::U8x4);
        self.resizer.resize(
            &src,
            &mut dst,
            &ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear)),
        )?;
        self.rgba.clear();
        self.rgba.extend_from_slice(dst.buffer());
        self.jpeg.clear();
        let encoder = Encoder::new(&mut self.jpeg, quality);
        encoder.encode(
            &self.rgba,
            PREVIEW_WIDTH as u16,
            PREVIEW_HEIGHT as u16,
            ColorType::Rgba,
        )?;
        Ok(&self.jpeg)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    fn new(x: f32, y: f32, w: u32, h: u32) -> Self {
        Self {
            x: x.round() as i32,
            y: y.round() as i32,
            w,
            h,
        }
    }
}

/// A detection rectangle in normalized stage coordinates. The detection
/// milestone fills these; the compositor already knows how to draw them.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: [u8; 3],
}

pub struct Compositor {
    width: u32,
    height: u32,
    background: Vec<u8>,
    stage: Vec<u8>,
    nv12: Vec<u8>,
    preview_encoder: PreviewEncoder,
    resizer: Resizer,
    /// Pre-rendered backgrounds (backdrop + card shadows) for each PiP corner
    /// when screen and camera are both visible. Shadows are deterministic and
    /// static for a session, so paying for them every frame is wasted work.
    both_bases: [Option<Vec<u8>>; 4],
    both_dims: Option<(u32, u32)>,
}

impl Compositor {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        if width < 64 || height < 64 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return Err(anyhow!(
                "compositor dimensions must be even and at least 64 pixels"
            ));
        }
        Ok(Self {
            width,
            height,
            background: make_background(width, height),
            stage: vec![0; (width * height * 4) as usize],
            nv12: vec![0; (width * height * 3 / 2) as usize],
            preview_encoder: PreviewEncoder::new(),
            resizer: Resizer::new(),
            both_bases: [None, None, None, None],
            both_dims: None,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Compose one output frame and return the packed RGBA stage.
    ///
    /// `camera_enabled` is separate from `camera` so the screen does not jump
    /// to a different size while the camera is still waking up.
    pub fn composite<'a>(
        &'a mut self,
        screen: Option<&RgbaFrame>,
        camera: Option<&RgbaFrame>,
        camera_enabled: bool,
        corner: PipCorner,
        boxes: &[OverlayBox],
    ) -> &'a [u8] {
        let both = camera_enabled && screen.is_some();
        if both {
            let screen = screen.expect("checked above");
            let corner_index = corner_index(corner);
            self.prepare_both_base(corner, corner_index, screen.width, screen.height);
            self.stage.copy_from_slice(
                self.both_bases[corner_index]
                    .as_deref()
                    .expect("prepared above"),
            );

            let screen_rect = self.both_screen_rect(screen.width, screen.height);
            let radius = self.screen_radius();
            self.draw_fitted(screen, screen_rect, radius, false);
            stroke_round_rect(
                &mut self.stage,
                self.width,
                self.height,
                screen_rect,
                radius,
                1.5,
                [248, 234, 220],
                0.26,
            );

            if let Some(camera) = camera {
                let pip = self.pip_rect(corner);
                let radius = self.pip_radius(pip.w);
                self.draw_fitted(camera, pip, radius, true);
                stroke_round_rect(
                    &mut self.stage,
                    self.width,
                    self.height,
                    pip,
                    radius,
                    (pip.w as f32 * 0.018).round().max(2.0),
                    [248, 234, 220],
                    0.94,
                );
            }
        } else {
            self.stage.copy_from_slice(&self.background);
            if let Some(screen) = screen {
                let placed = contain_rect(
                    screen.width,
                    screen.height,
                    self.width as f32,
                    self.height as f32,
                );
                let dest = Rect::new(placed.0, placed.1, placed.2, placed.3);
                self.draw_fitted(screen, dest, 0.0, false);
            }
            if let Some(camera) = camera {
                if screen.is_none() {
                    let dest = Rect {
                        x: 0,
                        y: 0,
                        w: self.width,
                        h: self.height,
                    };
                    self.draw_fitted(camera, dest, 0.0, true);
                }
            }
        }

        if !boxes.is_empty() {
            draw_boxes(&mut self.stage, self.width, self.height, boxes);
        }

        &self.stage
    }

    fn both_screen_rect(&self, src_w: u32, src_h: u32) -> Rect {
        let mx = self.width as f32 * 0.045;
        let my = self.height as f32 * 0.06;
        let avail_w = (self.width as f32 - 2.0 * mx).max(1.0);
        let avail_h = (self.height as f32 - 2.0 * my).max(1.0);
        let placed = contain_rect(src_w, src_h, avail_w, avail_h);
        Rect::new(mx + placed.0, my + placed.1, placed.2, placed.3)
    }

    fn screen_radius(&self) -> f32 {
        (self.width as f32 * 0.018).round()
    }

    fn pip_rect(&self, corner: PipCorner) -> Rect {
        let (pip_w, pip_h) = pip_size(self.width, self.height);
        let margin_x = (self.width as f32 * 0.058).round() as i32;
        let margin_y = (self.height as f32 * 0.072).round() as i32;
        let x = match corner {
            PipCorner::TopLeft | PipCorner::BottomLeft => margin_x,
            PipCorner::TopRight | PipCorner::BottomRight => {
                self.width as i32 - margin_x - pip_w as i32
            }
        };
        let y = match corner {
            PipCorner::TopLeft | PipCorner::TopRight => margin_y,
            PipCorner::BottomLeft | PipCorner::BottomRight => {
                self.height as i32 - margin_y - pip_h as i32
            }
        };
        Rect {
            x,
            y,
            w: pip_w,
            h: pip_h,
        }
    }

    fn pip_radius(&self, pip_w: u32) -> f32 {
        (pip_w as f32 * 0.085).round().max(8.0)
    }

    /// Build (once per corner and source size) the backdrop with the screen and
    /// PiP shadows already painted. Shadows are static for the whole session, so
    /// they must not be recomputed for every frame.
    fn prepare_both_base(
        &mut self,
        corner: PipCorner,
        corner_slot: usize,
        screen_w: u32,
        screen_h: u32,
    ) {
        let dims = (screen_w, screen_h);
        if self.both_dims != Some(dims) {
            self.both_dims = Some(dims);
            self.both_bases = [None, None, None, None];
        }
        if self.both_bases[corner_slot].is_some() {
            return;
        }
        let mut base = self.background.clone();
        let screen_rect = self.both_screen_rect(screen_w, screen_h);
        draw_soft_shadow(
            &mut base,
            self.width,
            self.height,
            screen_rect,
            self.screen_radius(),
            (self.height as f32 * 0.018).round() as i32,
            0.38,
        );
        let pip = self.pip_rect(corner);
        let pip_radius = self.pip_radius(pip.w);
        draw_soft_shadow(
            &mut base,
            self.width,
            self.height,
            pip,
            pip_radius,
            (self.height as f32 * 0.024).round() as i32,
            0.50,
        );
        self.both_bases[corner_slot] = Some(base);
    }

    /// Resize the current stage to a compact JPEG for the live preview.
    pub fn preview_jpeg(&mut self, quality: u8) -> Result<&[u8]> {
        let Self {
            preview_encoder,
            stage,
            width,
            height,
            ..
        } = self;
        preview_encoder.encode(stage, *width, *height, quality)
    }

    /// Copy the composed stage for asynchronous preview encoding.
    pub fn stage_copy(&self) -> Vec<u8> {
        self.stage.clone()
    }

    /// Convert the current stage to NV12 (BT.709 limited range).
    pub fn nv12(&mut self) -> &[u8] {
        rgba_to_nv12(&self.stage, self.width, self.height, &mut self.nv12);
        &self.nv12
    }

    /// Test and tooling helper: draw a frame directly into a fresh stage.
    #[cfg(test)]
    pub fn stage_pixels(&self) -> &[u8] {
        &self.stage
    }

    fn draw_fitted(&mut self, src: &RgbaFrame, dest: Rect, radius: f32, crop_cover: bool) {
        if dest.w == 0 || dest.h == 0 || src.width == 0 || src.height == 0 {
            return;
        }
        // Camera frames on Linux are captured at the final PiP size, so skip
        // the resizer entirely when the source already matches the target.
        if src.width == dest.w && src.height == dest.h {
            blend_rounded(
                &mut self.stage,
                self.width,
                self.height,
                src.pixels(),
                dest.x,
                dest.y,
                dest.w,
                dest.h,
                radius,
            );
            return;
        }
        let src_aspect = src.width as f32 / src.height as f32;
        let dst_aspect = dest.w as f32 / dest.h as f32;
        let options = if crop_cover && (src_aspect - dst_aspect).abs() > 0.002 {
            let mut crop_w = src.width as f64;
            let mut crop_h = src.height as f64;
            if src_aspect > dst_aspect {
                crop_w = src.height as f64 * dst_aspect as f64;
            } else {
                crop_h = src.width as f64 / dst_aspect as f64;
            }
            let left = (src.width as f64 - crop_w) * 0.5;
            let top = (src.height as f64 - crop_h) * 0.5;
            ResizeOptions::new()
                .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
                .crop(left, top, crop_w, crop_h)
        } else {
            ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
        };

        let scaled = match self.resize_rgba(src, dest.w, dest.h, &options) {
            Ok(pixels) => pixels,
            Err(_) => return,
        };
        blend_rounded(
            &mut self.stage,
            self.width,
            self.height,
            &scaled,
            dest.x,
            dest.y,
            dest.w,
            dest.h,
            radius,
        );
    }

    fn resize_rgba(
        &mut self,
        src: &RgbaFrame,
        dest_w: u32,
        dest_h: u32,
        options: &ResizeOptions,
    ) -> Result<Vec<u8>> {
        let src_image = ImageRef::new(src.width, src.height, src.pixels(), PixelType::U8x4)?;
        let mut dst = Image::new(dest_w, dest_h, PixelType::U8x4);
        let resizer = &mut self.resizer;
        parallel_pool().install(|| resizer.resize(&src_image, &mut dst, options))?;
        Ok(dst.into_vec())
    }
}

/// Fit `src` inside `avail_w` x `avail_h`, returning (x, y, width, height).
fn contain_rect(src_w: u32, src_h: u32, avail_w: f32, avail_h: f32) -> (f32, f32, u32, u32) {
    let src_aspect = src_w as f32 / src_h.max(1) as f32;
    let avail_aspect = avail_w / avail_h.max(1.0);
    let (w, h) = if src_aspect > avail_aspect {
        (avail_w, avail_w / src_aspect)
    } else {
        (avail_h * src_aspect, avail_h)
    };
    let w = (w.round() as u32).max(2).min(avail_w.round() as u32);
    let h = (h.round() as u32).max(2).min(avail_h.round() as u32);
    let x = (avail_w - w as f32) * 0.5;
    let y = (avail_h - h as f32) * 0.5;
    (x, y, w, h)
}

fn rounded_corner_coverage(x: u32, y: u32, w: u32, h: u32, radius: f32) -> f32 {
    if radius <= 0.0 {
        return 1.0;
    }
    let r = radius.min(w as f32 * 0.5).min(h as f32 * 0.5);
    let px = x as f32 + 0.5;
    let py = y as f32 + 0.5;
    let cx = if px < r {
        r
    } else if px > w as f32 - r {
        w as f32 - r
    } else {
        px
    };
    let cy = if py < r {
        r
    } else if py > h as f32 - r {
        h as f32 - r
    } else {
        py
    };
    if (cx - px).abs() < f32::EPSILON && (cy - py).abs() < f32::EPSILON {
        return 1.0;
    }
    let distance = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
    (r - distance + 0.5).clamp(0.0, 1.0)
}

fn corner_index(corner: PipCorner) -> usize {
    match corner {
        PipCorner::TopLeft => 0,
        PipCorner::TopRight => 1,
        PipCorner::BottomLeft => 2,
        PipCorner::BottomRight => 3,
    }
}

/// Copy an opaque RGBA image into the stage at `(x0, y0)`, clipping rounded
/// corners. Every pixel outside the small corner bands takes a row-wise memcpy
/// path; only the corner pixels pay for per-pixel coverage math.
#[allow(clippy::too_many_arguments)]
fn blend_rounded(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    src: &[u8],
    x0: i32,
    y0: i32,
    w: u32,
    h: u32,
    radius: f32,
) {
    if w == 0 || h == 0 {
        return;
    }
    let visible_x0 = x0.max(0);
    let visible_y0 = y0.max(0);
    let visible_x1 = (x0 + w as i32).min(dst_w as i32);
    let visible_y1 = (y0 + h as i32).min(dst_h as i32);
    if visible_x0 >= visible_x1 || visible_y0 >= visible_y1 {
        return;
    }
    let vis_sx0 = (visible_x0 - x0) as u32;
    let vis_sx1 = (visible_x1 - x0) as u32;

    if radius <= 0.5 {
        let len = (vis_sx1 - vis_sx0) as usize * 4;
        for dy in visible_y0..visible_y1 {
            let sy = (dy - y0) as u32;
            let si = ((sy * w + vis_sx0) * 4) as usize;
            let di = ((dy as u32 * dst_w + visible_x0 as u32) * 4) as usize;
            dst[di..di + len].copy_from_slice(&src[si..si + len]);
        }
        return;
    }

    let r = radius.min(w as f32 * 0.5).min(h as f32 * 0.5);
    // Only pixels inside these bands can be touched by a rounded corner.
    let band = ((r.ceil() as u32) + 1).min(w / 2).min(h / 2 + 1);

    for dy in visible_y0..visible_y1 {
        let sy = (dy - y0) as u32;
        let src_row = (sy * w) as usize * 4;
        let dst_row = (dy as u32 * dst_w) as usize * 4;
        let corner_row = sy < band || sy >= h.saturating_sub(band);
        if !corner_row {
            let si = src_row + vis_sx0 as usize * 4;
            let di = dst_row + visible_x0 as usize * 4;
            let len = (vis_sx1 - vis_sx0) as usize * 4;
            dst[di..di + len].copy_from_slice(&src[si..si + len]);
            continue;
        }

        let left_end = band.min(vis_sx1);
        for sx in vis_sx0..left_end {
            blend_rounded_pixel(
                dst,
                dst_w,
                dy,
                x0 + sx as i32,
                src,
                src_row + sx as usize * 4,
                sx,
                sy,
                w,
                h,
                r,
            );
        }

        let right_start = w.saturating_sub(band);
        let mid_start = left_end.max(vis_sx0);
        let mid_end = right_start.min(vis_sx1);
        if mid_end > mid_start {
            let si = src_row + mid_start as usize * 4;
            let di = dst_row + (x0 + mid_start as i32) as usize * 4;
            let len = (mid_end - mid_start) as usize * 4;
            dst[di..di + len].copy_from_slice(&src[si..si + len]);
        }

        let right_begin = right_start.max(vis_sx0).max(left_end);
        for sx in right_begin..vis_sx1 {
            blend_rounded_pixel(
                dst,
                dst_w,
                dy,
                x0 + sx as i32,
                src,
                src_row + sx as usize * 4,
                sx,
                sy,
                w,
                h,
                r,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blend_rounded_pixel(
    dst: &mut [u8],
    dst_w: u32,
    dy: i32,
    dx: i32,
    src: &[u8],
    si: usize,
    sx: u32,
    sy: u32,
    w: u32,
    h: u32,
    radius: f32,
) {
    let coverage = rounded_corner_coverage(sx, sy, w, h, radius);
    if coverage <= 0.0 {
        return;
    }
    let di = ((dy as u32 * dst_w + dx as u32) * 4) as usize;
    let alpha = (src[si + 3] as f32 / 255.0) * coverage;
    if alpha >= 0.999 {
        dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
        dst[di + 3] = 255;
        return;
    }
    let inv = 1.0 - alpha;
    dst[di] = (dst[di] as f32 * inv + src[si] as f32 * alpha).round() as u8;
    dst[di + 1] = (dst[di + 1] as f32 * inv + src[si + 1] as f32 * alpha).round() as u8;
    dst[di + 2] = (dst[di + 2] as f32 * inv + src[si + 2] as f32 * alpha).round() as u8;
    dst[di + 3] = 255;
}

#[allow(clippy::too_many_arguments)]
fn stroke_round_rect(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    rect: Rect,
    radius: f32,
    thickness: f32,
    color: [u8; 3],
    alpha: f32,
) {
    if rect.w == 0 || rect.h == 0 {
        return;
    }
    let outer = radius.min(rect.w as f32 * 0.5).min(rect.h as f32 * 0.5);
    let inner = (outer - thickness).max(0.0);
    let x_min = (rect.x - 1).max(0);
    let x_max = (rect.x + rect.w as i32 + 1).min(dst_w as i32);
    let y_min = (rect.y - 1).max(0);
    let y_max = (rect.y + rect.h as i32 + 1).min(dst_h as i32);
    if x_min >= x_max || y_min >= y_max {
        return;
    }

    // Work only near the outline. Scanning the full bounding box for a 1920px
    // card turned a 1.5px border into millions of SDF evaluations per frame.
    let reach = (outer + thickness + 1.0).ceil() as i32;
    let band_x = reach.min(rect.w as i32 / 2 + 1);
    let band_y = reach.min(rect.h as i32 / 2 + 1);
    let top_end = (rect.y + band_y).min(y_max);
    let bottom_start = (rect.y + rect.h as i32 - band_y).max(top_end).max(y_min);
    let left_end = (rect.x + band_x).min(x_max);
    let right_start = (rect.x + rect.w as i32 - band_x).max(left_end).max(x_min);

    for y in y_min..top_end {
        for x in x_min..x_max {
            blend_stroke_pixel(
                dst, dst_w, x, y, rect, outer, inner, thickness, color, alpha,
            );
        }
    }
    for y in bottom_start..y_max {
        for x in x_min..x_max {
            blend_stroke_pixel(
                dst, dst_w, x, y, rect, outer, inner, thickness, color, alpha,
            );
        }
    }
    for y in top_end..bottom_start {
        for x in x_min..left_end {
            blend_stroke_pixel(
                dst, dst_w, x, y, rect, outer, inner, thickness, color, alpha,
            );
        }
        for x in right_start..x_max {
            blend_stroke_pixel(
                dst, dst_w, x, y, rect, outer, inner, thickness, color, alpha,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blend_stroke_pixel(
    dst: &mut [u8],
    dst_w: u32,
    x: i32,
    y: i32,
    rect: Rect,
    outer: f32,
    inner: f32,
    thickness: f32,
    color: [u8; 3],
    alpha: f32,
) {
    let lx = x as f32 + 0.5 - rect.x as f32;
    let ly = y as f32 + 0.5 - rect.y as f32;
    let d_outer = rounded_rect_sdf(lx, ly, rect.w as f32, rect.h as f32, outer);
    let coverage_outer = (0.5 - d_outer).clamp(0.0, 1.0);
    if coverage_outer <= 0.0 {
        return;
    }
    let d_inner = if inner > 0.0 {
        rounded_rect_sdf(lx, ly, rect.w as f32, rect.h as f32, inner) + thickness
    } else {
        1.0
    };
    let coverage_inner = (0.5 - d_inner).clamp(0.0, 1.0);
    let coverage = (coverage_outer - coverage_inner).max(0.0) * alpha;
    if coverage <= 0.0 {
        return;
    }
    let di = ((y as u32 * dst_w + x as u32) * 4) as usize;
    let inv = 1.0 - coverage;
    dst[di] = (dst[di] as f32 * inv + color[0] as f32 * coverage).round() as u8;
    dst[di + 1] = (dst[di + 1] as f32 * inv + color[1] as f32 * coverage).round() as u8;
    dst[di + 2] = (dst[di + 2] as f32 * inv + color[2] as f32 * coverage).round() as u8;
    dst[di + 3] = 255;
}

fn rounded_rect_sdf(lx: f32, ly: f32, w: f32, h: f32, radius: f32) -> f32 {
    let r = radius.min(w * 0.5).min(h * 0.5);
    let qx = (lx - w * 0.5).abs() - (w * 0.5 - r);
    let qy = (ly - h * 0.5).abs() - (h * 0.5 - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

fn draw_soft_shadow(
    dst: &mut [u8],
    width: u32,
    height: u32,
    rect: Rect,
    radius: f32,
    offset_y: i32,
    alpha: f32,
) {
    let spread = 14.0;
    let x0 = (rect.x as f32 - spread).floor().max(0.0) as i32;
    let y0 = (rect.y + offset_y - spread as i32).max(0);
    let x1 = (rect.x + rect.w as i32 + spread as i32 + 1).min(width as i32);
    let y1 = (rect.y + offset_y + rect.h as i32 + spread as i32 + 1).min(height as i32);
    for y in y0..y1 {
        for x in x0..x1 {
            let lx = x as f32 + 0.5 - rect.x as f32;
            let ly = y as f32 + 0.5 - (rect.y + offset_y) as f32;
            let d = rounded_rect_sdf(lx, ly, rect.w as f32, rect.h as f32, radius);
            if d > spread {
                continue;
            }
            let falloff = ((1.0 - d / spread).max(0.0)).powf(2.2) * alpha;
            if falloff <= 0.0 {
                continue;
            }
            let di = ((y as u32 * width + x as u32) * 4) as usize;
            let inv = 1.0 - falloff;
            dst[di] = (dst[di] as f32 * inv) as u8;
            dst[di + 1] = (dst[di + 1] as f32 * inv) as u8;
            dst[di + 2] = (dst[di + 2] as f32 * inv) as u8;
            dst[di + 3] = 255;
        }
    }
}

fn draw_boxes(dst: &mut [u8], width: u32, height: u32, boxes: &[OverlayBox]) {
    for b in boxes {
        let rect = Rect {
            x: (b.x.clamp(0.0, 1.0) * width as f32).round() as i32,
            y: (b.y.clamp(0.0, 1.0) * height as f32).round() as i32,
            w: ((b.w.clamp(0.0, 1.0) * width as f32).round() as u32).max(2),
            h: ((b.h.clamp(0.0, 1.0) * height as f32).round() as u32).max(2),
        };
        let thickness = (height as f32 / 300.0).clamp(2.0, 4.0);
        stroke_round_rect(dst, width, height, rect, 8.0, thickness, b.color, 0.96);
        // A small accent tab on the top-left corner makes the box feel intentional
        // even before labels are rendered.
        let tab_w = (height as f32 * 0.028).round().max(8.0) as u32;
        let tab = Rect {
            x: rect.x + 6,
            y: (rect.y - (tab_w as i32 / 2)).max(2),
            w: tab_w,
            h: (tab_w as f32 * 0.35).max(3.0) as u32,
        };
        fill_round_rect(dst, width, height, tab, 99.0, b.color, 0.95);
    }
}

fn fill_round_rect(
    dst: &mut [u8],
    width: u32,
    height: u32,
    rect: Rect,
    radius: f32,
    color: [u8; 3],
    alpha: f32,
) {
    let x0 = rect.x.max(0);
    let y0 = rect.y.max(0);
    let x1 = (rect.x + rect.w as i32).min(width as i32);
    let y1 = (rect.y + rect.h as i32).min(height as i32);
    for y in y0..y1 {
        for x in x0..x1 {
            let lx = x as f32 + 0.5 - rect.x as f32;
            let ly = y as f32 + 0.5 - rect.y as f32;
            let d = rounded_rect_sdf(lx, ly, rect.w as f32, rect.h as f32, radius);
            let coverage = (0.5 - d).clamp(0.0, 1.0) * alpha;
            if coverage <= 0.0 {
                continue;
            }
            let di = ((y as u32 * width + x as u32) * 4) as usize;
            let inv = 1.0 - coverage;
            dst[di] = (dst[di] as f32 * inv + color[0] as f32 * coverage) as u8;
            dst[di + 1] = (dst[di + 1] as f32 * inv + color[1] as f32 * coverage) as u8;
            dst[di + 2] = (dst[di + 2] as f32 * inv + color[2] as f32 * coverage) as u8;
            dst[di + 3] = 255;
        }
    }
}

/// Warm umber-to-clay backdrop with soft tidal arcs and a fine deterministic grain.
fn make_background(width: u32, height: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (width * height * 4) as usize];
    // Palette: #09251c deep green, #A55704 burnt orange, #F3D2AF peach, #F8EADC cream.
    let top = [4.0f32, 18.0, 13.0];
    let bottom = [108.0f32, 57.0, 4.0];
    let glow_color = [243.0f32, 210.0, 175.0];
    for y in 0..height {
        let v = y as f32 / (height - 1).max(1) as f32;
        let base_t = v.powf(1.25);
        for x in 0..width {
            let u = x as f32 / (width - 1).max(1) as f32;
            let mut c = [
                top[0] + (bottom[0] - top[0]) * base_t,
                top[1] + (bottom[1] - top[1]) * base_t,
                top[2] + (bottom[2] - top[2]) * base_t,
            ];
            let dx = (u - 0.16) * 1.78;
            let dy = v - 0.08;
            let glow = (-(dx * dx + dy * dy) * 3.2).exp() * 0.42;
            for i in 0..3 {
                c[i] += (glow_color[i] - c[i]) * glow;
            }
            let vignette = 1.0 - 0.34 * ((u - 0.5).powi(2) + (v - 0.58).powi(2)) - 0.10 * v;
            let grain = deterministic_grain(x, y) * 3.2;
            let idx = ((y * width + x) * 4) as usize;
            for i in 0..3 {
                buf[idx + i] = (c[i] * vignette + grain).clamp(0.0, 255.0) as u8;
            }
            buf[idx + 3] = 255;
        }
    }

    // Large, very soft tide arcs behind the stage card.
    let cx = width as f32 * 0.12;
    let cy = height as f32 * 0.98;
    let max_r = height as f32 * 1.18;
    let spacing = height as f32 * 0.105;
    let mut r = spacing;
    let mut ring = 0;
    while r < max_r {
        let strength =
            (1.0 - r / max_r).max(0.0) * (0.09 + if ring % 2 == 0 { 0.035 } else { 0.0 });
        let thickness = (height as f32 * 0.0035).max(1.5);
        let color = if ring % 2 == 0 {
            [248.0f32, 234.0, 220.0]
        } else {
            [243.0f32, 210.0, 175.0]
        };
        let outer = r + thickness * 0.5;
        let inner = (r - thickness * 0.5).max(0.0);
        let y0 = (cy - outer - 2.0).floor().max(0.0) as i32;
        let x0 = (cx - outer - 2.0).floor().max(0.0) as i32;
        let y1 = (cy + thickness + 2.0).min(height as f32) as i32;
        let x1 = (cx + outer + 2.0).ceil().min(width as f32) as i32;
        for y in y0..y1 {
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                let cov = (outer - d + 0.5).clamp(0.0, 1.0) * (d - inner + 0.5).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let a = strength * cov;
                let idx = ((y as u32 * width + x as u32) * 4) as usize;
                for i in 0..3 {
                    buf[idx + i] = (buf[idx + i] as f32 * (1.0 - a) + color[i] * a) as u8;
                }
            }
        }
        r += spacing;
        ring += 1;
    }

    buf
}

fn deterministic_grain(x: u32, y: u32) -> f32 {
    let mut v = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    v = (v ^ (v >> 13)).wrapping_mul(1_274_126_177);
    v ^= v >> 16;
    ((v & 0xffff) as f32 / 65535.0) - 0.5
}

/// BT.709 limited-range NV12 conversion. Output layout is the full Y plane
/// followed by interleaved U/V samples at half resolution.
pub fn rgba_to_nv12(rgba: &[u8], width: u32, height: u32, out: &mut Vec<u8>) {
    debug_assert_eq!(width % 2, 0);
    debug_assert_eq!(height % 2, 0);
    let y_len = (width * height) as usize;
    let uv_len = y_len / 2;
    out.clear();
    out.resize(y_len + uv_len, 0);
    let (y_plane, uv_plane) = out.split_at_mut(y_len);

    // Chroma is 2x2 subsampled, so bands must contain an even number of rows.
    // The dedicated 2-thread pool bounds CPU usage and avoids spawning threads.
    const BAND_ROWS: usize = 120;
    let band_y = BAND_ROWS * width as usize;
    let band_uv = (BAND_ROWS / 2) * width as usize;
    parallel_pool().install(|| {
        y_plane
            .par_chunks_mut(band_y)
            .zip(uv_plane.par_chunks_mut(band_uv))
            .enumerate()
            .for_each(|(band, (y_chunk, uv_chunk))| {
                convert_nv12_band(rgba, width, (band * BAND_ROWS) as u32, y_chunk, uv_chunk);
            });
    });
}

fn convert_nv12_band(
    rgba: &[u8],
    width: u32,
    y_start: u32,
    y_plane: &mut [u8],
    uv_plane: &mut [u8],
) {
    let rows = (y_plane.len() / width as usize) as u32;
    let stride = width as usize * 4;
    for local_y in 0..rows {
        let y = y_start + local_y;
        let row_start = y as usize * stride;
        let row = &rgba[row_start..row_start + stride];
        let y_row = &mut y_plane
            [local_y as usize * width as usize..(local_y as usize + 1) * width as usize];
        for (pixel, out) in row.chunks_exact(4).zip(y_row.iter_mut()) {
            let r = pixel[0] as i32;
            let g = pixel[1] as i32;
            let b = pixel[2] as i32;
            // BT.709 limited-range luma: 16 + 0.182586 R + 0.614231 G + 0.062007 B.
            // Valid RGB always lands inside 16..=235, so the shift needs no clamp.
            *out = (((16 << 16) + 11_966 * r + 40_254 * g + 4_064 * b) >> 16) as u8;
        }
    }

    for local_pair in 0..rows / 2 {
        let y = y_start + local_pair * 2;
        let row0_start = y as usize * stride;
        let row1_start = (y as usize + 1) * stride;
        let row0 = &rgba[row0_start..row0_start + stride];
        let row1 = &rgba[row1_start..row1_start + stride];
        let uv_row = &mut uv_plane
            [local_pair as usize * width as usize..(local_pair as usize + 1) * width as usize];
        for x in (0..width as usize).step_by(2) {
            let i0 = x * 4;
            let i1 = i0 + 4;
            let sum_r = row0[i0] as i32 + row0[i1] as i32 + row1[i0] as i32 + row1[i1] as i32;
            let sum_g = row0[i0 + 1] as i32
                + row0[i1 + 1] as i32
                + row1[i0 + 1] as i32
                + row1[i1 + 1] as i32;
            let sum_b = row0[i0 + 2] as i32
                + row0[i1 + 2] as i32
                + row1[i0 + 2] as i32
                + row1[i1 + 2] as i32;
            // Coefficients are scaled by 4 to avoid dividing the 2x2 sums first.
            let u = ((128 << 18) - 6_471 * sum_r - 22_148 * sum_g + 28_619 * sum_b) >> 18;
            let v = ((128 << 18) + 28_619 * sum_r - 26_131 * sum_g - 2_488 * sum_b) >> 18;
            uv_row[x] = u as u8;
            uv_row[x + 1] = v as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PipCorner;

    fn solid(width: u32, height: u32, rgba: [u8; 4]) -> RgbaFrame {
        let mut data = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            data.extend_from_slice(&rgba);
        }
        RgbaFrame::new(width, height, data)
    }

    #[test]
    fn nv12_black_and_white_map_to_limited_range() {
        let mut out = Vec::new();
        let black = [0u8, 0, 0, 255].repeat(4 * 4);
        rgba_to_nv12(&black, 4, 4, &mut out);
        assert_eq!(out[0], 16);
        assert_eq!(out[16], 128);
        assert_eq!(out[17], 128);

        let white = [255u8, 255, 255, 255].repeat(4 * 4);
        rgba_to_nv12(&white, 4, 4, &mut out);
        assert_eq!(out[0], 235);
        assert_eq!(out[16], 128);
        assert_eq!(out[17], 128);

        let red = [255u8, 0, 0, 255].repeat(4 * 4);
        rgba_to_nv12(&red, 4, 4, &mut out);
        assert!((out[0] as i32 - 63).abs() <= 1, "red luma {}", out[0]);
        assert!((out[16] as i32 - 102).abs() <= 2, "red cb {}", out[16]);
        assert!((out[17] as i32 - 240).abs() <= 2, "red cr {}", out[17]);
    }

    #[test]
    fn screen_only_contains_the_source_and_preserves_aspect() {
        let mut compositor = Compositor::new(320, 180).unwrap();
        let screen = solid(100, 100, [250, 240, 230, 255]);
        let out = compositor.composite(Some(&screen), None, false, PipCorner::BottomRight, &[]);
        // The square source is centered: stage center is cream, far left is backdrop.
        let px = |x: u32, y: u32| -> [u8; 3] {
            let i = ((y * 320 + x) * 4) as usize;
            [out[i], out[i + 1], out[i + 2]]
        };
        assert_eq!(px(160, 90), [250, 240, 230]);
        assert_ne!(px(2, 2), [250, 240, 230]);
        assert_eq!(out.len(), 320 * 180 * 4);
    }

    #[test]
    fn camera_pip_draws_in_requested_corner() {
        let mut compositor = Compositor::new(640, 360).unwrap();
        let screen = solid(640, 360, [20, 30, 40, 255]);
        let camera = solid(640, 360, [250, 60, 30, 255]);
        let out = compositor.composite(Some(&screen), Some(&camera), true, PipCorner::TopLeft, &[]);
        let px = |x: u32, y: u32| -> [u8; 3] {
            let i = ((y * 640 + x) * 4) as usize;
            [out[i], out[i + 1], out[i + 2]]
        };
        // Camera occupies roughly the top-left corner; the opposite corner is screen.
        assert_eq!(px(70, 70), [250, 60, 30]);
        assert_eq!(px(560, 300), [20, 30, 40]);
    }

    #[test]
    fn boxes_change_only_the_overlay_region() {
        let mut compositor = Compositor::new(320, 180).unwrap();
        let screen = solid(320, 180, [20, 20, 20, 255]);
        let before = compositor
            .composite(Some(&screen), None, false, PipCorner::BottomRight, &[])
            .to_vec();
        let boxes = [OverlayBox {
            x: 0.25,
            y: 0.25,
            w: 0.5,
            h: 0.5,
            color: [255, 200, 0],
        }];
        let after = compositor
            .composite(Some(&screen), None, false, PipCorner::BottomRight, &boxes)
            .to_vec();
        assert_ne!(before, after);
        let idx = ((90 * 320 + 160) * 4) as usize;
        assert_eq!(&before[idx..idx + 3], &[20, 20, 20]);
        assert_eq!(&after[idx..idx + 3], &[20, 20, 20]);
        // The top border of the box is coloured.
        assert_ne!(
            &before[(45 * 320 + 160) * 4..(45 * 320 + 160) * 4 + 3],
            &after[(45 * 320 + 160) * 4..(45 * 320 + 160) * 4 + 3]
        );
    }

    #[test]
    fn preview_is_a_jpeg_at_640x360() {
        let mut compositor = Compositor::new(640, 360).unwrap();
        let screen = solid(640, 360, [120, 80, 60, 255]);
        compositor.composite(Some(&screen), None, false, PipCorner::BottomRight, &[]);
        let jpeg = compositor.preview_jpeg(70).unwrap();
        assert_eq!(&jpeg[..2], &[0xff, 0xd8]);
        assert_eq!(&jpeg[jpeg.len() - 2..], &[0xff, 0xd9]);
        assert!(jpeg.len() > 1_000);
    }
}
