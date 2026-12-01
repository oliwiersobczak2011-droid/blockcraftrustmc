//! Packs the block textures into one big picture (a texture atlas).
//! No Bevy here.

/// Names of the PNG files. The order gives each texture its tile number.
pub const NAMES: [&str; 23] = [
    "grass_top",
    "grass_side",
    "dirt",
    "stone",
    "wood_top",
    "wood_side",
    "leaves",
    "sand",
    "torch",
    "glowstone",
    "water",
    "pig",
    "pig_face",
    "cow",
    "cow_face",
    "planks",
    "sandstone",
    "stone_bricks",
    "coal_ore",
    "crafting_table_top",
    "crafting_table_side",
    "arm",
    "sleeve",
];
/// Tiles of the player's arm.
pub const ARM_TILE: usize = 21;
pub const SLEEVE_TILE: usize = 22;

pub const MIN_SIZE: u32 = 4;
pub const MAX_SIZE: u32 = 128;

/// Every texture is stretched to this size, without smoothing.
const TILE: usize = 128;
/// Each tile sits in a bigger cell. Its edge pixels are repeated into the
/// border, so neighbouring textures never bleed into each other.
const CELL: usize = 256;
const BORDER: usize = (CELL - TILE) / 2;
const COLUMNS: usize = 8;
const ROWS: usize = 4;
pub const WIDTH: usize = COLUMNS * CELL;
pub const HEIGHT: usize = ROWS * CELL;
/// Smaller copies used for far away blocks (tile sizes 128 down to 4).
pub const MIP_LEVELS: u32 = 6;

/// A texture as rows of red, green, blue, alpha bytes.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Picture {
    /// Pink and black squares: shown when a texture cannot be loaded.
    pub fn missing() -> Self {
        let rgba = (0..64)
            .flat_map(|i| {
                if (i % 8 < 4) == (i / 8 < 4) {
                    [255, 0, 255, 255]
                } else {
                    [0, 0, 0, 255]
                }
            })
            .collect();
        Picture {
            width: 8,
            height: 8,
            rgba,
        }
    }

    /// Does it have holes (pixels that are mostly transparent)?
    pub fn see_through(&self) -> bool {
        self.rgba.chunks_exact(4).any(|pixel| pixel[3] < 128)
    }
}

/// Converts a position inside one texture (0..1, from the top left) into a
/// position inside the atlas.
pub fn tile_uv(tile: usize, u: f32, v: f32) -> [f32; 2] {
    let x = (tile % COLUMNS * CELL + BORDER) as f32 + u * TILE as f32;
    let y = (tile / COLUMNS * CELL + BORDER) as f32 + v * TILE as f32;
    [x / WIDTH as f32, y / HEIGHT as f32]
}

/// Builds the atlas: the full size picture followed by each smaller copy.
/// `pictures` are in the same order as `NAMES`.
pub fn build(pictures: &[Picture]) -> Vec<u8> {
    let mut level = vec![0u8; WIDTH * HEIGHT * 4];
    for (tile, picture) in pictures.iter().enumerate().take(COLUMNS * ROWS) {
        let (left, top) = (tile % COLUMNS * CELL, tile / COLUMNS * CELL);
        for y in 0..CELL {
            let ty = y.saturating_sub(BORDER).min(TILE - 1);
            let source_y = ty * picture.height / TILE;
            for x in 0..CELL {
                let tx = x.saturating_sub(BORDER).min(TILE - 1);
                let source_x = tx * picture.width / TILE;
                let from = (source_y * picture.width + source_x) * 4;
                let to = ((top + y) * WIDTH + left + x) * 4;
                level[to..to + 4].copy_from_slice(&picture.rgba[from..from + 4]);
            }
        }
    }

    let mut all = level.clone();
    let (mut width, mut height) = (WIDTH, HEIGHT);
    for _ in 1..MIP_LEVELS {
        level = half_size(&level, width, height);
        width /= 2;
        height /= 2;
        all.extend_from_slice(&level);
    }
    all
}

