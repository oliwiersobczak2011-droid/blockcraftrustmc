//! Loads the PNG files from `data/textures` and gives them to Bevy.

use crate::{
    atlas::{self, Picture},
    icons::{self, ICON, ITEM_NAMES},
    save,
    world::Block,
};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::path::Path;

pub struct Textures {
    pub atlas: Image,
    /// Blocks, indexed by block number, then the pictures in `icons`.
    pub icons: Vec<Image>,
    /// Which blocks have holes in their textures, indexed by block number.
    pub see_through: [bool; Block::COUNT],
    /// Messages about files that could not be used.
    pub problems: Vec<String>,
}

fn read(path: &Path) -> Result<Picture, String> {
    if !path.is_file() {
        return Err("file not found".into());
    }
    let picture = ::image::open(path)
        .map_err(|error| error.to_string())?
        .to_rgba8();
    let (width, height) = picture.dimensions();
    let allowed = atlas::MIN_SIZE..=atlas::MAX_SIZE;
    if !allowed.contains(&width) || !allowed.contains(&height) {
        return Err(format!("size is {width}x{height}, must be 4x4 to 128x128"));
    }
    Ok(Picture {
        width: width as usize,
        height: height as usize,
        rgba: picture.into_raw(),
    })
}

/// A small picture for the screen, made from `ICON` x `ICON` pixels.
fn icon_image(pixels: Vec<u8>) -> Image {
    let mut icon = Image::new(
        Extent3d {
            width: ICON as u32,
            height: ICON as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    icon.sampler = ImageSampler::nearest();
    icon
}

/// Reads all textures. A bad file is replaced by pink and black squares.
pub fn load() -> Textures {
    let folder = save::data_dir().join("textures");
    let mut problems = Vec::new();
    let mut read_all = |names: &[&str]| -> Vec<Picture> {
        names
            .iter()
            .map(|name| {
                let file = format!("{name}.png");
                read(&folder.join(&file)).unwrap_or_else(|error| {
                    problems.push(format!("{file}: {error}"));
                    Picture::missing()
                })
            })
            .collect()
    };
    let pictures = read_all(&atlas::NAMES);
    let items = read_all(&ITEM_NAMES);

    let see_through = Block::see_through(
        &pictures
            .iter()
            .map(Picture::see_through)
            .collect::<Vec<_>>(),
    );

    let mut icons: Vec<Image> = (0..Block::COUNT)
        .map(|id| {
            let block = Block::from_id(id as u8).unwrap_or(Block::Air);
            icon_image(icons::draw(block, &pictures))
        })
        .collect();
    let flat: Vec<Vec<u8>> = items.iter().map(icons::flat).collect();
    // The full and the empty heart make the half heart.
    let half = icons::halves(
        &flat[icons::HEART - Block::COUNT],
        &flat[icons::EMPTY_HEART - Block::COUNT],
    );
    icons.extend(flat.into_iter().chain([half]).map(icon_image));

    let data = atlas::build(&pictures);
    let full_size = data[..atlas::WIDTH * atlas::HEIGHT * 4].to_vec();
    let mut image = Image::new(
        Extent3d {
            width: atlas::WIDTH as u32,
            height: atlas::HEIGHT as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        full_size,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    // `Image::new` only takes the full size picture, so add the rest after.
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = atlas::MIP_LEVELS;
    // "Nearest" keeps the pixels sharp instead of blurry.
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });

    Textures {
        atlas: image,
        icons,
        see_through,
        problems,
    }
}
