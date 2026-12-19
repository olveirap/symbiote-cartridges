use std::io::Cursor;

use sha2::{Digest, Sha256};
use symcart_abi::{AtlasDescriptor, CartridgeError, Species};

/// Decoded 8-bit-per-channel RGBA pixel buffer for an atlas, overlay, icon, or backdrop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaSpriteBuffer {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Computes lowercase hex SHA-256 digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Decodes a PNG byte buffer (RGBA, RGB, Indexed palette, or Grayscale) into RGBA8 pixels.
pub fn decode_png_rgba8(bytes: &[u8], path: &str) -> Result<RgbaSpriteBuffer, CartridgeError> {
    let limits = png::Limits {
        bytes: 16 * 1024 * 1024,
    };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|e| {
        CartridgeError::InvalidArchive(format!("Invalid PNG header for '{path}': {e}"))
    })?;
    let buf_len = reader.output_buffer_size().ok_or_else(|| {
        CartridgeError::InvalidArchive(format!("PNG output buffer size overflow for '{path}'"))
    })?;
    let mut raw = vec![0_u8; buf_len];
    let info = reader.next_frame(&mut raw).map_err(|e| {
        CartridgeError::InvalidArchive(format!("Corrupt PNG image data for '{path}': {e}"))
    })?;
    let slice = &raw[..info.buffer_size()];
    let pixel_count = (info.width as usize)
        .checked_mul(info.height as usize)
        .ok_or_else(|| {
            CartridgeError::InvalidArchive(format!("PNG dimension overflow for '{path}'"))
        })?;
    let rgba = match info.color_type {
        png::ColorType::Rgba => slice.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for chunk in slice.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for chunk in slice.chunks_exact(2) {
                out.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for &g in slice {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::Indexed => {
            return Err(CartridgeError::InvalidArchive(format!(
                "PNG '{path}' remained indexed after EXPAND transform"
            )));
        }
    };
    Ok(RgbaSpriteBuffer {
        width: info.width,
        height: info.height,
        rgba,
    })
}

/// Encodes an RGBA8 buffer as a deterministic PNG byte stream.
pub fn encode_png_rgba8(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, CartridgeError> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| CartridgeError::InvalidArchive("PNG buffer overflow".to_string()))?;
    if rgba.len() != expected {
        return Err(CartridgeError::InvalidArchive(format!(
            "RGBA length {} does not match {width}x{height}x4 ({expected})",
            rgba.len()
        )));
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder
            .write_header()
            .map_err(|e| CartridgeError::IoError(e.to_string()))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| CartridgeError::IoError(e.to_string()))?;
    }
    Ok(out)
}

