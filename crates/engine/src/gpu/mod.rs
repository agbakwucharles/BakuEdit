//! A small layer over wgpu: textures that recycle themselves, full-screen passes and reading results back.

use crate::error::{Error, Result};
use half::f16;
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};
use wgpu::util::DeviceExt;

pub const WORK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const BYTE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

const COMMON: &str = include_str!("common.wgsl");
const PARTS: [(&str, &str); 3] = [
    (
        "fs_",
        concat!(
            include_str!("compose.wgsl"),
            "\n@fragment fn fs_final(v: V) -> @location(0) vec4f { let c = A(v.uv); return select(c, vec4f(straight(c), c.a), u.p[0].x > 0.5); }\n"
        ),
    ),
    ("fx_", include_str!("effects.wgsl")),
    ("tr_", include_str!("transitions.wgsl")),
];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Uniforms {
    pub p: [[f32; 4]; 64],
    pub size: [f32; 4],
    pub t: [f32; 4],
}
impl Default for Uniforms {
    fn default() -> Self {
        bytemuck::Zeroable::zeroed()
    }
}
impl Uniforms {
    pub fn with(values: &[f32]) -> Self {
        let mut u = Uniforms::default();
        for (i, v) in values.iter().take(256).enumerate() {
            u.p[i / 4][i % 4] = *v;
        }
        u
    }
}

type Pool = Arc<Mutex<HashMap<(u32, u32), Vec<(wgpu::Texture, wgpu::TextureView)>>>>;

struct Inner {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// Work textures go back to the pool. Uploads do not, because a frame in flight may still read them.
    pool: Option<Pool>,
}
impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(p) = &self.pool {
            let mut p = p.lock();
            let l = p.entry((self.texture.width(), self.texture.height())).or_default();
            if l.len() < 12 {
                l.push((self.texture.clone(), self.view.clone()));
            }
        }
    }
}

#[derive(Clone)]
pub struct Tex(Arc<Inner>);
impl Tex {
    pub fn w(&self) -> u32 {
        self.0.texture.width()
    }
    pub fn h(&self) -> u32 {
        self.0.texture.height()
    }
}

pub struct Gpu {
    pub device: wgpu::Device,
    queue: wgpu::Queue,
    pub name: String,
    pub backend: String,
    pub software: bool,
    pub max_size: u32,
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    modules: Vec<(&'static str, wgpu::ShaderModule)>,
    pipelines: Mutex<HashMap<(String, bool), wgpu::RenderPipeline>>,
    pool: Pool,
    blank: Tex,
    blank3: wgpu::TextureView,
    errors: Arc<Mutex<Option<String>>>,
}

static GPU: OnceLock<std::result::Result<Arc<Gpu>, String>> = OnceLock::new();
static WISH: Mutex<String> = Mutex::new(String::new());

/// Which adapter to use: empty for the fast one, `saving` for the one that needs less power, `software` for none.
/// Only counts until the device is opened for the first time.
pub fn prefer(wish: &str) {
    *WISH.lock() = wish.into();
}

/// Lists every adapter, for the settings page.
pub fn adapters() -> Vec<(String, String)> {
    let i = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    pollster::block_on(i.enumerate_adapters(wgpu::Backends::PRIMARY))
        .iter()
        .map(|a| (a.get_info().name, format!("{:?}", a.get_info().backend)))
        .collect()
}

impl Gpu {
    /// The shared device. `BAKUEDIT_SOFTWARE_GPU=1` asks for the software renderer of the system.
    pub fn get() -> Result<Arc<Gpu>> {
        GPU.get_or_init(|| {
            pollster::block_on(Gpu::open(std::env::var_os("BAKUEDIT_SOFTWARE_GPU").is_some() || *WISH.lock() == "software"))
                .map(Arc::new)
                .map_err(|e| e.to_string())
        })
        .clone()
        .map_err(Error::Gpu)
    }

