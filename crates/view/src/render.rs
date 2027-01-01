use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use wgpu::util::DeviceExt;

use crate::{
    Camera, Ghost, Scene, Suffering, Thing, decal,
    glass::{Glass, Panes},
    harm::{Drawn, Puff},
    lcd::{Dots, MAX_SCREENS},
    mesh::{Mesh, Vertex},
    oled::{Glow, MAX_PANELS},
};

/// What the picture is drawn in. The shader writes sRGB values itself: egui
/// takes a texture's values as they are, and would show a format that decodes
/// them too dark.
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
const SHADOW_SIZE: u32 = 3072;
const MAX_LAMPS: usize = 64;
const MAX_SPINS: usize = 32;
/// A keypad alone has sixteen.
const MAX_BUTTONS: usize = 64;
/// Things past this many never fade.
const MAX_ITEMS: usize = 256;
/// How far a button goes down, in millimeters.
const TRAVEL: f32 = 0.7;

/// The light the bench is seen in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// A lamp in the evening: lit LEDs stand out.
    Night,
    /// Daylight.
    Day,
}

/// What changes from one picture to the next.
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    /// From where.
    pub camera: &'a Camera,
    /// In what light.
    pub look: Look,
    /// How bright each lamp of the scene is, from 0 to 1.
    pub lamps: &'a [f32],
    /// Which buttons of the scene are held down.
    pub pressed: &'a [bool],
    /// How far each thing of the scene that turns is, in degrees.
    pub spins: &'a [f32],
    /// What each display of the scene shows, in the order of
    /// [`Scene::screen_of`]. One with nothing here shows nothing.
    pub screens: &'a [Dots],
    /// What each display of dots that shine shows, in the order of
    /// [`Scene::panel_of`]. One with nothing here is dark.
    pub panels: &'a [Glow],
    /// What to look at: everything else fades. Nothing fades when empty.
    pub focus: &'a [Thing],
    /// What not to draw: the parts being carried, and the wires that go with
    /// them.
    pub hidden: &'a [Thing],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view: Mat4,
    light: Mat4,
    eye: Vec4,
    desk: Vec4,
    back: Vec4,
    sun: Vec4,
    above: Vec4,
    below: Vec4,
    right: Vec4,
    up: Vec4,
    count: Vec4,
    lamp_at: [Vec4; MAX_LAMPS],
    lamp_light: [Vec4; MAX_LAMPS],
    pressed: [Vec4; MAX_BUTTONS / 4],
    spins: [Vec4; MAX_SPINS],
    focus: [Vec4; MAX_ITEMS / 4],
    harm: [Vec4; MAX_ITEMS / 4],
    screens: [[u32; 4]; MAX_SCREENS * 10],
    screen_lit: Vec4,
    panels: [[u32; 4]; MAX_PANELS * 64],
    panel_level: Vec4,
}

/// Draws a scene into a texture of its own.
#[derive(Debug)]
pub struct Renderer {
    solid: wgpu::RenderPipeline,
    desk: wgpu::RenderPipeline,
    halo: wgpu::RenderPipeline,
    puff: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    globals_group: wgpu::BindGroup,
    look_group: wgpu::BindGroup,
    shadow_map: wgpu::TextureView,
    solids: Solids,
    /// What is being carried, if anything.
    ghost: Option<Solids>,
    /// What takes too much.
    harm: Drawn,
    glass: Glass,
    lamps: Vec<crate::Lamp>,
    spinners: Vec<Vec3>,
    /// How many parts the scene has: wires count after them.
    parts: usize,
    /// Whether the board is on the breadboard, and not beside it.
    is_alone: bool,
    target: Option<Target>,
}

