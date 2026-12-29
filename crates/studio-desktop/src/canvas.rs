//! Shared 1:1 HiDPI linear-light anti-aliased RGBA canvas.
//!
//! Performs IEC 61966-2-1 sRGB ↔ linear conversion, smoothstep signed-distance
//! anti-aliasing, and unified distance-field polyline rendering. Decoupled from
//! domain-specific logic so both RTPC curve previews and the M13.2 Visual Music
//! FSM Node Graph share the same rasterizer.

/// Default anti-aliasing edge width in physical pixels.
pub(crate) const DEFAULT_AA_WIDTH_PX: f64 = 1.25;

/// Converts an 8-bit sRGB channel to linear light per IEC 61966-2-1.
#[inline]
pub(crate) fn srgb_u8_to_linear(c: u8) -> f32 {
    let s = f32::from(c) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Converts an 8-bit sRGB `[R, G, B]` triple to linear-light `[R, G, B]`.
#[inline]
pub(crate) fn srgb_rgb_to_linear(rgb: [u8; 3]) -> [f32; 3] {
    [
        srgb_u8_to_linear(rgb[0]),
        srgb_u8_to_linear(rgb[1]),
        srgb_u8_to_linear(rgb[2]),
    ]
}

/// Converts a linear-light channel in `[0.0, 1.0]` to an 8-bit sRGB value.
#[inline]
pub(crate) fn linear_to_srgb_u8(lin: f32) -> u8 {
    let c = lin.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Smoothstep signed-distance coverage in `[0.0, 1.0]` for a primitive of `radius`.
#[inline]
pub(crate) fn smoothstep_aa(dist: f64, radius: f64, aa_width: f64) -> f32 {
    let t = ((radius + aa_width * 0.5 - dist) / aa_width).clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t)) as f32
}

/// Computes the Euclidean distance from `(px, py)` to segment `(x0, y0)..(x1, y1)`.
pub(crate) fn distance_point_to_segment(
    px: f64,
    py: f64,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
) -> f64 {
    let vx = x1 - x0;
    let vy = y1 - y0;
    let len_sq = vx * vx + vy * vy;
    if len_sq <= 1e-12 {
        return (px - x0).hypot(py - y0);
    }
    let t = (((px - x0) * vx + (py - y0) * vy) / len_sq).clamp(0.0, 1.0);
    let proj_x = x0 + t * vx;
    let proj_y = y0 + t * vy;
    (px - proj_x).hypot(py - proj_y)
}

/// Linear-light RGB framebuffer that encodes to 8-bit sRGB RGBA8888 on output.
pub(crate) struct LinearCanvas {
    pixels: Vec<[f32; 3]>,
    width: u32,
    height: u32,
}

impl LinearCanvas {
    /// Creates a canvas of `width` × `height` physical pixels filled with `bg_srgb`.
    pub(crate) fn new(width: u32, height: u32, bg_srgb: [u8; 3]) -> Self {
        let bg_lin = srgb_rgb_to_linear(bg_srgb);
        Self {
            pixels: vec![bg_lin; (width as usize) * (height as usize)],
            width,
            height,
        }
    }

    /// Alpha-blends `color_lin` over `pixels[pixel_idx]` in linear light.
    #[inline]
    pub(crate) fn blend_pixel(&mut self, pixel_idx: usize, color_lin: [f32; 3], alpha: f32) {
        let a = alpha.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let inv = 1.0 - a;
        let dst = &mut self.pixels[pixel_idx];
        dst[0] = dst[0] * inv + color_lin[0] * a;
        dst[1] = dst[1] * inv + color_lin[1] * a;
        dst[2] = dst[2] * inv + color_lin[2] * a;
    }

    /// Draws an anti-aliased filled disc centered at `(cx, cy)` in physical pixels.
    pub(crate) fn draw_aa_disc(
        &mut self,
        cx: f64,
        cy: f64,
        radius: f64,
        color_lin: [f32; 3],
        opacity: f32,
    ) {
        let pad = radius + DEFAULT_AA_WIDTH_PX * 0.5 + 1.0;
        let x0 = (cx - pad).floor().max(0.0) as u32;
        let x1 = ((cx + pad).ceil().max(0.0) as u32).min(self.width.saturating_sub(1));
        let y0 = (cy - pad).floor().max(0.0) as u32;
        let y1 = ((cy + pad).ceil().max(0.0) as u32).min(self.height.saturating_sub(1));
        let w = self.width as usize;
        for iy in y0..=y1 {
            let dy = (iy as f64 + 0.5) - cy;
            let row = iy as usize * w;
            for ix in x0..=x1 {
                let dx = (ix as f64 + 0.5) - cx;
                let dist = dx.hypot(dy);
                let cov = smoothstep_aa(dist, radius, DEFAULT_AA_WIDTH_PX) * opacity;
                if cov > 0.0 {
                    self.blend_pixel(row + ix as usize, color_lin, cov);
                }
            }
        }
    }