    async fn open(software: bool) -> Result<Gpu> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let power = if *WISH.lock() == "saving" { wgpu::PowerPreference::LowPower } else { wgpu::PowerPreference::HighPerformance };
        let ask = |fallback| wgpu::RequestAdapterOptions {
            power_preference: power,
            force_fallback_adapter: fallback,
            compatible_surface: None,
            apply_limit_buckets: false,
        };
        let adapter = match instance.request_adapter(&ask(software)).await {
            Ok(a) => a,
            Err(first) => instance.request_adapter(&ask(!software)).await.map_err(|_| {
                Error::Gpu(format!("No graphics adapter is available ({first}). Update the graphics driver. On Linux, install the Vulkan driver of your card or mesa-vulkan-drivers for software rendering."))
            })?,
        };
        let info = adapter.get_info();
        let limits = wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits());
        let max_size = limits.max_texture_dimension_2d;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("bakuedit"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            })
            .await
            .map_err(|e| Error::Gpu(e.to_string()))?;
        let errors: Arc<Mutex<Option<String>>> = Arc::default();
        let e2 = errors.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            log::error!("graphics: {e}");
            e2.lock().get_or_insert_with(|| e.to_string());
        }));
        let tex = |binding, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                tex(2, wgpu::TextureViewDimension::D2),
                tex(3, wgpu::TextureViewDimension::D2),
                tex(4, wgpu::TextureViewDimension::D2),
                tex(5, wgpu::TextureViewDimension::D3),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let modules = PARTS
            .iter()
            .map(|(p, s)| {
                let source = format!("{COMMON}\n{s}");
                let m = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(p),
                    source: wgpu::ShaderSource::Wgsl(source.as_str().into()),
                });
                #[cfg(debug_assertions)]
                for x in pollster::block_on(m.get_compilation_info()).messages {
                    let line = x.location.map_or(0, |l| l.line_number as usize);
                    eprintln!("shader {p}:{line}: {}\n    {}", x.message, source.lines().nth(line.saturating_sub(1)).unwrap_or(""));
                }
                (*p, m)
            })
            .collect();
        let blank = upload(&device, &queue, 1, 1, &[0; 4]);
        let blank3 = upload3(&device, &queue, 1, &[1.0; 4]);
        if let Some(e) = errors.lock().take() {
            return Err(Error::Gpu(e));
        }
        Ok(Gpu {
            name: info.name,
            backend: format!("{:?}", info.backend),
            software: info.device_type == wgpu::DeviceType::Cpu,
            max_size,
            device,
            queue,
            layout,
            pipeline_layout,
            sampler,
            modules,
            pipelines: Mutex::default(),
            pool: Arc::default(),
            blank,
            blank3,
            errors,
        })
    }

    pub fn encoder(&self) -> wgpu::CommandEncoder {
        self.device.create_command_encoder(&Default::default())
    }

    /// A texture to draw into. Its content is undefined until the first pass.
    pub fn target(&self, w: u32, h: u32) -> Tex {
        let (w, h) = (w.clamp(1, self.max_size), h.clamp(1, self.max_size));
        let (texture, view) = self.pool.lock().get_mut(&(w, h)).and_then(Vec::pop).unwrap_or_else(|| {
            let t = make(&self.device, w, h, WORK, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
            let v = t.create_view(&Default::default());
            (t, v)
        });
        Tex(Arc::new(Inner { texture, view, pool: Some(self.pool.clone()) }))
    }

    /// Frees pooled textures, for example after the preview size changed.
    pub fn trim(&self) {
        self.pool.lock().clear();
    }

    /// Premultiplied RGBA bytes to a texture
    pub fn upload(&self, w: u32, h: u32, data: &[u8]) -> Tex {
        upload(&self.device, &self.queue, w, h, data)
    }
    pub fn upload_curves(&self, rows: &[[f32; 4]]) -> Tex {
        let half: Vec<f16> = rows.iter().flatten().map(|v| f16::from_f32(*v)).collect();
        let t = make(&self.device, rows.len() as u32, 1, WORK, wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING);
        write(&self.queue, &t, bytemuck::cast_slice(&half), rows.len() as u32, 1, 8);
        let view = t.create_view(&Default::default());
        Tex(Arc::new(Inner { texture: t, view, pool: None }))
    }
    pub fn upload_lut(&self, size: u32, rgba: &[f32]) -> wgpu::TextureView {
        upload3(&self.device, &self.queue, size, rgba)
    }

    fn pipeline(&self, entry: &str, bytes: bool) -> wgpu::RenderPipeline {
        self.pipelines
            .lock()
            .entry((entry.into(), bytes))
            .or_insert_with(|| {
                let module = &self.modules.iter().find(|(p, _)| entry.starts_with(p)).expect("a known shader").1;
                self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(entry),
                    layout: Some(&self.pipeline_layout),
                    vertex: wgpu::VertexState { module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        targets: &[Some((if bytes { BYTE } else { WORK }).into())],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            })
            .clone()
    }

    fn draw(
        &self,
        enc: &mut wgpu::CommandEncoder,
        entry: &str,
        mut u: Uniforms,
        inputs: [Option<&Tex>; 3],
        lut: Option<&wgpu::TextureView>,
        view: &wgpu::TextureView,
        size: (u32, u32),
        bytes: bool,
    ) {
        u.size[0] = size.0 as f32;
        u.size[1] = size.1 as f32;
        if u.t[2] == 0.0 {
            u.t[2] = size.0 as f32 / size.1 as f32;
        }
        let buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&u),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let v = |i: usize| wgpu::BindingResource::TextureView(&inputs[i].unwrap_or(&self.blank).0.view);
        let e = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                e(0, buffer.as_entire_binding()),
                e(1, wgpu::BindingResource::Sampler(&self.sampler)),
                e(2, v(0)),
                e(3, v(1)),
                e(4, v(2)),
                e(5, wgpu::BindingResource::TextureView(lut.unwrap_or(&self.blank3))),
            ],
        });
        let pipeline = self.pipeline(entry, bytes);
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(entry),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Runs one full-screen shader into a new texture.
    pub fn pass(&self, enc: &mut wgpu::CommandEncoder, entry: &str, u: Uniforms, inputs: [Option<&Tex>; 3], w: u32, h: u32) -> Tex {
        self.pass_lut(enc, entry, u, inputs, None, w, h)
    }
    pub fn pass_lut(
        &self,
        enc: &mut wgpu::CommandEncoder,
        entry: &str,
        u: Uniforms,
        inputs: [Option<&Tex>; 3],
        lut: Option<&wgpu::TextureView>,
        w: u32,
        h: u32,
    ) -> Tex {
        let out = self.target(w, h);
        self.draw(enc, entry, u, inputs, lut, &out.0.view, (out.w(), out.h()), false);
        out
    }

    /// Finishes the frame and begins to copy it to memory. `straight` divides by alpha, as video files expect.
    pub fn submit(self: &Arc<Self>, mut enc: wgpu::CommandEncoder, tex: &Tex, straight: bool) -> Readback {
        let (w, h) = (tex.w(), tex.h());
        let out = make(&self.device, w, h, BYTE, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        self.draw(
            &mut enc,
            "fs_final",
            Uniforms::with(&[straight as u8 as f32]),
            [Some(tex), None, None],
            None,
            &out.create_view(&Default::default()),
            (w, h),
            true,
        );
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: row as u64 * h as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            out.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            out.size(),
        );
        let index = self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |r| drop(tx.send(r)));
        Readback { gpu: self.clone(), buffer, row, w, h, index, rx }
    }
}