/// A mesh on the graphics card.
#[derive(Debug)]
pub(crate) struct Solids {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

impl Solids {
    pub(crate) fn new(device: &wgpu::Device, mesh: &Mesh) -> Self {
        let buffer = |label, contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let vertices = bytemuck::cast_slice(&mesh.vertices);
        let indices = bytemuck::cast_slice(&mesh.indices);
        Self {
            vertices: buffer("vertices", vertices, wgpu::BufferUsages::VERTEX),
            indices: buffer("indices", indices, wgpu::BufferUsages::INDEX),
            count: u32::try_from(mesh.indices.len()).unwrap_or(u32::MAX),
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.count, 0, 0..1);
    }
}

#[derive(Debug)]
struct Target {
    size: (u32, u32),
    /// Read back for a picture that is not for the window.
    picture: wgpu::Texture,
    picture_view: wgpu::TextureView,
    smooth: wgpu::TextureView,
    depth: wgpu::TextureView,
    panes: Panes,
}

impl Renderer {
    /// Gets a scene ready to draw.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bench"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("shader.wgsl"), include_str!("harm.wgsl")).into(),
            ),
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let globals_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });
        let shadow_map = texture(
            device,
            "shadows",
            (SHADOW_SIZE, SHADOW_SIZE),
            1,
            DEPTH,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&wgpu::TextureViewDescriptor::default());
        let (look_layout, look_group) = look(device, queue, &shadow_map);

        let pipelines = Pipelines {
            device,
            shader: &shader,
            globals: &globals_layout,
            look: &look_layout,
        };
        Self {
            solid: pipelines.make("solid", Kind::Solid),
            desk: pipelines.make("desk", Kind::Desk),
            halo: pipelines.make("halo", Kind::Halo),
            puff: pipelines.make("puff", Kind::Puff),
            shadow: pipelines.make("shadow", Kind::Shadow),
            globals,
            globals_group,
            look_group,
            shadow_map,
            solids: Solids::new(device, &scene.mesh),
            ghost: None,
            harm: Drawn::default(),
            glass: Glass::new(device, COLOR),
            lamps: scene.lamps.iter().copied().take(MAX_LAMPS).collect(),
            spinners: scene.spinners.clone(),
            parts: scene.bodies.len(),
            is_alone: scene.is_alone(),
            target: None,
        }
    }

    /// Takes another scene, or the same one after a change.
    pub fn set_scene(&mut self, device: &wgpu::Device, scene: &Scene) {
        self.solids = Solids::new(device, &scene.mesh);
        self.lamps = scene.lamps.iter().copied().take(MAX_LAMPS).collect();
        self.spinners.clone_from(&scene.spinners);
        self.parts = scene.bodies.len();
        self.is_alone = scene.is_alone();
    }

    /// What is being carried over the bench, or nothing.
    pub fn set_ghost(&mut self, device: &wgpu::Device, ghost: Option<&Ghost>) {
        self.ghost = ghost.map(|ghost| Solids::new(device, &ghost.mesh));
    }

    /// What takes too much now, for the next picture that is drawn to show it.
    /// Neither a portrait nor a snapshot does: they are of the project.
    pub fn set_harm(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        suffering: &Suffering<'_>,
    ) {
        self.harm.set(device, queue, scene, suffering);
    }

    /// The last picture as seen through frosted glass, to put behind panels.
    pub fn glass(&self) -> Option<&wgpu::TextureView> {
        self.target.as_ref().map(|target| target.panes.last())
    }

    /// One part by itself, `side` pixels wide and tall, over nothing.
    pub fn portrait(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        ghost: &Ghost,
        side: u32,
    ) -> wgpu::TextureView {
        let size = (side, side);
        let middle = (ghost.body.min + ghost.body.max) / 2.0;
        let camera = Camera {
            target: middle,
            yaw: -0.5,
            pitch: 0.55,
            distance: (ghost.body.max - ghost.body.min).length() * 2.05,
        };
        let frame = Frame {
            camera: &camera,
            look: Look::Day,
            lamps: &[],
            pressed: &[],
            spins: &[],
            screens: &[],
            panels: &[],
            focus: &[],
            hidden: &[],
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("portrait"),
        });
        queue.write_buffer(
            &self.globals,
            0,
            bytemuck::bytes_of(&self.values(size, &frame, None)),
        );
        let solids = Solids::new(device, &ghost.mesh);
        self.shadow_pass(&mut encoder, &[&solids]);
        let target = Target::new(device, size, &self.glass);
        self.picture_pass(
            &mut encoder,
            &target,
            &[&solids],
            wgpu::Color::TRANSPARENT,
            false,
            None,
        );
        queue.submit([encoder.finish()]);
        target.picture_view
    }

    /// Starts a picture of the scene that is not the one on screen: `size`
    /// pixels large, drawn beside it and read back. What shows in the window
    /// is not touched, and nothing waits: the pixels come a frame or two
    /// later, from [`Snapshot::take`].
    pub fn snapshot(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        frame: &Frame<'_>,
    ) -> Snapshot {
        let size = (size.0.max(1), size.1.max(1));
        queue.write_buffer(
            &self.globals,
            0,
            bytemuck::bytes_of(&self.values(size, frame, None)),
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("snapshot"),
        });
        let solids = [&self.solids];
        self.shadow_pass(&mut encoder, &solids);
        let target = Target::new(device, size, &self.glass);
        self.picture_pass(&mut encoder, &target, &solids, back(frame.look), true, None);
        let (buffer, row) = target.read(device, &mut encoder);
        queue.submit([encoder.finish()]);
        let (sender, mapped) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |mapped| {
            // Nobody may be waiting any more, and then it does not matter.
            let _ = sender.send(mapped.is_ok());
        });
        Snapshot {
            buffer,
            size,
            row,
            mapped,
        }
    }

    /// Draws, `size` pixels large. The texture is a new one when the size
    /// changed: the second answer says so.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        frame: &Frame<'_>,
    ) -> (&wgpu::TextureView, bool) {
        let size = (size.0.max(1), size.1.max(1));
        let fresh = self.target.as_ref().is_none_or(|t| t.size != size);
        if fresh {
            self.target = Some(Target::new(device, size, &self.glass));
        }
        queue.write_buffer(
            &self.globals,
            0,
            bytemuck::bytes_of(&self.values(size, frame, Some(&self.harm))),
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("bench"),
        });
        let extra = [self.ghost.as_ref(), self.harm.tops.as_ref()];
        let solids = [Some(&self.solids)].into_iter().chain(extra).flatten();
        let solids: Vec<&Solids> = solids.collect();
        self.shadow_pass(&mut encoder, &solids);
        if let Some(target) = &self.target {
            let harm = Some(&self.harm);
            self.picture_pass(&mut encoder, target, &solids, back(frame.look), true, harm);
            self.glass.draw(&mut encoder, &target.panes);
        }
        queue.submit([encoder.finish()]);
        let target = self
            .target
            .get_or_insert_with(|| Target::new(device, size, &self.glass));
        (&target.picture_view, fresh)
    }

    fn picture_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &Target,
        solids: &[&Solids],
        back: wgpu::Color,
        desk: bool,
        harm: Option<&Drawn>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("bench"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.smooth,
                depth_slice: None,
                resolve_target: Some(&target.picture_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(back),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(depth_attachment(&target.depth)),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.globals_group, &[]);
        pass.set_bind_group(1, &self.look_group, &[]);
        pass.set_pipeline(&self.solid);
        for solids in solids {
            solids.draw(&mut pass);
        }
        if desk {
            pass.set_pipeline(&self.desk);
            pass.draw(0..4, 0..1);
            pass.set_pipeline(&self.halo);
            pass.draw(0..4, 0..u32::try_from(self.lamps.len()).unwrap_or(0));
        }
        if let Some(harm) = harm {
            harm.draw(&mut pass, &self.puff);
        }
    }

    fn shadow_pass(&self, encoder: &mut wgpu::CommandEncoder, solids: &[&Solids]) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadows"),
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.shadow_map,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.shadow);
        pass.set_bind_group(0, &self.globals_group, &[]);
        for solids in solids {
            solids.draw(&mut pass);
        }
    }

    fn values(&self, size: (u32, u32), frame: &Frame<'_>, harm: Option<&Drawn>) -> Globals {
        #[allow(clippy::cast_precision_loss)]
        let aspect = size.0 as f32 / size.1 as f32;
        let camera = frame.camera;
        let eye = camera.eye();
        let (right, up) = camera.axes();
        let sun = Vec3::new(-0.42, 0.80, 0.30).normalize();
        let middle = Vec3::new(82.0, 0.0, 27.0);
        let light =
            glam::camera::rh::proj::directx::orthographic(-112.0, 112.0, -72.0, 72.0, 10.0, 500.0)
                * glam::camera::rh::view::look_at_mat4(middle + sun * 250.0, middle, Vec3::Z);
        let clear = back(frame.look);
        #[allow(clippy::cast_possible_truncation)]
        let behind = Vec4::new(clear.r as f32, clear.g as f32, clear.b as f32, 1.0);
        let (desk, above, below, strength) = match frame.look {
            Look::Night => (
                Vec4::new(0.024, 0.023, 0.021, 0.055),
                Vec4::new(0.24, 0.255, 0.29, 0.0),
                Vec4::new(0.08, 0.076, 0.072, 0.0),
                0.62,
            ),
            Look::Day => (
                Vec4::new(0.50, 0.47, 0.41, 0.35),
                Vec4::new(0.86, 0.90, 0.97, 0.0),
                Vec4::new(0.44, 0.41, 0.37, 0.0),
                1.7,
            ),
        };
        let mut lamp_at = [Vec4::ZERO; MAX_LAMPS];
        let mut lamp_light = [Vec4::ZERO; MAX_LAMPS];
        for (index, lamp) in self.lamps.iter().enumerate() {
            let lit = frame
                .lamps
                .get(index)
                .copied()
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            lamp_at[index] = lamp.at.extend(lamp.reach);
            lamp_light[index] = (lamp.color * lit).extend(lit);
        }
        let mut hurt = [Vec4::ZERO; MAX_ITEMS / 4];
        if let Some(shown) = harm.map(|harm| &harm.shown) {
            for (item, color) in &shown.colors {
                if let Some(four) = hurt.get_mut(item / 4) {
                    four[item % 4] = *color;
                }
            }
            for (lamp, left) in &shown.lamps {
                if let Some(light) = lamp_light.get_mut(*lamp) {
                    // Past what it gives at most, there is more light and no
                    // more of the lamp that is lit: both multiply in a halo,
                    // which would end in a hard edge on the board.
                    *light = (light.truncate() * *left).extend(light.w * left.min(1.0));
                }
            }
        }
        let mut pressed = [Vec4::ZERO; MAX_BUTTONS / 4];
        for (index, _) in frame.pressed.iter().enumerate().filter(|(_, down)| **down) {
            if let Some(four) = pressed.get_mut(index / 4) {
                four[index % 4] = TRAVEL;
            }
        }
        let mut spins = [Vec4::ZERO; MAX_SPINS];
        for (index, (spin, pivot)) in spins.iter_mut().zip(&self.spinners).enumerate() {
            let degrees = frame.spins.get(index).copied().unwrap_or(0.0);
            *spin = pivot.extend(degrees.to_radians());
        }
        let mut focus = [Vec4::ZERO; MAX_ITEMS / 4];
        for thing in frame.focus {
            let item = item(*thing, self.parts);
            if let Some(four) = focus.get_mut(item / 4) {
                four[item % 4] = 1.0;
            }
        }
        for thing in frame.hidden {
            let item = item(*thing, self.parts);
            if let Some(four) = focus.get_mut(item / 4) {
                four[item % 4] = -1.0;
            }
        }
        let mut screens = [[0; 4]; MAX_SCREENS * 10];
        let mut screen_lit = Vec4::ZERO;
        for (index, shown) in frame.screens.iter().take(MAX_SCREENS).enumerate() {
            let (fours, _) = shown.dark.as_chunks();
            screens[index * 10..][..10].copy_from_slice(fours);
            screen_lit[index] = f32::from(u8::from(shown.is_lit));
        }
        let mut panels = [[0; 4]; MAX_PANELS * 64];
        let mut panel_level = Vec4::ZERO;
        for (index, shown) in frame.panels.iter().take(MAX_PANELS).enumerate() {
            let (fours, _) = shown.lit.as_chunks();
            panels[index * 64..][..64].copy_from_slice(fours);
            panel_level[index] = shown.level.clamp(0.0, 1.0);
        }
        let fading = f32::from(u8::from(!frame.focus.is_empty()));
        #[allow(clippy::cast_precision_loss)]
        let count = self.lamps.len() as f32;
        // From above wires are lines: each has an edge, to be told from the
        // one it goes over.
        #[allow(clippy::cast_precision_loss)]
        let outlined = if camera.is_from_above() {
            item(Thing::Wire(0), self.parts) as f32
        } else {
            0.0
        };
        Globals {
            view: camera.matrix(aspect),
            light,
            eye: eye.extend(1.0),
            desk,
            back: behind,
            sun: sun.extend(strength),
            above,
            below,
            right: right.extend(0.0),
            up: up.extend(0.0),
            count: Vec4::new(count, fading, outlined, f32::from(u8::from(self.is_alone))),
            lamp_at,
            lamp_light,
            pressed,
            spins,
            focus,
            harm: hurt,
            screens,
            screen_lit,
            panels,
            panel_level,
        }
    }
}