/// Averages each 2 x 2 group of pixels. Colours are averaged as light
/// intensity, and invisible pixels do not affect the colour.
fn half_size(source: &[u8], width: usize, height: usize) -> Vec<u8> {
    let light: [f32; 256] = std::array::from_fn(|i| (i as f32 / 255.0).powf(2.2));
    let mut out = Vec::with_capacity(width * height);
    for y in 0..height / 2 {
        for x in 0..width / 2 {
            let mut sum = [0.0f32; 3];
            let mut alpha = 0.0f32;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = ((y * 2 + dy) * width + x * 2 + dx) * 4;
                let weight = f32::from(source[i + 3]);
                for c in 0..3 {
                    sum[c] += light[usize::from(source[i + c])] * weight;
                }
                alpha += weight;
            }
            for total in sum {
                let mean = if alpha > 0.0 { total / alpha } else { 0.0 };
                out.push((mean.powf(1.0 / 2.2) * 255.0).round() as u8);
            }
            out.push((alpha / 4.0).round() as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(size: usize, color: [u8; 4]) -> Picture {
        Picture {
            width: size,
            height: size,
            rgba: color.repeat(size * size),
        }
    }

    /// The pixel in the full size atlas at a position inside a texture.
    fn sample(atlas: &[u8], tile: usize, u: f32, v: f32) -> &[u8] {
        let [x, y] = tile_uv(tile, u, v);
        let i = ((y * HEIGHT as f32) as usize * WIDTH + (x * WIDTH as f32) as usize) * 4;
        &atlas[i..i + 4]
    }

    #[test]
    fn every_allowed_size_fills_its_own_tile() {
        for size in [4, 5, 16, 24, 64, 128] {
            let pictures: Vec<Picture> = (0..8)
                .map(|t| plain(size, [t * 30, 100, 200, 255]))
                .collect();
            let atlas = build(&pictures);
            for t in 0..8 {
                for (u, v) in [(0.0, 0.0), (0.5, 0.5), (0.999, 0.999)] {
                    assert_eq!(sample(&atlas, t, u, v)[0], t as u8 * 30);
                }
            }
        }
    }

    #[test]
    fn small_textures_stay_sharp() {
        let mut picture = plain(4, [0, 0, 0, 255]);
        picture.rgba[4] = 255; // second pixel of the top row
        let atlas = build(&[picture]);
        assert_eq!(sample(&atlas, 0, 0.24, 0.1)[0], 0);
        assert_eq!(sample(&atlas, 0, 0.26, 0.1)[0], 255);
        assert_eq!(sample(&atlas, 0, 0.49, 0.1)[0], 255);
        assert_eq!(sample(&atlas, 0, 0.51, 0.1)[0], 0);
    }

    #[test]
    fn smaller_copies_have_the_right_size_and_colour() {
        let pictures: Vec<Picture> = (0..COLUMNS * ROWS)
            .map(|_| plain(16, [90, 140, 30, 255]))
            .collect();
        let atlas = build(&pictures);
        let expected: usize = (0..MIP_LEVELS)
            .map(|l| (WIDTH >> l) * (HEIGHT >> l) * 4)
            .sum();
        assert_eq!(atlas.len(), expected);
        assert!(atlas.chunks_exact(4).all(|p| p == [90, 140, 30, 255]));
    }

    #[test]
    fn holes_are_detected_and_do_not_darken_edges() {
        let mut picture = plain(4, [0, 200, 0, 255]);
        picture.rgba[..4].copy_from_slice(&[0, 0, 0, 0]);
        assert!(picture.see_through());
        assert!(!Picture::missing().see_through());
        let half = half_size(&[0, 0, 0, 0, 0, 200, 0, 255].repeat(2), 2, 2);
        assert_eq!(half, [0, 200, 0, 128]);
    }
}
