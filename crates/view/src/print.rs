//! What is printed on things, on the graphics card, and the shadows: what the
//! shader looks up at each point.

use std::cell::RefCell;

use wgpu::util::DeviceExt;

use protobench_project::Picture;

use crate::{colors, decal, sheets};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// The pictures and how they are looked up.
#[derive(Debug)]
pub(crate) struct Print {
    pub(crate) layout: wgpu::BindGroupLayout,
    /// What is printed on the board, the breadboard and our parts.
    ours: wgpu::TextureView,
    smooth: wgpu::Sampler,
    shadows: wgpu::TextureView,
    compare: wgpu::Sampler,
    /// What is printed on the parts of other libraries.
    others: RefCell<Others>,
}

#[derive(Debug)]
struct Others {
    sheets: wgpu::Texture,
    /// How much of each sheet is there.
    seen: Vec<usize>,
    /// What the displays in colours show, a layer for each.
    pictures: wgpu::Texture,
    /// What is on each layer.
    shown: Vec<Picture>,
    group: wgpu::BindGroup,
}

impl Print {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shadows: &wgpu::TextureView,
    ) -> Self {
        let levels = decal::halves(decal::paint(), decal::SIZE);
        let side = u32::from(decal::SIZE);
        let usage = wgpu::TextureUsages::TEXTURE_BINDING;
        let ours = device.create_texture_with_data(
            queue,
            &picture("decals", side, 1, levels.len(), usage),
            wgpu::util::TextureDataOrder::LayerMajor,
            &levels.concat(),
        );
        let ours = ours.create_view(&wgpu::TextureViewDescriptor::default());
        let smooth = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let compare = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let layout = layout(device);
        let sheets = device.create_texture(&picture("sheets", 1, 2, 1, usage));
        let pictures = device.create_texture(&picture("pictures", 1, 2, 1, usage));
        let shadows = shadows.clone();
        let group = group(
            device,
            &layout,
            [&ours, &shadows],
            [&smooth, &compare],
            [&sheets, &pictures],
        );
        let others = RefCell::new(Others {
            sheets,
            seen: Vec::new(),
            pictures,
            shown: Vec::new(),
            group,
        });
        Self {
            layout,
            ours,
            smooth,
            shadows,
            compare,
            others,
        }
    }

    /// As the shader takes them.
    pub(crate) fn group(&self) -> wgpu::BindGroup {
        self.others.borrow().group.clone()
    }

    /// Takes what was printed on the sheets of other libraries since the last
    /// time. Most of the time it is nothing.
    pub(crate) fn refresh(&self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let count = sheets::count();
        if count == 0 {
            return;
        }
        let mut others = self.others.borrow_mut();
        let others = &mut *others;
        let side = u32::from(sheets::SIDE);
        let has_room = others.sheets.width() == side
            && others.sheets.depth_or_array_layers() as usize >= count;
        if !has_room {
            // Two at least: with one, WebGL takes it for no array at all.
            let layers = u32::try_from(count.next_power_of_two().max(2)).unwrap_or(2);
            let levels = side.ilog2() as usize + 1;
            let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
            others.sheets = device.create_texture(&picture("sheets", side, layers, levels, usage));
            others.seen.clear();
            let views = [&self.ours, &self.shadows];
            let samplers = [&self.smooth, &self.compare];
            let many = [&others.sheets, &others.pictures];
            others.group = group(device, &self.layout, views, samplers, many);
        }
        let texture = &others.sheets;
        sheets::changed(&mut others.seen, |sheet, levels| {
            for (level, pixels) in (0..).zip(levels) {
                let side = side >> level;
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: level,
                        origin: wgpu::Origin3d {
                            x: 0,
                            y: 0,
                            z: u32::try_from(sheet).unwrap_or(0),
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(side * 4),
                        rows_per_image: None,
                    },
                    wgpu::Extent3d {
                        width: side,
                        height: side,
                        depth_or_array_layers: 1,
                    },
                );
            }
        });
    }

    /// Takes what the displays in colours show, where it is not what they
    /// showed the last time.
    pub(crate) fn show(&self, device: &wgpu::Device, queue: &wgpu::Queue, pictures: &[Picture]) {
        if pictures.is_empty() {
            return;
        }
        let mut others = self.others.borrow_mut();
        let others = &mut *others;
        let side = u32::from(colors::SIDE);
        if others.pictures.width() != side {
            let layers = u32::try_from(colors::MAX_PICTURES).unwrap_or(2);
            let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
            others.pictures = device.create_texture(&picture("pictures", side, layers, 1, usage));
            others.shown.clear();
            let views = [&self.ours, &self.shadows];
            let samplers = [&self.smooth, &self.compare];
            let many = [&others.sheets, &others.pictures];
            others.group = group(device, &self.layout, views, samplers, many);
        }
        for (layer, picture) in pictures.iter().take(colors::MAX_PICTURES).enumerate() {
            if others.shown.get(layer) == Some(picture) {
                continue;
            }
            let side = |dots: usize| u32::try_from(dots).unwrap_or(0).min(side);
            let (width, height) = (side(picture.across()), side(picture.down()));
            if width > 0 && height > 0 {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &others.pictures,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: 0,
                            y: 0,
                            z: u32::try_from(layer).unwrap_or(0),
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &colors::pixels(picture),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: None,
                    },
                    wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                );
            }
            others
                .shown
                .resize(others.shown.len().max(layer + 1), Picture::default());
            others.shown[layer].clone_from(picture);
        }
    }
}

fn picture(
    label: &str,
    side: u32,
    layers: u32,
    levels: usize,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureDescriptor<'_> {
    wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: layers,
        },
        mip_level_count: u32::try_from(levels).unwrap_or(1),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage,
        view_formats: &[],
    }
}

fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let sampled = |sample_type, view_dimension| wgpu::BindingType::Texture {
        sample_type,
        view_dimension,
        multisampled: false,
    };
    let color = wgpu::TextureSampleType::Float { filterable: true };
    let depth = wgpu::TextureSampleType::Depth;
    let (one, many) = (
        wgpu::TextureViewDimension::D2,
        wgpu::TextureViewDimension::D2Array,
    );
    let filtering = wgpu::SamplerBindingType::Filtering;
    let comparison = wgpu::SamplerBindingType::Comparison;
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("look"),
        entries: &[
            entry(0, sampled(color, one)),
            entry(1, wgpu::BindingType::Sampler(filtering)),
            entry(2, sampled(depth, one)),
            entry(3, wgpu::BindingType::Sampler(comparison)),
            entry(4, sampled(color, many)),
            entry(5, sampled(color, many)),
        ],
    })
}

fn group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    [ours, shadows]: [&wgpu::TextureView; 2],
    [smooth, compare]: [&wgpu::Sampler; 2],
    many: [&wgpu::Texture; 2],
) -> wgpu::BindGroup {
    let [sheets, pictures] = many.map(|layers| {
        layers.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
    });
    let bound = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("look"),
        layout,
        entries: &[
            bound(0, wgpu::BindingResource::TextureView(ours)),
            bound(1, wgpu::BindingResource::Sampler(smooth)),
            bound(2, wgpu::BindingResource::TextureView(shadows)),
            bound(3, wgpu::BindingResource::Sampler(compare)),
            bound(4, wgpu::BindingResource::TextureView(&sheets)),
            bound(5, wgpu::BindingResource::TextureView(&pictures)),
        ],
    })
}