/// The number of a thing in the mesh: the board and all on it, the breadboard,
/// the parts, and the wires.
pub(crate) fn item(thing: Thing, parts: usize) -> usize {
    match thing {
        Thing::Part(n) | Thing::Leg { part: n, .. } => 2 + n,
        Thing::Wire(n) => 2 + parts + n,
        Thing::Breadboard | Thing::Hole(_) => 1,
        _ => 0,
    }
}

/// What is behind the desk: the color of the window around the picture, in
/// sRGB values.
fn back(look: Look) -> wgpu::Color {
    match look {
        Look::Night => wgpu::Color {
            r: 0.055,
            g: 0.051,
            b: 0.043,
            a: 1.0,
        },
        Look::Day => wgpu::Color {
            r: 0.894,
            g: 0.875,
            b: 0.831,
            a: 1.0,
        },
    }
}

/// A picture of the scene on its way back from the graphics card.
#[derive(Debug)]
pub struct Snapshot {
    buffer: wgpu::Buffer,
    size: (u32, u32),
    /// How many bytes a row of it takes in the buffer.
    row: u32,
    mapped: std::sync::mpsc::Receiver<bool>,
}

impl Snapshot {
    /// How large it is, in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The pixels, once they came: RGBA, from the top left. Nothing while
    /// they are on their way, and why when they will not come.
    pub fn take(&mut self, device: &wgpu::Device) -> Option<Result<Vec<u8>, String>> {
        // Without a window nothing else asks the card what it finished.
        let _ = device.poll(wgpu::PollType::Poll);
        match self.mapped.try_recv() {
            Ok(true) => {}
            Ok(false) => return Some(Err("the picture could not be read".to_owned())),
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(error) => return Some(Err(error.to_string())),
        }
        let width = self.size.0 as usize * 4;
        let bytes = match self.buffer.get_mapped_range(..) {
            Ok(bytes) => bytes,
            Err(error) => return Some(Err(error.to_string())),
        };
        let rows = bytes.chunks(self.row as usize);
        Some(Ok(rows.flat_map(|line| &line[..width]).copied().collect()))
    }
}