/// Decodes a sprite sheet PNG and enforces exact `cell_size_px` divisibility, grid columns/rows,
/// and frame bounds covering `static_focus_frame` + all `AnimationClipMap` spans.
pub fn validate_atlas_png_bytes(
    bytes: &[u8],
    atlas: &AtlasDescriptor,
    path: &str,
) -> Result<RgbaSpriteBuffer, CartridgeError> {
    let decoded = decode_png_rgba8(bytes, path)?;
    let (cw, ch) = (atlas.cell_size_px.0 as u32, atlas.cell_size_px.1 as u32);
    if cw == 0 || ch == 0 {
        return Err(CartridgeError::InvalidAtlasDimensions {
            path: path.to_string(),
            width: decoded.width,
            height: decoded.height,
            cell_size_px: atlas.cell_size_px,
            reason: "cell_size_px dimensions must be positive".to_string(),
        });
    }
    if decoded.width == 0
        || decoded.height == 0
        || decoded.width > u16::MAX as u32
        || decoded.height > u16::MAX as u32
        || decoded.width % cw != 0
        || decoded.height % ch != 0
    {
        return Err(CartridgeError::InvalidAtlasDimensions {
            path: path.to_string(),
            width: decoded.width,
            height: decoded.height,
            cell_size_px: atlas.cell_size_px,
            reason: format!(
                "PNG {}x{} is not an exact positive multiple of cell_size_px {}x{}",
                decoded.width, decoded.height, cw, ch
            ),
        });
    }

    let actual_cols = decoded.width / cw;
    let actual_rows = decoded.height / ch;
    let actual_cells = actual_cols.saturating_mul(actual_rows);
    let max_frame = atlas.max_referenced_frame() as u32;

    if actual_cols != (atlas.grid_columns as u32) || actual_rows < (atlas.grid_rows as u32) {
        return Err(CartridgeError::InvalidAtlasDimensions {
            path: path.to_string(),
            width: decoded.width,
            height: decoded.height,
            cell_size_px: atlas.cell_size_px,
            reason: format!(
                "PNG grid {actual_cols}x{actual_rows} incompatible with declared {}x{}",
                atlas.grid_columns, atlas.grid_rows
            ),
        });
    }
    if actual_cells <= max_frame {
        return Err(CartridgeError::InvalidAtlasDimensions {
            path: path.to_string(),
            width: decoded.width,
            height: decoded.height,
            cell_size_px: atlas.cell_size_px,
            reason: format!(
                "PNG grid has {actual_cells} cells, insufficient for max frame index {max_frame}"
            ),
        });
    }

    Ok(decoded)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CellPhase {
    StaticFocus,
    Idle(u16),
    Strain(u16),
    Dormant(u16),
    BoundaryPayoff(u16),
    Unused,
}

/// Deterministic placeholder sprite sheet, overlay, icon, backdrop, and WGSL generator (`mod-05`).
pub struct ProceduralAtlasGenerator;

impl ProceduralAtlasGenerator {
    /// Generates a deterministic RGBA8 sprite sheet matching `species.atlas_descriptor` grid geometry
    /// with distinct visual cues per animation phase (`static_focus_frame`, `idle_loop`, `strain_loop`,
    /// `dormant_loop`, `boundary_payoff`).
    pub fn generate_species_atlas(
        species_id: &str,
        species: &Species,
        domain_rgba: [f32; 4],
    ) -> RgbaSpriteBuffer {
        let atlas = &species.atlas_descriptor;
        let cw = (atlas.cell_size_px.0.max(1)) as u32;
        let ch = (atlas.cell_size_px.1.max(1)) as u32;
        let cols = (atlas.grid_columns.max(1)) as u32;
        let rows = (atlas.grid_rows.max(1)) as u32;
        let width = cw * cols;
        let height = ch * rows;
        let mut buf = vec![0_u8; (width * height * 4) as usize];

        let base_color = rgba_f32_to_u8(domain_rgba);
        let seed = fnv1a_32(species_id.as_bytes());
        let total_cells = (cols * rows) as u16;

        for frame_idx in 0..total_cells {
            let col = (frame_idx as u32) % cols;
            let row = (frame_idx as u32) / cols;
            let ox = col * cw;
            let oy = row * ch;
            let phase = classify_frame(atlas, frame_idx);

            draw_species_cell(
                &mut buf,
                width,
                ox,
                oy,
                cw,
                ch,
                species.tier,
                base_color,
                seed,
                phase,
                atlas.anchor_pivot_px,
            );
        }

        RgbaSpriteBuffer {
            width,
            height,
            rgba: buf,
        }
    }

    /// Generates a transparent-background modular equipment/aura overlay sheet matching `(width, height)`.
    pub fn generate_overlay_atlas(
        tier_idx: usize,
        width: u32,
        height: u32,
        cell_size: (u16, u16),
    ) -> RgbaSpriteBuffer {
        let cw = (cell_size.0.max(1)) as u32;
        let ch = (cell_size.1.max(1)) as u32;
        let cols = (width / cw).max(1);
        let rows = (height / ch).max(1);
        let mut buf = vec![0_u8; (width * height * 4) as usize];

        let accent = match tier_idx {
            0 => [165, 118, 82, 220],  // Rusted bronze
            1 => [145, 205, 240, 230], // Mythril steel
            _ => [250, 215, 95, 245],  // Sovereign relic gold
        };

        for r in 0..rows {
            for c in 0..cols {
                let ox = c * cw;
                let oy = r * ch;
                let cx = ox + cw / 2;
                let cy = oy + ch / 2;
                let ring_r = (cw.min(ch) as i32 / 2) - 3;
                let inner_r = ring_r - 2 - (tier_idx.min(2) as i32);
                for py in 0..ch {
                    for px in 0..cw {
                        let gx = ox + px;
                        let gy = oy + py;
                        let dx = gx as i32 - cx as i32;
                        let dy = gy as i32 - cy as i32;
                        let dist_sq = dx * dx + dy * dy;
                        if dist_sq <= ring_r * ring_r && dist_sq >= inner_r * inner_r {
                            // Dotted crown/aura arc at top and sides
                            if dy <= 2 || tier_idx >= 2 {
                                put_pixel(&mut buf, width, gx, gy, accent);
                            }
                        }
                    }
                }
            }
        }

        RgbaSpriteBuffer {
            width,
            height,
            rgba: buf,
        }
    }

    /// Generates a crisp `size_px x size_px` icon badge for postures, domains, strain, or crests.
    pub fn generate_icon_png(slug: &str, rgba: [f32; 4], size_px: u16) -> RgbaSpriteBuffer {
        let s = (size_px.max(16)) as u32;
        let mut buf = vec![0_u8; (s * s * 4) as usize];
        let base = rgba_f32_to_u8(rgba);
        let border = brighten(base, 45);
        let fill = [base[0], base[1], base[2], 190];
        let hash = fnv1a_32(slug.as_bytes());
        let shape_kind = hash % 3;
        let half = (s as i32) / 2;
        let rad = half - 2;

        for y in 0..s {
            for x in 0..s {
                let dx = (x as i32 - half).abs();
                let dy = (y as i32 - half).abs();
                let dist = match shape_kind {
                    0 => dx + dy,                                            // Diamond
                    1 => dx.max(dy), // Rounded square shield
                    _ => ((dx * dx + dy * dy) as f32).sqrt().round() as i32, // Medallion
                };
                if dist == rad {
                    put_pixel(&mut buf, s, x, y, border);
                } else if dist < rad {
                    let stripe = ((x ^ y ^ hash) & 3) == 0;
                    let col = if stripe { brighten(fill, 24) } else { fill };
                    put_pixel(&mut buf, s, x, y, col);
                }
            }
        }

        RgbaSpriteBuffer {
            width: s,
            height: s,
            rgba: buf,
        }
    }

    /// Generates a deterministic 128x96 atmospheric backdrop (`campfire`, `empty_cradle`, `sanctuary`).
    pub fn generate_backdrop_png(name: &str) -> RgbaSpriteBuffer {
        let (w, h) = (128_u32, 96_u32);
        let mut buf = vec![0_u8; (w * h * 4) as usize];
        let lower = name.to_ascii_lowercase();
        let (top_col, bot_col, accent) = if lower.contains("cradle") {
            (
                [18_u8, 24, 34, 255],
                [28, 38, 52, 255],
                [120, 175, 225, 255],
            )
        } else if lower.contains("sanctuary") {
            (
                [20_u8, 36, 44, 255],
                [34, 62, 68, 255],
                [240, 225, 145, 255],
            )
        } else {
            ([22_u8, 18, 30, 255], [46, 28, 26, 255], [245, 145, 55, 255])
        };

        for y in 0..h {
            let t = y as f32 / (h - 1) as f32;
            let row_col = [
                lerp_u8(top_col[0], bot_col[0], t),
                lerp_u8(top_col[1], bot_col[1], t),
                lerp_u8(top_col[2], bot_col[2], t),
                255,
            ];
            for x in 0..w {
                put_pixel(&mut buf, w, x, y, row_col);
            }
        }

        // Ground horizon line and central pedestal/campfire arc
        let horizon_y = (h * 3) / 4;
        for x in 8..(w - 8) {
            put_pixel(&mut buf, w, x, horizon_y, accent);
        }
        let cx = w / 2;
        for dy in 0..10_u32 {
            let span = 18 - dy;
            for dx in 0..=span {
                put_pixel(&mut buf, w, cx + dx, horizon_y - dy, accent);
                put_pixel(&mut buf, w, cx - dx, horizon_y - dy, accent);
            }
        }

        RgbaSpriteBuffer {
            width: w,
            height: h,
            rgba: buf,
        }
    }

    /// Generates a deterministic WGSL shader stub matching the cartridge's declared shader path.
    pub fn generate_wgsl_stub(shader_path: &str) -> String {
        let lower = shader_path.to_ascii_lowercase();
        let effect_comment = if lower.contains("glitch") || lower.contains("corrupt") {
            "Hardware rollback / Dark corruption scanline distortion"
        } else if lower.contains("ceremony") || lower.contains("crest") || lower.contains("oath") {
            "Crest / Job Mastery ascension pillar radiance"
        } else if lower.contains("dna") || lower.contains("unity") || lower.contains("fellowship") {
            "Party / DNA Jogress synthesis resonance"
        } else {
            "Digital Symbiote manifestation post-process shader"
        };
        format!(
            "// Auto-scaffolded WGSL Shader ({shader_path})\n// Purpose: {effect_comment}\n\nstruct SymbioteUniforms {{\n    time_secs: f32,\n    glitch_intensity: f32,\n    fatigue_desaturation: f32,\n    _pad: f32,\n    domain_tint: vec4<f32>,\n}};\n\n@group(0) @binding(0)\nvar<uniform> u: SymbioteUniforms;\n\n@fragment\nfn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {{\n    let scan = sin(uv.y * 120.0 + u.time_secs * 18.0) * 0.5 + 0.5;\n    let glitch_shift = scan * u.glitch_intensity * 0.15;\n    let base = u.domain_tint;\n    let luma = dot(base.rgb, vec3<f32>(0.299, 0.587, 0.114));\n    let desat = mix(base.rgb, vec3<f32>(luma), clamp(u.fatigue_desaturation, 0.0, 1.0));\n    return vec4<f32>(desat + vec3<f32>(glitch_shift), base.a);\n}}\n"
        )
    }
}

fn classify_frame(atlas: &AtlasDescriptor, frame_idx: u16) -> CellPhase {
    if frame_idx == atlas.static_focus_frame {
        return CellPhase::StaticFocus;
    }
    if atlas.clips.idle_loop.contains(frame_idx) {
        return CellPhase::Idle(frame_idx - atlas.clips.idle_loop.start_frame);
    }
    if atlas.clips.strain_loop.contains(frame_idx) {
        return CellPhase::Strain(frame_idx - atlas.clips.strain_loop.start_frame);
    }
    if atlas.clips.dormant_loop.contains(frame_idx) {
        return CellPhase::Dormant(frame_idx - atlas.clips.dormant_loop.start_frame);
    }
    if atlas.clips.boundary_payoff.contains(frame_idx) {
        return CellPhase::BoundaryPayoff(frame_idx - atlas.clips.boundary_payoff.start_frame);
    }
    CellPhase::Unused
}

#[allow(clippy::too_many_arguments)]
fn draw_species_cell(
    buf: &mut [u8],
    sheet_w: u32,
    ox: u32,
    oy: u32,
    cw: u32,
    ch: u32,
    tier: u8,
    base_color: [u8; 4],
    seed: u32,
    phase: CellPhase,
    anchor_pivot_px: (u16, u16),
) {
    if phase == CellPhase::Unused {
        // Subtle 1px corner markers for unused sheet slots
        let faint = [base_color[0], base_color[1], base_color[2], 40];
        put_pixel(buf, sheet_w, ox, oy, faint);
        put_pixel(buf, sheet_w, ox + cw - 1, oy + ch - 1, faint);
        return;
    }

    let (bob_x, bob_y, tint, eye_mode) = match phase {
        CellPhase::StaticFocus => (0_i32, 0_i32, base_color, 0_u8),
        CellPhase::Idle(step) => {
            let dy = match step % 4 {
                1 => -1,
                3 => 1,
                _ => 0,
            };
            (
                0,
                dy,
                brighten(base_color, 12),
                if step % 6 == 5 { 1 } else { 0 },
            )
        }
        CellPhase::Strain(step) => {
            let dx = if step % 2 == 0 { -1 } else { 1 };
            let strained = [
                base_color[0].saturating_add(45),
                (base_color[1] as f32 * 0.72) as u8,
                (base_color[2] as f32 * 0.68) as u8,
                255,
            ];
            (dx, 0, strained, 2)
        }
        CellPhase::Dormant(step) => {
            let dimmed = [
                (base_color[0] as f32 * 0.55) as u8,
                (base_color[1] as f32 * 0.55) as u8,
                (base_color[2] as f32 * 0.70) as u8,
                245,
            ];
            (0, if step % 2 == 0 { 1 } else { 2 }, dimmed, 3)
        }
        CellPhase::BoundaryPayoff(step) => {
            let dy = if step % 2 == 0 { -2 } else { 0 };
            (0, dy, brighten(base_color, 40), 4)
        }
        CellPhase::Unused => unreachable!(),
    };

    let cx = (ox as i32) + (cw as i32) / 2 + bob_x;
    let cy = (oy as i32) + (ch as i32) / 2 + bob_y;
    let radius = ((cw.min(ch) as i32) / 3).max(6);
    let outline = brighten(tint, 55);
    let fill = [tint[0], tint[1], tint[2], 215];

    // Cell phase corner indicator
    if cw >= 4 && ch >= 4 {
        let phase_badge_col = match phase {
            CellPhase::StaticFocus => [90, 175, 255, 255],
            CellPhase::Idle(_) => [110, 225, 165, 220],
            CellPhase::Strain(_) => [245, 125, 65, 255],
            CellPhase::Dormant(_) => [145, 160, 220, 220],
            CellPhase::BoundaryPayoff(_) => [255, 225, 95, 255],
            CellPhase::Unused => [0, 0, 0, 0],
        };
        for k in 0..3.min(cw - 1) {
            put_pixel(buf, sheet_w, ox + 1 + k, oy + 1, phase_badge_col);
        }
    }

    // Tier-shaped silhouette
    for py in 1..ch.saturating_sub(1) {
        for px in 1..cw.saturating_sub(1) {
            let gx = (ox + px) as i32;
            let gy = (oy + py) as i32;
            let dx = gx - cx;
            let dy = gy - cy;
            let inside = match tier {
                0 => (dx * dx * 4) + (dy * dy * 3) <= (radius * radius * 3), // Egg
                1 => (dx * dx) + (dy * dy) <= (radius - 1) * (radius - 1),   // Hatchling
                2 => dx.abs() + dy.abs() <= radius,                          // Rookie Diamond
                3 => {
                    // Triangle champion
                    let h_span = ((dy + radius) * 2) / 3 + 1;
                    dy >= -radius && dy <= radius / 2 + 2 && dx.abs() <= h_span
                }
                4 => dx.abs().max(dy.abs()) < radius, // Ultimate Box/Shield
                5 => {
                    (dx * dx + dy * dy <= radius * radius)
                        && (dx.abs() < radius || dy.abs() < radius)
                }
                _ => {
                    // Tier 6 Quad-Party / Halo Apex
                    let d2 = dx * dx + dy * dy;
                    d2 <= radius * radius || ((dx.abs() - (radius - 1)).abs() <= 3 && dy.abs() <= 4)
                }
            };
            if inside {
                let is_edge = match tier {
                    0 => (dx * dx * 4) + (dy * dy * 3) >= ((radius - 1) * (radius - 1) * 3),
                    2 => dx.abs() + dy.abs() >= radius - 1,
                    4 => dx.abs().max(dy.abs()) >= radius - 2,
                    _ => dx * dx + dy * dy >= (radius - 2) * (radius - 2),
                };
                let col = if is_edge {
                    outline
                } else if ((px ^ py ^ seed) & 7) == 0 {
                    brighten(fill, 18)
                } else {
                    fill
                };
                put_pixel(buf, sheet_w, ox + px, oy + py, col);
            }
        }
    }

    // Eyes & phase overlays (only when cell is large enough to render pixels cleanly)
    if cw >= 8 && ch >= 8 {
        let eye_col = [16_u8, 20, 28, 255];
        let ex_l = (cx - 3).clamp(ox as i32 + 2, (ox + cw - 3) as i32) as u32;
        let ex_r = (cx + 3).clamp(ox as i32 + 2, (ox + cw - 3) as i32) as u32;
        let ey = (cy - 1).clamp(oy as i32 + 2, (oy + ch - 3) as i32) as u32;
        match eye_mode {
            0 | 4 => {
                put_pixel(buf, sheet_w, ex_l, ey, eye_col);
                put_pixel(buf, sheet_w, ex_r, ey, eye_col);
                if eye_mode == 4 {
                    // Celebratory crown sparkle
                    let gold = [255, 235, 110, 255];
                    let sy = oy + 4;
                    let sx = cx.clamp(ox as i32 + 3, (ox + cw - 4) as i32) as u32;
                    put_pixel(buf, sheet_w, sx, sy, gold);
                    put_pixel(buf, sheet_w, sx - 3, sy + 1, gold);
                    put_pixel(buf, sheet_w, sx + 3, sy + 1, gold);
                }
            }
            1 | 3 => {
                // Closed / sleeping horizontal dash eyes
                put_pixel(buf, sheet_w, ex_l, ey, eye_col);
                put_pixel(buf, sheet_w, ex_l + 1, ey, eye_col);
                put_pixel(buf, sheet_w, ex_r - 1, ey, eye_col);
                put_pixel(buf, sheet_w, ex_r, ey, eye_col);
                if eye_mode == 3 {
                    let zcol = [180, 210, 255, 255];
                    put_pixel(buf, sheet_w, ox + cw - 5, oy + 4, zcol);
                    put_pixel(buf, sheet_w, ox + cw - 4, oy + 4, zcol);
                    put_pixel(buf, sheet_w, ox + cw - 5, oy + 5, zcol);
                    put_pixel(buf, sheet_w, ox + cw - 4, oy + 6, zcol);
                }
            }
            _ => {
                // Strain sweat drop
                put_pixel(buf, sheet_w, ex_l, ey, eye_col);
                put_pixel(buf, sheet_w, ex_r, ey, eye_col);
                let sweat = [95, 200, 255, 255];
                put_pixel(buf, sheet_w, ox + cw - 5, oy + 5, sweat);
                put_pixel(buf, sheet_w, ox + cw - 5, oy + 6, sweat);
            }
        }
    }

    // Anchor pivot alignment pixel at bottom-center
    let ax = ox + (anchor_pivot_px.0 as u32).min(cw - 1);
    let ay = oy + (anchor_pivot_px.1 as u32).min(ch - 1);
    put_pixel(buf, sheet_w, ax, ay, [255, 255, 255, 200]);
}

#[inline]
fn put_pixel(buf: &mut [u8], width: u32, x: u32, y: u32, rgba: [u8; 4]) {
    let idx = ((y * width + x) * 4) as usize;
    if let Some(slot) = buf.get_mut(idx..idx + 4) {
        slot.copy_from_slice(&rgba);
    }
}

#[inline]
fn rgba_f32_to_u8(c: [f32; 4]) -> [u8; 4] {
    [
        (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[3].clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

#[inline]
fn brighten(c: [u8; 4], delta: u8) -> [u8; 4] {
    [
        c[0].saturating_add(delta),
        c[1].saturating_add(delta),
        c[2].saturating_add(delta),
        c[3],
    ]
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    ((a as f32) * (1.0 - t) + (b as f32) * t)
        .round()
        .clamp(0.0, 255.0) as u8
}

#[inline]
fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for &b in bytes {
        hash ^= b as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}