    /// Draws an anti-aliased horizontal line segment from `x_start` to `x_end`.
    pub(crate) fn draw_aa_hline(
        &mut self,
        x_start: f64,
        x_end: f64,
        y_center: f64,
        half_thickness: f64,
        color_lin: [f32; 3],
        opacity: f32,
    ) {
        let x0 = x_start.floor().max(0.0) as u32;
        let x1 = (x_end.ceil().max(0.0) as u32).min(self.width.saturating_sub(1));
        let pad_y = half_thickness + DEFAULT_AA_WIDTH_PX * 0.5 + 1.0;
        let y0 = (y_center - pad_y).floor().max(0.0) as u32;
        let y1 = ((y_center + pad_y).ceil().max(0.0) as u32).min(self.height.saturating_sub(1));
        let w = self.width as usize;
        for iy in y0..=y1 {
            let dy = ((iy as f64 + 0.5) - y_center).abs();
            let cov_y = smoothstep_aa(dy, half_thickness, DEFAULT_AA_WIDTH_PX);
            if cov_y <= 0.0 {
                continue;
            }
            let row = iy as usize * w;
            for ix in x0..=x1 {
                let px = ix as f64 + 0.5;
                let cov_x = (px - (x_start - 0.5))
                    .min((x_end + 0.5) - px)
                    .clamp(0.0, 1.0) as f32;
                let cov = cov_x * cov_y * opacity;
                if cov > 0.0 {
                    self.blend_pixel(row + ix as usize, color_lin, cov);
                }
            }
        }
    }

    /// Draws an anti-aliased vertical line segment from `y_start` to `y_end`.
    pub(crate) fn draw_aa_vline(
        &mut self,
        x_center: f64,
        y_start: f64,
        y_end: f64,
        half_thickness: f64,
        color_lin: [f32; 3],
        opacity: f32,
    ) {
        let pad_x = half_thickness + DEFAULT_AA_WIDTH_PX * 0.5 + 1.0;
        let x0 = (x_center - pad_x).floor().max(0.0) as u32;
        let x1 = ((x_center + pad_x).ceil().max(0.0) as u32).min(self.width.saturating_sub(1));
        let y0 = y_start.floor().max(0.0) as u32;
        let y1 = (y_end.ceil().max(0.0) as u32).min(self.height.saturating_sub(1));
        let w = self.width as usize;
        for iy in y0..=y1 {
            let py = iy as f64 + 0.5;
            let cov_y = (py - (y_start - 0.5))
                .min((y_end + 0.5) - py)
                .clamp(0.0, 1.0) as f32;
            if cov_y <= 0.0 {
                continue;
            }
            let row = iy as usize * w;
            for ix in x0..=x1 {
                let dx = ((ix as f64 + 0.5) - x_center).abs();
                let cov_x = smoothstep_aa(dx, half_thickness, DEFAULT_AA_WIDTH_PX);
                let cov = cov_x * cov_y * opacity;
                if cov > 0.0 {
                    self.blend_pixel(row + ix as usize, color_lin, cov);
                }
            }
        }
    }

    /// Draws a polyline using a single-pass minimum-distance field to eliminate joint artifacts.
    pub(crate) fn draw_aa_polyline_sdf(
        &mut self,
        polyline_px: &[(f64, f64)],
        half_thickness: f64,
        color_lin: [f32; 3],
        scratch: &mut Vec<f32>,
    ) {
        let pixel_count = (self.width as usize) * (self.height as usize);
        scratch.clear();
        scratch.resize(pixel_count, f32::INFINITY);

        let margin = half_thickness + DEFAULT_AA_WIDTH_PX * 0.5 + 1.0;
        let w = self.width as usize;
        for &[p0, p1] in polyline_px.array_windows::<2>() {
            let min_x = p0.0.min(p1.0) - margin;
            let max_x = p0.0.max(p1.0) + margin;
            let min_y = p0.1.min(p1.1) - margin;
            let max_y = p0.1.max(p1.1) + margin;
            let ix0 = min_x.floor().max(0.0) as u32;
            let ix1 = (max_x.ceil().max(0.0) as u32).min(self.width.saturating_sub(1));
            let iy0 = min_y.floor().max(0.0) as u32;
            let iy1 = (max_y.ceil().max(0.0) as u32).min(self.height.saturating_sub(1));
            for iy in iy0..=iy1 {
                let py = iy as f64 + 0.5;
                let row = iy as usize * w;
                for ix in ix0..=ix1 {
                    let px = ix as f64 + 0.5;
                    let dist = distance_point_to_segment(px, py, p0.0, p0.1, p1.0, p1.1) as f32;
                    let slot = &mut scratch[row + ix as usize];
                    if dist < *slot {
                        *slot = dist;
                    }
                }
            }
        }
        for (pixel_idx, &d_min) in scratch.iter().enumerate() {
            if d_min.is_finite() {
                let cov = smoothstep_aa(f64::from(d_min), half_thickness, DEFAULT_AA_WIDTH_PX);
                if cov > 0.0 {
                    self.blend_pixel(pixel_idx, color_lin, cov);
                }
            }
        }
    }

    /// Encodes the linear-light canvas into an 8-bit sRGB RGBA8888 byte buffer.
    pub(crate) fn into_rgba_bytes(self) -> Vec<u8> {
        let mut rgba = Vec::with_capacity(self.pixels.len() * 4);
        for px in self.pixels {
            rgba.extend_from_slice(&[
                linear_to_srgb_u8(px[0]),
                linear_to_srgb_u8(px[1]),
                linear_to_srgb_u8(px[2]),
                255,
            ]);
        }
        rgba
    }
}
