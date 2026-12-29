//! Shared 1:1 HiDPI linear-light anti-aliased RGBA canvas.
//!
//! Performs IEC 61966-2-1 sRGB ↔ linear conversion via cached lookup tables,
//! smoothstep signed-distance anti-aliasing, and unified distance-field
//! polyline rendering. Decoupled from domain-specific logic so both RTPC curve
//! previews and the M13.2 Visual Music FSM Node Graph share the same rasterizer.

use std::sync::LazyLock;

/// Default anti-aliasing edge width in physical pixels.
pub(crate) const DEFAULT_AA_WIDTH_PX: f64 = 1.25;

const LINEAR_LUT_LEN: usize = 4096;
const LINEAR_LUT_MAX_IDX: usize = LINEAR_LUT_LEN - 1;

static SRGB_TO_LINEAR_LUT: LazyLock<[f32; 256]> = LazyLock::new(|| {
    let mut table = [0.0_f32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let s = i as f32 / 255.0;
        *slot = if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        };
    }
    table
});

static LINEAR_TO_SRGB_LUT: LazyLock<[u8; LINEAR_LUT_LEN]> = LazyLock::new(|| {
    let mut table = [0_u8; LINEAR_LUT_LEN];
    for (i, slot) in table.iter_mut().enumerate() {
        let c = i as f32 / LINEAR_LUT_MAX_IDX as f32;
        let s = if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        *slot = (s * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    table
});

/// Converts an 8-bit sRGB channel to linear light per IEC 61966-2-1 using a cached LUT.
#[inline]
pub(crate) fn srgb_u8_to_linear(c: u8) -> f32 {
    SRGB_TO_LINEAR_LUT[usize::from(c)]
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

/// Converts a linear-light channel in `[0.0, 1.0]` to an 8-bit sRGB value using a cached LUT.
#[inline]
pub(crate) fn linear_to_srgb_u8(lin: f32) -> u8 {
    let idx = ((lin.clamp(0.0, 1.0) * LINEAR_LUT_MAX_IDX as f32).round() as usize)
        .min(LINEAR_LUT_MAX_IDX);
    LINEAR_TO_SRGB_LUT[idx]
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

/// Linear-light premultiplied RGBA framebuffer that encodes to straight 8-bit sRGB RGBA8888.
pub(crate) struct LinearCanvas {
    pixels: Vec<[f32; 4]>,
    width: u32,
    height: u32,
}

impl LinearCanvas {
    /// Creates an opaque canvas of `width` × `height` physical pixels filled with `bg_srgb`.
    pub(crate) fn new(width: u32, height: u32, bg_srgb: [u8; 3]) -> Self {
        let bg_lin = srgb_rgb_to_linear(bg_srgb);
        Self {
            pixels: vec![
                [bg_lin[0], bg_lin[1], bg_lin[2], 1.0];
                (width as usize) * (height as usize)
            ],
            width,
            height,
        }
    }

    /// Creates a fully transparent canvas of `width` × `height` physical pixels.
    pub(crate) fn new_transparent(width: u32, height: u32) -> Self {
        Self {
            pixels: vec![[0.0, 0.0, 0.0, 0.0]; (width as usize) * (height as usize)],
            width,
            height,
        }
    }

    /// Porter-Duff source-over blends `color_lin` (straight) at `alpha` into premultiplied storage.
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
        dst[3] = a + dst[3] * inv;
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
        if self.width == 0 || self.height == 0 || opacity <= 0.0 {
            return;
        }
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
        if self.width == 0 || self.height == 0 || opacity <= 0.0 {
            return;
        }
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
        if self.width == 0 || self.height == 0 || opacity <= 0.0 {
            return;
        }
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

    /// Draws a polyline using a tight bounding-box minimum-distance field and `opacity`.
    pub(crate) fn draw_aa_polyline_sdf_with_opacity(
        &mut self,
        polyline_px: &[(f64, f64)],
        half_thickness: f64,
        color_lin: [f32; 3],
        opacity: f32,
        scratch: &mut Vec<f32>,
    ) {
        if self.width == 0 || self.height == 0 || polyline_px.len() < 2 || opacity <= 0.0 {
            return;
        }
        let margin = half_thickness + DEFAULT_AA_WIDTH_PX * 0.5 + 1.0;
        let max_w = self.width.saturating_sub(1);
        let max_h = self.height.saturating_sub(1);

        let mut poly_min_x = f64::INFINITY;
        let mut poly_max_x = f64::NEG_INFINITY;
        let mut poly_min_y = f64::INFINITY;
        let mut poly_max_y = f64::NEG_INFINITY;
        for &(px, py) in polyline_px {
            poly_min_x = poly_min_x.min(px);
            poly_max_x = poly_max_x.max(px);
            poly_min_y = poly_min_y.min(py);
            poly_max_y = poly_max_y.max(py);
        }

        let bb_ix0 = (poly_min_x - margin).floor().max(0.0) as u32;
        let bb_ix1 = ((poly_max_x + margin).ceil().max(0.0) as u32).min(max_w);
        let bb_iy0 = (poly_min_y - margin).floor().max(0.0) as u32;
        let bb_iy1 = ((poly_max_y + margin).ceil().max(0.0) as u32).min(max_h);
        if bb_ix0 > bb_ix1 || bb_iy0 > bb_iy1 {
            return;
        }

        let local_w = (bb_ix1 - bb_ix0 + 1) as usize;
        let local_h = (bb_iy1 - bb_iy0 + 1) as usize;
        scratch.clear();
        scratch.resize(local_w * local_h, f32::INFINITY);

        for &[p0, p1] in polyline_px.array_windows::<2>() {
            let ix0 = (p0.0.min(p1.0) - margin).floor().max(0.0) as u32;
            let ix1 = ((p0.0.max(p1.0) + margin).ceil().max(0.0) as u32).min(max_w);
            let iy0 = (p0.1.min(p1.1) - margin).floor().max(0.0) as u32;
            let iy1 = ((p0.1.max(p1.1) + margin).ceil().max(0.0) as u32).min(max_h);
            let sx0 = ix0.max(bb_ix0);
            let sx1 = ix1.min(bb_ix1);
            let sy0 = iy0.max(bb_iy0);
            let sy1 = iy1.min(bb_iy1);
            if sx0 > sx1 || sy0 > sy1 {
                continue;
            }
            for iy in sy0..=sy1 {
                let py = iy as f64 + 0.5;
                let local_row = (iy - bb_iy0) as usize * local_w;
                for ix in sx0..=sx1 {
                    let px = ix as f64 + 0.5;
                    let dist = distance_point_to_segment(px, py, p0.0, p0.1, p1.0, p1.1) as f32;
                    let slot = &mut scratch[local_row + (ix - bb_ix0) as usize];
                    if dist < *slot {
                        *slot = dist;
                    }
                }
            }
        }

        let canvas_w = self.width as usize;
        for ly in 0..local_h {
            let local_row = ly * local_w;
            let canvas_row = (bb_iy0 as usize + ly) * canvas_w;
            for lx in 0..local_w {
                let d_min = scratch[local_row + lx];
                if d_min.is_finite() {
                    let cov = smoothstep_aa(f64::from(d_min), half_thickness, DEFAULT_AA_WIDTH_PX)
                        * opacity;
                    if cov > 0.0 {
                        self.blend_pixel(canvas_row + bb_ix0 as usize + lx, color_lin, cov);
                    }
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
        self.draw_aa_polyline_sdf_with_opacity(
            polyline_px,
            half_thickness,
            color_lin,
            1.0,
            scratch,
        );
    }

    /// Draws an anti-aliased filled triangle using signed edge distance.
    pub(crate) fn draw_aa_filled_triangle(
        &mut self,
        p0: (f64, f64),
        p1: (f64, f64),
        p2: (f64, f64),
        color_lin: [f32; 3],
        opacity: f32,
    ) {
        if self.width == 0 || self.height == 0 || opacity <= 0.0 {
            return;
        }
        let cross = (p1.0 - p0.0) * (p2.1 - p0.1) - (p1.1 - p0.1) * (p2.0 - p0.0);
        if cross.abs() <= 1e-9 {
            return;
        }
        let pad = DEFAULT_AA_WIDTH_PX * 0.5 + 1.0;
        let x0 = (p0.0.min(p1.0).min(p2.0) - pad).floor().max(0.0) as u32;
        let x1 = ((p0.0.max(p1.0).max(p2.0) + pad).ceil().max(0.0) as u32)
            .min(self.width.saturating_sub(1));
        let y0 = (p0.1.min(p1.1).min(p2.1) - pad).floor().max(0.0) as u32;
        let y1 = ((p0.1.max(p1.1).max(p2.1) + pad).ceil().max(0.0) as u32)
            .min(self.height.saturating_sub(1));
        let w = self.width as usize;

        for iy in y0..=y1 {
            let py = iy as f64 + 0.5;
            let row = iy as usize * w;
            for ix in x0..=x1 {
                let px = ix as f64 + 0.5;
                let d01 = distance_point_to_segment(px, py, p0.0, p0.1, p1.0, p1.1);
                let d12 = distance_point_to_segment(px, py, p1.0, p1.1, p2.0, p2.1);
                let d20 = distance_point_to_segment(px, py, p2.0, p2.1, p0.0, p0.1);
                let d = d01.min(d12).min(d20);
                let c0 = (p1.0 - p0.0) * (py - p0.1) - (p1.1 - p0.1) * (px - p0.0);
                let c1 = (p2.0 - p1.0) * (py - p1.1) - (p2.1 - p1.1) * (px - p1.0);
                let c2 = (p0.0 - p2.0) * (py - p2.1) - (p0.1 - p2.1) * (px - p2.0);
                let inside = if cross > 0.0 {
                    c0 >= 0.0 && c1 >= 0.0 && c2 >= 0.0
                } else {
                    c0 <= 0.0 && c1 <= 0.0 && c2 <= 0.0
                };
                let sd = if inside { -d } else { d };
                let cov = smoothstep_aa(sd, 0.0, DEFAULT_AA_WIDTH_PX) * opacity;
                if cov > 0.0 {
                    self.blend_pixel(row + ix as usize, color_lin, cov);
                }
            }
        }
    }

    /// Encodes the premultiplied linear-light canvas into straight 8-bit sRGB RGBA8888 bytes.
    /// Untouched transparent pixels (`alpha == 0`) are skipped with zero LUT lookups.
    pub(crate) fn into_rgba_bytes(self) -> Vec<u8> {
        let mut rgba = vec![0_u8; self.pixels.len() * 4];
        for (px, dst) in self.pixels.iter().zip(rgba.as_chunks_mut::<4>().0) {
            let a = px[3];
            if a <= 0.0 {
                continue;
            }
            if a >= 0.9999 {
                dst[0] = linear_to_srgb_u8(px[0]);
                dst[1] = linear_to_srgb_u8(px[1]);
                dst[2] = linear_to_srgb_u8(px[2]);
                dst[3] = 255;
            } else {
                let inv_a = 1.0 / a;
                dst[0] = linear_to_srgb_u8(px[0] * inv_a);
                dst[1] = linear_to_srgb_u8(px[1] * inv_a);
                dst[2] = linear_to_srgb_u8(px[2] * inv_a);
                dst[3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        rgba
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exact_srgb_u8_to_linear(c: u8) -> f32 {
        let s = f32::from(c) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }

    fn exact_linear_to_srgb_u8(lin: f32) -> u8 {
        let c = lin.clamp(0.0, 1.0);
        let s = if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round().clamp(0.0, 255.0) as u8
    }

    #[test]
    fn srgb_linear_lut_round_trip_within_one_lsb() {
        for c in 0..=255_u8 {
            let lin = srgb_u8_to_linear(c);
            let expected_lin = exact_srgb_u8_to_linear(c);
            assert!(
                (lin - expected_lin).abs() < 1e-6,
                "srgb_u8_to_linear({c}) mismatch: {lin} vs {expected_lin}"
            );
            let back = linear_to_srgb_u8(lin);
            assert!(
                c.abs_diff(back) <= 1,
                "sRGB round-trip({c}) drifted to {back}"
            );
        }
        for i in 0..=1000 {
            let lin = i as f32 / 1000.0;
            let lut = linear_to_srgb_u8(lin);
            let exact = exact_linear_to_srgb_u8(lin);
            assert!(
                lut.abs_diff(exact) <= 1,
                "linear_to_srgb_u8({lin}) mismatch: {lut} vs {exact}"
            );
        }
    }

    #[test]
    fn transparent_canvas_skips_untouched_pixels_and_blends_cleanly() {
        let mut canvas = LinearCanvas::new_transparent(32, 32);
        let color = srgb_rgb_to_linear([255, 106, 26]);
        canvas.draw_aa_disc(16.0, 16.0, 4.0, color, 0.8);
        let rgba = canvas.into_rgba_bytes();

        // Corner pixel untouched -> [0, 0, 0, 0].
        assert_eq!(&rgba[0..4], &[0, 0, 0, 0]);
        // Center pixel drawn -> bright orange with non-zero alpha.
        let center = (16 * 32 + 16) * 4;
        assert!(rgba[center] > 200);
        assert!(rgba[center + 3] > 180 && rgba[center + 3] < 230);
    }

    #[test]
    fn filled_triangle_is_orientation_independent_and_horizontally_symmetric() {
        let bg = [14, 14, 13];
        let color = srgb_rgb_to_linear([255, 106, 26]);
        let tip = (30.0, 20.0);
        let upper = (18.0, 14.0);
        let lower = (18.0, 26.0);

        let mut cw = LinearCanvas::new(40, 40, bg);
        cw.draw_aa_filled_triangle(tip, lower, upper, color, 1.0);
        let cw_bytes = cw.into_rgba_bytes();

        let mut ccw = LinearCanvas::new(40, 40, bg);
        ccw.draw_aa_filled_triangle(tip, upper, lower, color, 1.0);
        let ccw_bytes = ccw.into_rgba_bytes();

        assert_eq!(cw_bytes, ccw_bytes, "CW and CCW winding must match exactly");

        let mut weighted_y = 0.0_f64;
        let mut weight_sum = 0.0_f64;
        let mut above_sum = 0.0_f64;
        let mut below_sum = 0.0_f64;
        for y in 0..40usize {
            let py = y as f64 + 0.5;
            for x in 0..40usize {
                let idx = (y * 40 + x) * 4;
                let w = f64::from(cw_bytes[idx].saturating_sub(bg[0]));
                if w > 0.0 {
                    weighted_y += py * w;
                    weight_sum += w;
                    if py < 20.0 {
                        above_sum += w;
                    } else if py > 20.0 {
                        below_sum += w;
                    }
                }
            }
        }
        assert!(weight_sum > 0.0);
        let centroid_y = weighted_y / weight_sum;
        assert!(
            (centroid_y - 20.0).abs() <= 0.5,
            "triangle vertical centroid off-center: {centroid_y}"
        );
        assert!(
            (above_sum - below_sum).abs() <= 1e-6,
            "triangle coverage asymmetric: above={above_sum}, below={below_sum}"
        );
    }
}