impl Target {
    /// Has the picture copied to a buffer that can be read: the buffer, and
    /// how many bytes a row takes in it.
    fn read(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
    ) -> (wgpu::Buffer, u32) {
        let (width, height) = self.size;
        // Rows in a buffer start at multiples of 256 bytes.
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pixels"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            self.picture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            self.picture.size(),
        );
        (buffer, row)
    }

    fn new(device: &wgpu::Device, size: (u32, u32), glass: &Glass) -> Self {
        let attach = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let shown = attach | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let picture = texture(device, "picture", size, 1, COLOR, shown);
        let picture_view = view(&picture);
        Self {
            size,
            panes: glass.panes(device, &picture_view, size, COLOR),
            picture_view,
            picture,
            smooth: view(&texture(device, "smooth", size, SAMPLES, COLOR, attach)),
            depth: view(&texture(device, "depth", size, SAMPLES, DEPTH, attach)),
        }
    }
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    (width, height): (u32, u32),
    sample_count: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn depth_attachment(view: &wgpu::TextureView) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load: wgpu::LoadOp::Clear(1.0),
            store: wgpu::StoreOp::Discard,
        }),
        stencil_ops: None,
    }
}

/// The decals and the shadows, as the shader takes them.
fn look(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    shadows: &wgpu::TextureView,
) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    let side = u32::from(decal::SIZE);
    let levels = decal::halves(decal::paint());
    let printed = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("decals"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            mip_level_count: u32::try_from(levels.len()).unwrap_or(1),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &levels.concat(),
    );
    let printed = printed.create_view(&wgpu::TextureViewDescriptor::default());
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
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let sampled = |sample_type| wgpu::BindingType::Texture {
        sample_type,
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("look"),
        entries: &[
            entry(
                0,
                sampled(wgpu::TextureSampleType::Float { filterable: true }),
            ),
            entry(
                1,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(2, sampled(wgpu::TextureSampleType::Depth)),
            entry(
                3,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
            ),
        ],
    });
    let bound = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("look"),
        layout: &layout,
        entries: &[
            bound(0, wgpu::BindingResource::TextureView(&printed)),
            bound(1, wgpu::BindingResource::Sampler(&smooth)),
            bound(2, wgpu::BindingResource::TextureView(shadows)),
            bound(3, wgpu::BindingResource::Sampler(&compare)),
        ],
    });
    (layout, group)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Solid,
    Desk,
    Halo,
    Puff,
    Shadow,
}