pub struct Readback {
    gpu: Arc<Gpu>,
    buffer: wgpu::Buffer,
    row: u32,
    pub w: u32,
    pub h: u32,
    index: Option<wgpu::SubmissionIndex>,
    rx: std::sync::mpsc::Receiver<std::result::Result<(), wgpu::BufferAsyncError>>,
}
impl Readback {
    /// Waits for the picture and appends its RGBA rows to `out`.
    pub fn read_into(self, out: &mut Vec<u8>) -> Result<()> {
        let e = |m: String| Error::Gpu(m);
        // Without an index the work never started.
        let index = self.index.ok_or_else(|| e(self.gpu.errors.lock().take().unwrap_or_else(|| "The graphics device was lost.".into())))?;
        self.gpu
            .device
            .poll(wgpu::PollType::Wait { submission_index: Some(index), timeout: Some(std::time::Duration::from_secs(60)) })
            .map_err(|x| e(x.to_string()))?;
        self.rx.recv().map_err(|_| e("The graphics device was lost.".into()))?.map_err(|x| e(x.to_string()))?;
        if let Some(x) = self.gpu.errors.lock().take() {
            return Err(e(x));
        }
        let view = self.buffer.get_mapped_range(..).map_err(|x| e(x.to_string()))?;
        out.reserve(self.w as usize * self.h as usize * 4);
        for r in view.chunks_exact(self.row as usize) {
            out.extend_from_slice(&r[..self.w as usize * 4]);
        }
        Ok(())
    }
}

fn make(d: &wgpu::Device, w: u32, h: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
    d.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}
fn write(q: &wgpu::Queue, t: &wgpu::Texture, data: &[u8], w: u32, h: u32, texel: u32) {
    q.write_texture(
        t.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * texel), rows_per_image: Some(h) },
        t.size(),
    );
}
fn upload(d: &wgpu::Device, q: &wgpu::Queue, w: u32, h: u32, data: &[u8]) -> Tex {
    let t = make(d, w, h, BYTE, wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING);
    write(q, &t, data, w, h, 4);
    let view = t.create_view(&Default::default());
    Tex(Arc::new(Inner { texture: t, view, pool: None }))
}
fn upload3(d: &wgpu::Device, q: &wgpu::Queue, n: u32, rgba: &[f32]) -> wgpu::TextureView {
    let half: Vec<f16> = rgba.iter().map(|v| f16::from_f32(*v)).collect();
    let t = d.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: n, height: n, depth_or_array_layers: n },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: WORK,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    write(q, &t, bytemuck::cast_slice(&half), n, n, 8);
    t.create_view(&Default::default())
}