struct Pipelines<'a> {
    device: &'a wgpu::Device,
    shader: &'a wgpu::ShaderModule,
    globals: &'a wgpu::BindGroupLayout,
    look: &'a wgpu::BindGroupLayout,
}

impl Pipelines<'_> {
    fn make(&self, label: &str, kind: Kind) -> wgpu::RenderPipeline {
        let both = [Some(self.globals), Some(self.look)];
        let groups = if kind == Kind::Shadow {
            &both[..1]
        } else {
            &both[..]
        };
        let layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                ..Default::default()
            });
        let (vertex, fragment) = match kind {
            Kind::Solid => ("vs_main", Some("fs_main")),
            Kind::Desk => ("vs_desk", Some("fs_desk")),
            Kind::Halo => ("vs_halo", Some("fs_halo")),
            Kind::Puff => ("vs_puff", Some("fs_puff")),
            Kind::Shadow => ("vs_shadow", None),
        };
        let from_mesh = matches!(kind, Kind::Solid | Kind::Shadow);
        let mesh = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x2, 4 => Float32x3, 5 => Float32
            ],
        })];
        let puffs = [Some(Puff::LAYOUT)];
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        let targets = [Some(wgpu::ColorTargetState {
            format: COLOR,
            blend: match kind {
                Kind::Halo => Some(add),
                Kind::Puff => Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                _ => None,
            },
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let topology = if from_mesh {
            wgpu::PrimitiveTopology::TriangleList
        } else {
            wgpu::PrimitiveTopology::TriangleStrip
        };
        self.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: self.shader,
                    entry_point: Some(vertex),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: match kind {
                        Kind::Solid | Kind::Shadow => &mesh,
                        Kind::Puff => &puffs,
                        Kind::Desk | Kind::Halo => &[],
                    },
                },
                fragment: fragment.map(|entry| wgpu::FragmentState {
                    module: self.shader,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &targets,
                }),
                primitive: wgpu::PrimitiveState {
                    topology,
                    cull_mode: (kind == Kind::Solid).then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(!matches!(kind, Kind::Halo | Kind::Puff)),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: if kind == Kind::Shadow { 1 } else { SAMPLES },
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
    }
}

/// Draws a scene with no window and answers its pixels: RGBA, from the top
/// left. For pictures on file, and for an AI to see the bench.
#[cfg(not(target_arch = "wasm32"))]
pub fn headless(scene: &Scene, size: (u32, u32), frame: &Frame<'_>) -> Result<Vec<u8>, String> {
    headless_suffering(scene, size, frame, &Suffering::default())
}

/// The same, with what takes too much.
#[cfg(not(target_arch = "wasm32"))]
pub fn headless_suffering(
    scene: &Scene,
    size: (u32, u32),
    frame: &Frame<'_>,
    suffering: &Suffering<'_>,
) -> Result<Vec<u8>, String> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .map_err(|e| e.to_string())?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .map_err(|e| e.to_string())?;
        let mut renderer = Renderer::new(&device, &queue, scene);
        renderer.set_harm(&device, &queue, scene, suffering);
        renderer.draw(&device, &queue, size, frame);
        let Some(target) = &renderer.target else {
            return Err("nothing was drawn".into());
        };
        let width = target.size.0;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let (buffer, row) = target.read(&device, &mut encoder);
        queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |mapped| {
            // The other end is waiting below.
            let _ = sender.send(mapped);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        let mapped = receiver.recv().map_err(|e| e.to_string())?;
        mapped.map_err(|e| e.to_string())?;
        let bytes = buffer.get_mapped_range(..).map_err(|e| e.to_string())?;
        Ok(bytes
            .chunks(row as usize)
            .flat_map(|line| &line[..width as usize * 4])
            .copied()
            .collect())
    })
}

/// What draws on this computer.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gpu {
    /// What it calls itself.
    pub name: String,
    /// How it is spoken to: Vulkan, Metal, DirectX 12 or OpenGL.
    pub backend: String,
    /// Whether it is the processor doing the drawing, which is slow.
    pub software: bool,
}

/// Asks for what would draw the bench here, as `headless` does, and draws
/// nothing. With none, a window does not open.
#[cfg(not(target_arch = "wasm32"))]
pub fn gpu() -> Result<Gpu, String> {
    let instance = wgpu::Instance::default();
    let asked = instance.request_adapter(&wgpu::RequestAdapterOptions::default());
    let adapter = pollster::block_on(asked).map_err(|e| e.to_string())?;
    let info = adapter.get_info();
    let backend = match info.backend {
        wgpu::Backend::Vulkan => "Vulkan".to_owned(),
        wgpu::Backend::Metal => "Metal".to_owned(),
        wgpu::Backend::Dx12 => "DirectX 12".to_owned(),
        wgpu::Backend::Gl => "OpenGL".to_owned(),
        other => other.to_string(),
    };
    Ok(Gpu {
        name: info.name,
        backend,
        software: info.device_type == wgpu::DeviceType::Cpu,
    })
}
