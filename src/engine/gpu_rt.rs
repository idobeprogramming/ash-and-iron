//! Real-time Vulkan / OpenGL GPU Compute Ray Tracing engine (`wgpu 24`) +
//! direct-to-swapchain GPU ASCII font renderer with zero per-frame CPU readback.

use crate::engine::font8x16::{build_atlas_r8, ATLAS_H, ATLAS_W, GLYPH_H, GLYPH_W};
use crate::engine::particles3d::ParticleSystem3D;
use crate::engine::raytracer::{BvhNode, GpuTri, RtConfig, RtMode, RtQuality, RtScene, RtStats};
use crate::engine::renderer3d::{PointLight, RenderEnv, Renderer3D, MAX_WATER_RIPPLES};
use crate::engine::terminal::{Cell, Rgb, TerminalBuffer};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread;
use std::time::Instant;
use wgpu::util::DeviceExt;

const MAX_GPU_LIGHTS: usize = 128;
const INITIAL_DYN_NODES_CAP: usize = 8192;
const INITIAL_DYN_TRIS_CAP: usize = 16384;

/// Sentinel flags packed into `GpuCell::flags` for zero-readback GPU overlay compositing.
pub const OVERLAY_FLAG_BOLD: u32 = 1 << 0;
pub const OVERLAY_FLAG_DIM: u32 = 1 << 1;
pub const OVERLAY_FLAG_DEPTH_PARTICLE: u32 = 1 << 2;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct GpuLight {
    pub pos_radius: [f32; 4],
    pub col_intensity: [f32; 4],
    pub ignore_mask: u32,
    pub _pad: [u32; 3],
}

const _: () = assert!(std::mem::size_of::<GpuLight>() == 48);

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct GpuCell {
    pub ch: u32,
    pub fg_packed: u32,
    pub bg_packed: u32,
    pub flags: u32,
}

const _: () = assert!(std::mem::size_of::<GpuCell>() == 16);

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
struct GpuFrameUniforms {
    cam_pos_fov: [f32; 4],
    cam_right_aspect: [f32; 4],
    cam_up_time: [f32; 4],
    cam_fwd_fog: [f32; 4],
    ambient_rgb_str: [f32; 4],
    fog_rgb_outdoor: [f32; 4],
    flash_rgb_str: [f32; 4],
    grid_dims: [u32; 4],      // cols, rows, rt_mode (0/1/2), rt_quality (0/1/2)
    scene_counts: [u32; 4],   // static_node_count, dyn_node_count, active_mask, light_count
    dyn_offsets: [u32; 4],    // dyn_node_base, dyn_tri_base, count_stats, ripple_count
    water_ripples: [[f32; 4]; MAX_WATER_RIPPLES],
}

const _: () = assert!(std::mem::size_of::<GpuFrameUniforms>() == 416);

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
struct PresentUniforms {
    grid_cols: u32,
    grid_rows: u32,
    cell_w: u32,
    cell_h: u32,
    origin_x: u32,
    origin_y: u32,
    glyph_wh: u32,      // low 16 = glyph_w, high 16 = glyph_h
    surface_flags: u32, // bit 0 = is_srgb_surface
}

const _: () = assert!(std::mem::size_of::<PresentUniforms>() == 32);

#[inline]
pub fn pack_rgb(c: Rgb) -> u32 {
    (c.r as u32) | ((c.g as u32) << 8) | ((c.b as u32) << 16)
}

#[inline]
pub fn unpack_rgb(p: u32) -> Rgb {
    Rgb::new((p & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, ((p >> 16) & 0xFF) as u8)
}

/// Zero-dependency synchronous executor for `wgpu` initialization & buffer mapping futures.
pub fn block_on<F: Future>(fut: F) -> F::Output {
    struct ThreadWaker(thread::Thread);
    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }

    let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut fut = Box::pin(fut);
    loop {
        match Pin::as_mut(&mut fut).poll(&mut cx) {
            Poll::Ready(val) => return val,
            Poll::Pending => thread::park(),
        }
    }
}

/// Describes the active GPU hardware adapter for HUD/title display.
#[derive(Debug, Clone)]
pub struct GpuAdapterSummary {
    pub name: String,
    pub backend: String,
    pub is_hardware: bool,
}

pub struct GpuRayTracer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_info: GpuAdapterSummary,

    // Compute pipelines (Primary + Shading/RT)
    compute_bgl: wgpu::BindGroupLayout,
    primary_pipeline: wgpu::ComputePipeline,
    shade_pipeline: wgpu::ComputePipeline,

    // Optional swapchain fullscreen ASCII render pipeline
    present_bgl: wgpu::BindGroupLayout,
    present_pipeline: Option<wgpu::RenderPipeline>,
    present_format: Option<wgpu::TextureFormat>,
    present_uniform_buf: wgpu::Buffer,
    _font_tex: wgpu::Texture,
    font_view: wgpu::TextureView,
    font_sampler: wgpu::Sampler,

    // Geometry storage buffers (Static packed at 0.., Dynamic updated at dyn_*_base..)
    static_node_count: u32,
    dyn_node_base: u32,
    dyn_node_cap: usize,
    bvh_node_buf: wgpu::Buffer,

    dyn_tri_base: u32,
    dyn_tri_cap: usize,
    tri_buf: wgpu::Buffer,

    // Dynamic per-frame uniforms, lights, G-buffer, output cells, overlay cells, stats
    frame_uniform_buf: wgpu::Buffer,
    light_buf: wgpu::Buffer,
    grid_cols: usize,
    grid_rows: usize,
    gbuf_buf: wgpu::Buffer,
    out_cells_buf: wgpu::Buffer,
    overlay_cells_buf: wgpu::Buffer,
    stats_buf: wgpu::Buffer,
    readback_cells_buf: wgpu::Buffer,
    readback_stats_buf: wgpu::Buffer,

    compute_bg: wgpu::BindGroup,
    present_bg: wgpu::BindGroup,

    // Reusable CPU staging scratches (zero per-frame allocations)
    dyn_tris_scratch: Vec<GpuTri>,
    lights_scratch: Vec<GpuLight>,
    overlay_scratch: Vec<GpuCell>,
}

impl GpuRayTracer {
    /// Initializes a GPU Compute Ray Tracer using an existing `wgpu::Instance` and optional
    /// compatible `Surface` (for native GPU ASCII window mode).
    /// Returns `Err` cleanly if no hardware GPU adapter is available so callers can fall back to CPU.
    pub fn new(
        instance: &wgpu::Instance,
        compatible_surface: Option<&wgpu::Surface<'_>>,
        surface_format: Option<wgpu::TextureFormat>,
        scene: &RtScene,
        init_cols: usize,
        init_rows: usize,
    ) -> Result<(Self, wgpu::Adapter), String> {
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface,
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "No compatible GPU adapter found".to_string())?;

        let raw_info = adapter.get_info();
        let is_hardware = !matches!(raw_info.device_type, wgpu::DeviceType::Cpu);
        if !is_hardware && compatible_surface.is_none() {
            return Err(format!(
                "Only CPU software adapter ({}) found; falling back to native CPU ray tracer",
                raw_info.name
            ));
        }

        let adapter_info = GpuAdapterSummary {
            name: raw_info.name.clone(),
            backend: format!("{:?}", raw_info.backend),
            is_hardware,
        };

        let limits = wgpu::Limits::default().using_resolution(adapter.limits());
        let (device, queue) = block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("ash_and_iron_gpu_device"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| format!("Failed to open GPU device: {}", e))?;

        let rt_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ash_and_iron_rt_compute_wgsl"),
            source: wgpu::ShaderSource::Wgsl(RT_COMPUTE_WGSL.into()),
        });

        let compute_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rt_compute_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::COMPUTE),
                bgl_storage(1, wgpu::ShaderStages::COMPUTE, true),
                bgl_storage(2, wgpu::ShaderStages::COMPUTE, true),
                bgl_storage(3, wgpu::ShaderStages::COMPUTE, true),
                bgl_storage(4, wgpu::ShaderStages::COMPUTE, false),
                bgl_storage(5, wgpu::ShaderStages::COMPUTE, false),
                bgl_storage(6, wgpu::ShaderStages::COMPUTE, false),
            ],
        });

        let compute_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rt_compute_layout"),
            bind_group_layouts: &[&compute_bgl],
            push_constant_ranges: &[],
        });

        let primary_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("rt_primary_pipeline"),
            layout: Some(&compute_layout),
            module: &rt_module,
            entry_point: Some("cs_primary"),
            compilation_options: Default::default(),
            cache: None,
        });

        let shade_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("rt_shade_pipeline"),
            layout: Some(&compute_layout),
            module: &rt_module,
            entry_point: Some("cs_shade"),
            compilation_options: Default::default(),
            cache: None,
        });

        // Embedded 8x16 ASCII bitmap font texture (768x16 R8Unorm)
        let atlas_bytes = build_atlas_r8();
        let font_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ascii_font_8x16_atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_W,
                height: ATLAS_H,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &font_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas_bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_W),
                rows_per_image: Some(ATLAS_H),
            },
            wgpu::Extent3d {
                width: ATLAS_W,
                height: ATLAS_H,
                depth_or_array_layers: 1,
            },
        );
        let font_view = font_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let font_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ascii_font_nearest_sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let present_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ascii_present_bgl"),
            entries: &[
                bgl_uniform(0, wgpu::ShaderStages::FRAGMENT),
                bgl_storage(1, wgpu::ShaderStages::FRAGMENT, true),
                bgl_storage(2, wgpu::ShaderStages::FRAGMENT, true),
                bgl_storage(3, wgpu::ShaderStages::FRAGMENT, true),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
            ],
        });

        let present_pipeline = surface_format.map(|fmt| {
            create_present_pipeline(&device, &present_bgl, fmt)
        });

        // Upload static SAH BVH + static triangles ONCE at startup into VRAM
        let static_nodes = scene.static_nodes();
        let static_tris = scene.build_static_gpu_tris();
        let static_node_count = static_nodes.len() as u32;
        let static_tri_count = static_tris.len() as u32;
        let dyn_node_base = static_node_count.max(1);
        let dyn_tri_base = static_tri_count.max(1);
        let dyn_node_cap = INITIAL_DYN_NODES_CAP;
        let dyn_tri_cap = INITIAL_DYN_TRIS_CAP;

        let mut all_nodes = vec![BvhNode::default(); dyn_node_base as usize + dyn_node_cap];
        if !static_nodes.is_empty() {
            all_nodes[..static_nodes.len()].copy_from_slice(static_nodes);
        }
        let bvh_node_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rt_bvh_nodes_buf"),
            contents: bytemuck::cast_slice(&all_nodes),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let mut all_tris = vec![GpuTri::default(); dyn_tri_base as usize + dyn_tri_cap];
        if !static_tris.is_empty() {
            all_tris[..static_tris.len()].copy_from_slice(&static_tris);
        }
        let tri_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rt_tris_buf"),
            contents: bytemuck::cast_slice(&all_tris),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let frame_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rt_frame_uniforms"),
            contents: bytemuck::bytes_of(&GpuFrameUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let present_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ascii_present_uniforms"),
            contents: bytemuck::bytes_of(&PresentUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let light_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rt_lights_buf"),
            size: (MAX_GPU_LIGHTS * std::mem::size_of::<GpuLight>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let stats_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rt_stats_buf"),
            size: 16,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback_stats_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rt_stats_readback"),
            size: 16,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let cols = init_cols.max(16);
        let rows = init_rows.max(8);
        let (gbuf_buf, out_cells_buf, overlay_cells_buf, readback_cells_buf) =
            create_grid_buffers(&device, cols, rows);

        let compute_bg = make_compute_bg(
            &device,
            &compute_bgl,
            &frame_uniform_buf,
            &bvh_node_buf,
            &tri_buf,
            &light_buf,
            &gbuf_buf,
            &out_cells_buf,
            &stats_buf,
        );
        let present_bg = make_present_bg(
            &device,
            &present_bgl,
            &present_uniform_buf,
            &out_cells_buf,
            &overlay_cells_buf,
            &gbuf_buf,
            &font_view,
            &font_sampler,
        );

        let gpu = Self {
            device,
            queue,
            adapter_info,
            compute_bgl,
            primary_pipeline,
            shade_pipeline,
            present_bgl,
            present_pipeline,
            present_format: surface_format,
            present_uniform_buf,
            _font_tex: font_tex,
            font_view,
            font_sampler,
            static_node_count,
            dyn_node_base,
            dyn_node_cap,
            bvh_node_buf,
            dyn_tri_base,
            dyn_tri_cap,
            tri_buf,
            frame_uniform_buf,
            light_buf,
            grid_cols: cols,
            grid_rows: rows,
            gbuf_buf,
            out_cells_buf,
            overlay_cells_buf,
            stats_buf,
            readback_cells_buf,
            readback_stats_buf,
            compute_bg,
            present_bg,
            dyn_tris_scratch: Vec::with_capacity(4096),
            lights_scratch: Vec::with_capacity(MAX_GPU_LIGHTS),
            overlay_scratch: Vec::with_capacity(cols * rows),
        };
        Ok((gpu, adapter))
    }

    pub fn ensure_present_pipeline(&mut self, format: wgpu::TextureFormat) {
        if self.present_format == Some(format) && self.present_pipeline.is_some() {
            return;
        }
        self.present_pipeline = Some(create_present_pipeline(&self.device, &self.present_bgl, format));
        self.present_format = Some(format);
    }

    pub fn resize_grid(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(16);
        let rows = rows.max(8);
        if self.grid_cols == cols && self.grid_rows == rows {
            return;
        }
        self.grid_cols = cols;
        self.grid_rows = rows;
        let (gbuf_buf, out_cells_buf, overlay_cells_buf, readback_cells_buf) =
            create_grid_buffers(&self.device, cols, rows);
        self.gbuf_buf = gbuf_buf;
        self.out_cells_buf = out_cells_buf;
        self.overlay_cells_buf = overlay_cells_buf;
        self.readback_cells_buf = readback_cells_buf;
        self.rebuild_bind_groups();
    }

    fn rebuild_bind_groups(&mut self) {
        self.compute_bg = make_compute_bg(
            &self.device,
            &self.compute_bgl,
            &self.frame_uniform_buf,
            &self.bvh_node_buf,
            &self.tri_buf,
            &self.light_buf,
            &self.gbuf_buf,
            &self.out_cells_buf,
            &self.stats_buf,
        );
        self.present_bg = make_present_bg(
            &self.device,
            &self.present_bgl,
            &self.present_uniform_buf,
            &self.out_cells_buf,
            &self.overlay_cells_buf,
            &self.gbuf_buf,
            &self.font_view,
            &self.font_sampler,
        );
    }

    /// Uploads dynamic BVH, lights, and camera uniforms, then encodes the 2 GPU RT compute passes.
    fn encode_rt_passes(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        scene: &RtScene,
        cam_pos: Vec3,
        cam_target: Vec3,
        fov_y_rad: f32,
        lights: &[PointLight],
        env: &RenderEnv,
        cfg: &RtConfig,
        count_stats: bool,
    ) {
        // Upload dynamic BVH nodes & triangles (growing capacity cleanly if ever exceeded)
        let dyn_nodes = scene.dyn_nodes();
        scene.write_dyn_gpu_tris(&mut self.dyn_tris_scratch);

        let mut rebuilt_geo = false;
        if dyn_nodes.len() > self.dyn_node_cap {
            self.dyn_node_cap = (dyn_nodes.len() * 2).max(INITIAL_DYN_NODES_CAP);
            let mut all_nodes =
                vec![BvhNode::default(); self.dyn_node_base as usize + self.dyn_node_cap];
            let sn = scene.static_nodes();
            if !sn.is_empty() {
                all_nodes[..sn.len()].copy_from_slice(sn);
            }
            self.bvh_node_buf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("rt_bvh_nodes_buf"),
                    contents: bytemuck::cast_slice(&all_nodes),
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                });
            rebuilt_geo = true;
        }
        if self.dyn_tris_scratch.len() > self.dyn_tri_cap {
            self.dyn_tri_cap = (self.dyn_tris_scratch.len() * 2).max(INITIAL_DYN_TRIS_CAP);
            let mut all_tris =
                vec![GpuTri::default(); self.dyn_tri_base as usize + self.dyn_tri_cap];
            let st = scene.build_static_gpu_tris();
            if !st.is_empty() {
                all_tris[..st.len()].copy_from_slice(&st);
            }
            self.tri_buf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("rt_tris_buf"),
                    contents: bytemuck::cast_slice(&all_tris),
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                });
            rebuilt_geo = true;
        }
        if rebuilt_geo {
            self.rebuild_bind_groups();
        }

        if !dyn_nodes.is_empty() {
            let byte_off = (self.dyn_node_base as u64) * (std::mem::size_of::<BvhNode>() as u64);
            self.queue
                .write_buffer(&self.bvh_node_buf, byte_off, bytemuck::cast_slice(dyn_nodes));
        }
        if !self.dyn_tris_scratch.is_empty() {
            let byte_off = (self.dyn_tri_base as u64) * (std::mem::size_of::<GpuTri>() as u64);
            self.queue.write_buffer(
                &self.tri_buf,
                byte_off,
                bytemuck::cast_slice(&self.dyn_tris_scratch),
            );
        }

        // Smart distance + intensity light culling so large 19-zone open worlds with 250+ torches
        // always upload the most relevant <= MAX_GPU_LIGHTS lights (preserving player belt lantern first).
        self.lights_scratch.clear();
        let mut ranked: Vec<(f32, &PointLight)> = lights
            .iter()
            .filter_map(|l| {
                if l.intensity <= 0.01 || l.radius <= 0.2 {
                    return None;
                }
                let max_d = 220.0 + l.radius;
                let d2 = (l.pos - cam_pos).length_squared();
                if d2 >= max_d * max_d {
                    return None;
                }
                let priority = if l.shadow_ignore_mask != 0 {
                    1e9
                } else {
                    (l.intensity * l.radius) / (d2 + 4.0)
                };
                Some((priority, l))
            })
            .collect();
        if ranked.len() > MAX_GPU_LIGHTS {
            ranked.select_nth_unstable_by(MAX_GPU_LIGHTS, |a, b| {
                b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal)
            });
            ranked.truncate(MAX_GPU_LIGHTS);
        }
        for (_, l) in ranked {
            self.lights_scratch.push(GpuLight {
                pos_radius: [l.pos.x, l.pos.y, l.pos.z, l.radius],
                col_intensity: [
                    l.color.r as f32 / 255.0,
                    l.color.g as f32 / 255.0,
                    l.color.b as f32 / 255.0,
                    l.intensity,
                ],
                ignore_mask: l.shadow_ignore_mask,
                _pad: [0; 3],
            });
        }
        if !self.lights_scratch.is_empty() {
            self.queue
                .write_buffer(&self.light_buf, 0, bytemuck::cast_slice(&self.lights_scratch));
        }

        // Camera basis matching Mat4::look_at_rh(cam_pos, cam_target, Vec3::Y)
        let view = Mat4::look_at_rh(cam_pos, cam_target, Vec3::Y);
        let inv_rot = glam::Mat3::from_mat4(view).transpose();
        let right = inv_rot.x_axis;
        let up = inv_rot.y_axis;
        let forward = -inv_rot.z_axis;
        let tan_half = (fov_y_rad * 0.5).tan().max(0.1);

        let rt_mode_u32 = match cfg.mode {
            RtMode::Off => 0,
            RtMode::Hybrid => 1,
            RtMode::Full => 2,
        };
        let rt_qual_u32 = match cfg.quality {
            RtQuality::Low => 0,
            RtQuality::Medium => 1,
            RtQuality::High => 2,
        };

        let mut ripple_arr = [[0.0f32; 4]; MAX_WATER_RIPPLES];
        let ripple_cnt = (env.water_ripple_count as usize).min(MAX_WATER_RIPPLES);
        for i in 0..ripple_cnt {
            let r = env.water_ripples[i];
            ripple_arr[i] = [r.pos_x, r.pos_z, r.start_time, r.amp];
        }

        let uniforms = GpuFrameUniforms {
            cam_pos_fov: [cam_pos.x, cam_pos.y, cam_pos.z, tan_half],
            cam_right_aspect: [right.x, right.y, right.z, 0.52],
            cam_up_time: [up.x, up.y, up.z, env.time],
            cam_fwd_fog: [forward.x, forward.y, forward.z, env.fog_density],
            ambient_rgb_str: [
                env.ambient_color.r as f32 / 255.0 * env.ambient,
                env.ambient_color.g as f32 / 255.0 * env.ambient,
                env.ambient_color.b as f32 / 255.0 * env.ambient,
                env.ambient,
            ],
            fog_rgb_outdoor: [
                env.fog_color.r as f32,
                env.fog_color.g as f32,
                env.fog_color.b as f32,
                env.effective_outdoor(),
            ],
            flash_rgb_str: [
                env.flash_tint.r as f32,
                env.flash_tint.g as f32,
                env.flash_tint.b as f32,
                env.flash_strength,
            ],
            grid_dims: [
                self.grid_cols as u32,
                self.grid_rows as u32,
                rt_mode_u32,
                rt_qual_u32,
            ],
            scene_counts: [
                self.static_node_count,
                dyn_nodes.len() as u32,
                scene.active_mask(),
                self.lights_scratch.len() as u32,
            ],
            dyn_offsets: [
                self.dyn_node_base,
                self.dyn_tri_base,
                if count_stats { 1 } else { 0 },
                ripple_cnt as u32,
            ],
            water_ripples: ripple_arr,
        };
        self.queue
            .write_buffer(&self.frame_uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        if count_stats {
            let zeros = [0u32; 4];
            self.queue
                .write_buffer(&self.stats_buf, 0, bytemuck::cast_slice(&zeros));
        }

        let wg_x = (self.grid_cols as u32).div_ceil(8);
        let wg_y = (self.grid_rows as u32).div_ceil(8);

        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("rt_primary_pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.primary_pipeline);
            pass.set_bind_group(0, &self.compute_bg, &[]);
            pass.dispatch_workgroups(wg_x, wg_y, 1);
        }
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("rt_shade_pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.shade_pipeline);
            pass.set_bind_group(0, &self.compute_bg, &[]);
            pass.dispatch_workgroups(wg_x, wg_y, 1);
        }
    }

    /// Zero-readback GPU frame: runs GPU RT compute passes + renders crisp ASCII + overlays
    /// directly onto `target_view` in the native window swapchain!
    #[allow(clippy::too_many_arguments)]
    pub fn render_to_surface(
        &mut self,
        target_view: &wgpu::TextureView,
        win_w: u32,
        win_h: u32,
        cell_w: u32,
        cell_h: u32,
        scene: &RtScene,
        cam_pos: Vec3,
        cam_target: Vec3,
        fov_y_rad: f32,
        lights: &[PointLight],
        particles: &ParticleSystem3D,
        renderer_proj: &Renderer3D,
        overlay_term: &TerminalBuffer,
        menu_dim_alpha: Option<f32>,
        env: &RenderEnv,
        cfg: &RtConfig,
    ) {
        let cols = self.grid_cols;
        let rows = self.grid_rows;
        let total = cols * rows;
        self.overlay_scratch.resize(total, GpuCell::default());

        // Pack HUD + menu overlays (opaque) & dim mask into overlay_scratch
        let dim_byte = menu_dim_alpha
            .map(|a| (a.clamp(0.0, 1.0) * 255.0).round() as u32)
            .unwrap_or(0);
        let dim_flags = if dim_byte > 0 {
            OVERLAY_FLAG_DIM | (dim_byte << 8)
        } else {
            0
        };

        let ov_w = overlay_term.width.min(cols);
        let ov_h = overlay_term.height.min(rows);
        for y in 0..rows {
            let dst_row = y * cols;
            if y < ov_h {
                let src_row = y * overlay_term.width;
                for x in 0..cols {
                    if x < ov_w {
                        let c = overlay_term.back[src_row + x];
                        if c.ch != '\0' {
                            let code = c.ch as u32;
                            self.overlay_scratch[dst_row + x] = GpuCell {
                                ch: if (32..=127).contains(&code) { code } else { 32 },
                                fg_packed: pack_rgb(c.fg),
                                bg_packed: pack_rgb(c.bg),
                                flags: if c.bold { OVERLAY_FLAG_BOLD } else { 0 },
                            };
                        } else {
                            self.overlay_scratch[dst_row + x] = GpuCell {
                                ch: 0,
                                fg_packed: 0,
                                bg_packed: 0,
                                flags: dim_flags,
                            };
                        }
                    } else {
                        self.overlay_scratch[dst_row + x] = GpuCell {
                            ch: 0,
                            fg_packed: 0,
                            bg_packed: 0,
                            flags: dim_flags,
                        };
                    }
                }
            } else {
                for x in 0..cols {
                    self.overlay_scratch[dst_row + x] = GpuCell {
                        ch: 0,
                        fg_packed: 0,
                        bg_packed: 0,
                        flags: dim_flags,
                    };
                }
            }
        }

        // Project 3D decals & particles into overlay_scratch with quantized depth for GPU depth-test
        for d in &particles.decals {
            if let Some((sx, sy, depth)) = renderer_proj.project_world_point(d.pos) {
                if sx < cols && sy < rows {
                    let idx = sy * cols + sx;
                    if self.overlay_scratch[idx].ch == 0 {
                        let fog_t = (1.0 - (-depth * env.fog_density).exp()).clamp(0.0, 1.0);
                        if fog_t < 0.85 {
                            let col = d.color.lerp(env.fog_color, fog_t);
                            let qd = ((depth * 100.0).clamp(0.0, 65535.0) as u32) << 16;
                            let code = d.ch as u32;
                            self.overlay_scratch[idx] = GpuCell {
                                ch: if (32..=127).contains(&code) { code } else { 46 },
                                fg_packed: pack_rgb(col),
                                bg_packed: 0,
                                flags: OVERLAY_FLAG_DEPTH_PARTICLE | qd | dim_flags,
                            };
                        }
                    }
                }
            }
        }
        for p in &particles.particles {
            if let Some((sx, sy, depth)) = renderer_proj.project_world_point(p.pos) {
                if sx < cols && sy < rows {
                    let idx = sy * cols + sx;
                    let cur = self.overlay_scratch[idx];
                    let can_write = cur.ch == 0 || (cur.flags & OVERLAY_FLAG_DEPTH_PARTICLE) != 0;
                    if can_write {
                        let life_ratio = (p.life / p.max_life.max(0.01)).clamp(0.0, 1.0);
                        let fog_t = if p.emissive {
                            (1.0 - (-depth * env.fog_density * 0.4).exp()).clamp(0.0, 0.75)
                        } else {
                            (1.0 - (-depth * env.fog_density).exp()).clamp(0.0, 1.0)
                        };
                        let col = p.color.scale(0.45 + 0.55 * life_ratio).lerp(env.fog_color, fog_t);
                        let qd = ((depth * 100.0).clamp(0.0, 65535.0) as u32) << 16;
                        let code = p.ch as u32;
                        let bold = if p.emissive { OVERLAY_FLAG_BOLD } else { 0 };
                        self.overlay_scratch[idx] = GpuCell {
                            ch: if (32..=127).contains(&code) { code } else { 42 },
                            fg_packed: pack_rgb(col),
                            bg_packed: 0,
                            flags: OVERLAY_FLAG_DEPTH_PARTICLE | bold | qd | dim_flags,
                        };
                    }
                }
            }
        }

        self.queue.write_buffer(
            &self.overlay_cells_buf,
            0,
            bytemuck::cast_slice(&self.overlay_scratch),
        );

        let grid_px_w = (cols as u32) * cell_w;
        let grid_px_h = (rows as u32) * cell_h;
        let origin_x = win_w.saturating_sub(grid_px_w) / 2;
        let origin_y = win_h.saturating_sub(grid_px_h) / 2;
        let is_srgb = self
            .present_format
            .map(|f| f.is_srgb())
            .unwrap_or(true);
        let pu = PresentUniforms {
            grid_cols: cols as u32,
            grid_rows: rows as u32,
            cell_w: cell_w.max(1),
            cell_h: cell_h.max(1),
            origin_x,
            origin_y,
            glyph_wh: (GLYPH_W & 0xFFFF) | ((GLYPH_H & 0xFFFF) << 16),
            surface_flags: if is_srgb { 1 } else { 0 },
        };
        self.queue
            .write_buffer(&self.present_uniform_buf, 0, bytemuck::bytes_of(&pu));

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("gpu_rt_frame_encoder"),
            });

        self.encode_rt_passes(
            &mut encoder,
            scene,
            cam_pos,
            cam_target,
            fov_y_rad,
            lights,
            env,
            cfg,
            false,
        );

        if let Some(ref pipeline) = self.present_pipeline {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ascii_present_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.015,
                            g: 0.015,
                            b: 0.025,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            rpass.set_pipeline(pipeline);
            rpass.set_bind_group(0, &self.present_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        self.queue.submit(Some(encoder.finish()));
    }

    /// Runs GPU RT compute passes and reads back shaded ASCII cells into `TerminalBuffer`
    /// (used for `--terminal` GPU mode and headless GPU verification).
    #[allow(clippy::too_many_arguments)]
    pub fn render_to_terminal(
        &mut self,
        scene: &RtScene,
        cam_pos: Vec3,
        cam_target: Vec3,
        fov_y_rad: f32,
        lights: &[PointLight],
        env: &RenderEnv,
        cfg: &RtConfig,
        term: &mut TerminalBuffer,
    ) -> RtStats {
        let t0 = Instant::now();
        self.resize_grid(term.width, term.height);

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("gpu_rt_readback_encoder"),
            });

        self.encode_rt_passes(
            &mut encoder,
            scene,
            cam_pos,
            cam_target,
            fov_y_rad,
            lights,
            env,
            cfg,
            true,
        );

        let cell_bytes = (self.grid_cols * self.grid_rows * std::mem::size_of::<GpuCell>()) as u64;
        encoder.copy_buffer_to_buffer(&self.out_cells_buf, 0, &self.readback_cells_buf, 0, cell_bytes);
        encoder.copy_buffer_to_buffer(&self.stats_buf, 0, &self.readback_stats_buf, 0, 16);
        self.queue.submit(Some(encoder.finish()));

        // Map cells & stats synchronously
        let c_slice = self.readback_cells_buf.slice(..);
        let s_slice = self.readback_stats_buf.slice(..);
        let (tx1, rx1) = std::sync::mpsc::channel();
        let (tx2, rx2) = std::sync::mpsc::channel();
        c_slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx1.send(r);
        });
        s_slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx2.send(r);
        });
        self.device.poll(wgpu::Maintain::Wait);

        let mut stats = RtStats::default();
        if rx1.recv().ok().and_then(Result::ok).is_some() {
            let view = c_slice.get_mapped_range();
            let cells: &[GpuCell] = bytemuck::cast_slice(&view);
            let count = cells.len().min(term.back.len());
            for i in 0..count {
                let g = cells[i];
                let ch = char::from_u32(g.ch).unwrap_or(' ');
                term.back[i] = Cell {
                    ch,
                    fg: unpack_rgb(g.fg_packed),
                    bg: unpack_rgb(g.bg_packed),
                    bold: (g.flags & OVERLAY_FLAG_BOLD) != 0,
                };
            }
            drop(view);
        }
        self.readback_cells_buf.unmap();

        if rx2.recv().ok().and_then(Result::ok).is_some() {
            let view = s_slice.get_mapped_range();
            let raw: &[u32] = bytemuck::cast_slice(&view);
            if raw.len() >= 4 {
                stats.primary_rays = raw[0] as u64;
                stats.shadow_rays = raw[1] as u64;
                stats.reflection_rays = raw[2] as u64;
                stats.ao_rays = raw[3] as u64;
            }
            drop(view);
        }
        self.readback_stats_buf.unmap();

        stats.rt_ms = t0.elapsed().as_secs_f32() * 1000.0;
        stats
    }
}

fn bgl_uniform(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn bgl_storage(
    binding: u32,
    visibility: wgpu::ShaderStages,
    read_only: bool,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn create_grid_buffers(
    device: &wgpu::Device,
    cols: usize,
    rows: usize,
) -> (wgpu::Buffer, wgpu::Buffer, wgpu::Buffer, wgpu::Buffer) {
    let n = (cols * rows).max(1) as u64;
    let gbuf_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rt_gbuf"),
        size: n * 48, // 3 x vec4<f32> per cell
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let out_cells_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rt_out_cells"),
        size: n * 16,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let overlay_cells_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ascii_overlay_cells"),
        size: n * 16,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let readback_cells_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rt_readback_cells"),
        size: n * 16,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    (gbuf_buf, out_cells_buf, overlay_cells_buf, readback_cells_buf)
}

#[allow(clippy::too_many_arguments)]
fn make_compute_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    nodes: &wgpu::Buffer,
    tris: &wgpu::Buffer,
    lights: &wgpu::Buffer,
    gbuf: &wgpu::Buffer,
    out_cells: &wgpu::Buffer,
    stats: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rt_compute_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: nodes.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: tris.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: lights.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: gbuf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: out_cells.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 6, resource: stats.as_entire_binding() },
        ],
    })
}

#[allow(clippy::too_many_arguments)]
fn make_present_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    gpu_cells: &wgpu::Buffer,
    overlay_cells: &wgpu::Buffer,
    gbuf: &wgpu::Buffer,
    font_view: &wgpu::TextureView,
    font_sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ascii_present_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: gpu_cells.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: overlay_cells.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: gbuf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(font_view) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(font_sampler) },
        ],
    })
}

fn create_present_pipeline(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ascii_present_wgsl"),
        source: wgpu::ShaderSource::Wgsl(ASCII_PRESENT_WGSL.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ascii_present_layout"),
        bind_group_layouts: &[bgl],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ascii_present_pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

// ============================================================================
// WGSL Shader 1: Full-GPU BVH Ray Tracing (Primary + Shadows + Reflections + AO/GI + ASCII)
// ============================================================================
const RT_COMPUTE_WGSL: &str = r#"
const NEAR_Z: f32 = 0.18;
const FAR_Z: f32 = 450.0;
const T_MIN: f32 = 0.0001;
const PI: f32 = 3.14159265;
const TAU: f32 = 6.28318530;

const MAT_SKY: u32 = 0u;
const MAT_STONE: u32 = 1u;
const MAT_METAL: u32 = 2u;
const MAT_FOG_GATE: u32 = 6u;
const MAT_WEAPON_TRAIL: u32 = 7u;
const MAT_WET_STONE: u32 = 8u;
const MAT_ICE: u32 = 9u;
const MAT_WATER: u32 = 10u;
const MAT_SNOW: u32 = 11u;
const MAT_POLISHED_METAL: u32 = 12u;
const MAT_VOID: u32 = 13u;

const ASCII_RAMP: array<u32, 68> = array<u32, 68>(
    32u, 46u, 39u, 96u, 94u, 34u, 44u, 58u, 59u, 73u, 108u, 33u, 105u, 126u, 43u, 95u,
    45u, 63u, 93u, 91u, 125u, 123u, 49u, 41u, 40u, 124u, 47u, 116u, 102u, 106u, 114u, 120u,
    110u, 117u, 118u, 99u, 122u, 88u, 89u, 85u, 74u, 67u, 76u, 81u, 48u, 79u, 90u, 109u,
    119u, 113u, 112u, 100u, 98u, 107u, 104u, 97u, 111u, 42u, 35u, 77u, 87u, 38u, 56u, 37u,
    66u, 64u, 36u, 36u
);

const BAYER4: array<f32, 16> = array<f32, 16>(
    0.0, 8.0, 2.0, 10.0,
    12.0, 4.0, 14.0, 6.0,
    3.0, 11.0, 1.0, 9.0,
    15.0, 7.0, 13.0, 5.0
);

struct FrameUniforms {
    cam_pos_fov: vec4<f32>,
    cam_right_aspect: vec4<f32>,
    cam_up_time: vec4<f32>,
    cam_fwd_fog: vec4<f32>,
    ambient_rgb_str: vec4<f32>,
    fog_rgb_outdoor: vec4<f32>,
    flash_rgb_str: vec4<f32>,
    grid_dims: vec4<u32>,
    scene_counts: vec4<u32>,
    dyn_offsets: vec4<u32>,
    water_ripples: array<vec4<f32>, 16>,
};

struct BvhNode {
    min_x: f32, min_y: f32, min_z: f32, left_or_first: u32,
    max_x: f32, max_y: f32, max_z: f32, count: u32,
};

struct GpuTri {
    v0_x: f32, v0_y: f32, v0_z: f32, emissive: f32,
    e1_x: f32, e1_y: f32, e1_z: f32, color_packed: u32,
    e2_x: f32, e2_y: f32, e2_z: f32, flags: u32,
    n_x: f32, n_y: f32, n_z: f32, mask: u32,
};

struct GpuLight {
    pos_radius: vec4<f32>,
    col_intensity: vec4<f32>,
    ignore_mask: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
};

struct GbufPixel {
    pos_depth: vec4<f32>,
    norm_mat: vec4<f32>,
    albedo_em: vec4<f32>,
};

struct GpuCell {
    ch: u32,
    fg_packed: u32,
    bg_packed: u32,
    flags: u32,
};

struct HitRec {
    hit: bool,
    t: f32,
    pos: vec3<f32>,
    normal: vec3<f32>,
    color: vec3<f32>,
    emissive: f32,
    material: u32,
};

@group(0) @binding(0) var<uniform> u: FrameUniforms;
@group(0) @binding(1) var<storage, read> bvh_nodes: array<BvhNode>;
@group(0) @binding(2) var<storage, read> tris: array<GpuTri>;
@group(0) @binding(3) var<storage, read> lights: array<GpuLight>;
@group(0) @binding(4) var<storage, read_write> gbuf: array<GbufPixel>;
@group(0) @binding(5) var<storage, read_write> out_cells: array<GpuCell>;
@group(0) @binding(6) var<storage, read_write> ray_stats: array<atomic<u32>>;

fn safe_inv_dir(d: vec3<f32>) -> vec3<f32> {
    let ix = select(1e30, 1.0 / d.x, abs(d.x) > 1e-8);
    let iy = select(1e30, 1.0 / d.y, abs(d.y) > 1e-8);
    let iz = select(1e30, 1.0 / d.z, abs(d.z) > 1e-8);
    return vec3<f32>(ix, iy, iz);
}

fn intersect_aabb(origin: vec3<f32>, inv_dir: vec3<f32>, bmin: vec3<f32>, bmax: vec3<f32>, max_t: f32) -> f32 {
    let t0 = (bmin - origin) * inv_dir;
    let t1 = (bmax - origin) * inv_dir;
    let tmin_v = min(t0, t1);
    let tmax_v = max(t0, t1);
    let tmin = max(max(tmin_v.x, tmin_v.y), tmin_v.z);
    let tmax = min(min(tmax_v.x, tmax_v.y), tmax_v.z);
    if (tmax >= max(tmin, 0.0) && tmin < max_t) {
        return max(tmin, 0.0);
    }
    return 1e30;
}

fn unpack_color_f32(p: u32) -> vec3<f32> {
    return vec3<f32>(f32(p & 255u), f32((p >> 8u) & 255u), f32((p >> 16u) & 255u));
}

fn pack_rgb_u32(c: vec3<f32>) -> u32 {
    let r = u32(clamp(c.x, 0.0, 255.0));
    let g = u32(clamp(c.y, 0.0, 255.0));
    let b = u32(clamp(c.z, 0.0, 255.0));
    return r | (g << 8u) | (b << 16u);
}

fn any_hit_bvh(
    node_base: u32,
    tri_base: u32,
    active_mask: u32,
    origin: vec3<f32>,
    dir: vec3<f32>,
    inv_dir: vec3<f32>,
    max_t: f32
) -> bool {
    let root = bvh_nodes[node_base];
    if (intersect_aabb(origin, inv_dir, vec3<f32>(root.min_x, root.min_y, root.min_z), vec3<f32>(root.max_x, root.max_y, root.max_z), max_t) >= 1e29) {
        return false;
    }

    var stack: array<u32, 64>;
    stack[0] = 0u;
    var sp: u32 = 1u;

    while (sp > 0u) {
        sp = sp - 1u;
        let node = bvh_nodes[node_base + stack[sp]];
        if (node.count > 0u) {
            let start = tri_base + node.left_or_first;
            let end = start + node.count;
            for (var i = start; i < end; i = i + 1u) {
                let tri = tris[i];
                if ((tri.mask & active_mask) == 0u) { continue; }
                let mat = tri.flags & 255u;
                if (mat == MAT_FOG_GATE || mat == MAT_WEAPON_TRAIL || mat == MAT_WATER) { continue; }

                let e1 = vec3<f32>(tri.e1_x, tri.e1_y, tri.e1_z);
                let e2 = vec3<f32>(tri.e2_x, tri.e2_y, tri.e2_z);
                let pvec = cross(dir, e2);
                let det = dot(e1, pvec);
                let dbl = (tri.flags >> 8u) & 1u;
                if (dbl == 0u) {
                    if (det < 1e-7) { continue; }
                } else {
                    if (abs(det) < 1e-7) { continue; }
                }
                let inv_det = 1.0 / det;
                let tvec = origin - vec3<f32>(tri.v0_x, tri.v0_y, tri.v0_z);
                let u_b = dot(tvec, pvec) * inv_det;
                if (u_b < 0.0 || u_b > 1.0) { continue; }
                let qvec = cross(tvec, e1);
                let v_b = dot(dir, qvec) * inv_det;
                if (v_b < 0.0 || (u_b + v_b) > 1.0) { continue; }
                let t = dot(e2, qvec) * inv_det;
                if (t > T_MIN && t < max_t) {
                    return true;
                }
            }
        } else {
            let left = node.left_or_first;
            let right = left + 1u;
            let ln = bvh_nodes[node_base + left];
            let rn = bvh_nodes[node_base + right];
            if (intersect_aabb(origin, inv_dir, vec3<f32>(ln.min_x, ln.min_y, ln.min_z), vec3<f32>(ln.max_x, ln.max_y, ln.max_z), max_t) < 1e29 && sp < 64u) {
                stack[sp] = left;
                sp = sp + 1u;
            }
            if (intersect_aabb(origin, inv_dir, vec3<f32>(rn.min_x, rn.min_y, rn.min_z), vec3<f32>(rn.max_x, rn.max_y, rn.max_z), max_t) < 1e29 && sp < 64u) {
                stack[sp] = right;
                sp = sp + 1u;
            }
        }
    }
    return false;
}

fn scene_any_hit_masked(origin: vec3<f32>, dir: vec3<f32>, max_t: f32, ignore_dyn_mask: u32) -> bool {
    let inv_dir = safe_inv_dir(dir);
    if (u.scene_counts.x > 0u) {
        if (any_hit_bvh(0u, 0u, u.scene_counts.z, origin, dir, inv_dir, max_t)) {
            return true;
        }
    }
    let dyn_mask = ~ignore_dyn_mask;
    if (u.scene_counts.y > 0u && dyn_mask != 0u) {
        if (any_hit_bvh(u.dyn_offsets.x, u.dyn_offsets.y, dyn_mask, origin, dir, inv_dir, max_t)) {
            return true;
        }
    }
    return false;
}

fn closest_hit_bvh(
    node_base: u32,
    tri_base: u32,
    active_mask: u32,
    origin: vec3<f32>,
    dir: vec3<f32>,
    inv_dir: vec3<f32>,
    cur: HitRec
) -> HitRec {
    var best = cur;
    let root = bvh_nodes[node_base];
    let root_t = intersect_aabb(origin, inv_dir, vec3<f32>(root.min_x, root.min_y, root.min_z), vec3<f32>(root.max_x, root.max_y, root.max_z), best.t);
    if (root_t >= 1e29) {
        return best;
    }

    var s_idx: array<u32, 64>;
    var s_t: array<f32, 64>;
    s_idx[0] = 0u;
    s_t[0] = root_t;
    var sp: u32 = 1u;

    while (sp > 0u) {
        sp = sp - 1u;
        if (s_t[sp] >= best.t) { continue; }
        let node = bvh_nodes[node_base + s_idx[sp]];
        if (node.count > 0u) {
            let start = tri_base + node.left_or_first;
            let end = start + node.count;
            for (var i = start; i < end; i = i + 1u) {
                let tri = tris[i];
                if ((tri.mask & active_mask) == 0u) { continue; }

                let e1 = vec3<f32>(tri.e1_x, tri.e1_y, tri.e1_z);
                let e2 = vec3<f32>(tri.e2_x, tri.e2_y, tri.e2_z);
                let pvec = cross(dir, e2);
                let det = dot(e1, pvec);
                let dbl = (tri.flags >> 8u) & 1u;
                if (dbl == 0u) {
                    if (det < 1e-7) { continue; }
                } else {
                    if (abs(det) < 1e-7) { continue; }
                }
                let inv_det = 1.0 / det;
                let tvec = origin - vec3<f32>(tri.v0_x, tri.v0_y, tri.v0_z);
                let u_b = dot(tvec, pvec) * inv_det;
                if (u_b < 0.0 || u_b > 1.0) { continue; }
                let qvec = cross(tvec, e1);
                let v_b = dot(dir, qvec) * inv_det;
                if (v_b < 0.0 || (u_b + v_b) > 1.0) { continue; }
                let t = dot(e2, qvec) * inv_det;
                if (t > T_MIN && t < best.t) {
                    best.hit = true;
                    best.t = t;
                    best.pos = origin + dir * t;
                    var n = vec3<f32>(tri.n_x, tri.n_y, tri.n_z);
                    if (dbl != 0u && det < 0.0) { n = -n; }
                    best.normal = n;
                    best.color = unpack_color_f32(tri.color_packed);
                    best.emissive = tri.emissive;
                    best.material = tri.flags & 255u;
                }
            }
        } else {
            let left = node.left_or_first;
            let right = left + 1u;
            let ln = bvh_nodes[node_base + left];
            let rn = bvh_nodes[node_base + right];
            let lt = intersect_aabb(origin, inv_dir, vec3<f32>(ln.min_x, ln.min_y, ln.min_z), vec3<f32>(ln.max_x, ln.max_y, ln.max_z), best.t);
            let rt = intersect_aabb(origin, inv_dir, vec3<f32>(rn.min_x, rn.min_y, rn.min_z), vec3<f32>(rn.max_x, rn.max_y, rn.max_z), best.t);
            if (lt < 1e29 && rt < 1e29) {
                if (lt <= rt) {
                    if (sp < 64u) { s_idx[sp] = right; s_t[sp] = rt; sp = sp + 1u; }
                    if (sp < 64u) { s_idx[sp] = left; s_t[sp] = lt; sp = sp + 1u; }
                } else {
                    if (sp < 64u) { s_idx[sp] = left; s_t[sp] = lt; sp = sp + 1u; }
                    if (sp < 64u) { s_idx[sp] = right; s_t[sp] = rt; sp = sp + 1u; }
                }
            } else if (lt < 1e29 && sp < 64u) {
                s_idx[sp] = left; s_t[sp] = lt; sp = sp + 1u;
            } else if (rt < 1e29 && sp < 64u) {
                s_idx[sp] = right; s_t[sp] = rt; sp = sp + 1u;
            }
        }
    }
    return best;
}

fn scene_closest_hit(origin: vec3<f32>, dir: vec3<f32>, max_t: f32) -> HitRec {
    let inv_dir = safe_inv_dir(dir);
    var best = HitRec(false, max_t, vec3<f32>(0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0), 0.0, MAT_SKY);
    if (u.scene_counts.x > 0u) {
        best = closest_hit_bvh(0u, 0u, u.scene_counts.z, origin, dir, inv_dir, best);
    }
    if (u.scene_counts.y > 0u) {
        best = closest_hit_bvh(u.dyn_offsets.x, u.dyn_offsets.y, 0xFFFFFFFFu, origin, dir, inv_dir, best);
    }
    return best;
}

fn make_basis(n: vec3<f32>) -> mat2x3<f32> {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    let t = vec3<f32>(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
    let bt = vec3<f32>(b, s + n.y * n.y * a, -n.y);
    return mat2x3<f32>(t, bt);
}

fn bayer_norm(x: u32, y: u32) -> f32 {
    return BAYER4[((y & 3u) << 2u) | (x & 3u)] * (1.0 / 16.0);
}

fn shade_sky(x: u32, y: u32, cols: u32, rows: u32, ray_dir: vec3<f32>) -> GpuCell {
    let fog_col = u.fog_rgb_outdoor.xyz;
    let top_col = vec3<f32>(8.0, 10.0, 18.0);
    let horizon_col = mix(fog_col, vec3<f32>(22.0, 24.0, 36.0), 0.50);
    let abyss_col = fog_col * 0.68;
    var bg: vec3<f32>;
    if (ray_dir.y >= 0.0) {
        let elev = clamp(ray_dir.y * 1.95, 0.0, 1.0);
        bg = mix(horizon_col, top_col, elev);
    } else {
        let drop = clamp(-ray_dir.y * 2.8, 0.0, 1.0);
        bg = mix(horizon_col, abyss_col, drop);
    }
    let moon_dir = normalize(vec3<f32>(-0.32, 0.34, -0.88));
    let mdot = dot(ray_dir, moon_dir);
    if (mdot > 0.9965) {
        return GpuCell(79u, pack_rgb_u32(vec3<f32>(210.0, 198.0, 178.0)), pack_rgb_u32(bg), 1u);
    } else if (mdot > 0.988) {
        return GpuCell(58u, pack_rgb_u32(vec3<f32>(98.0, 92.0, 108.0)), pack_rgb_u32(bg), 0u);
    }
    if (ray_dir.y > 0.06 && cols > 0u && rows > 0u) {
        let az = u32(max(floor((atan2(ray_dir.x, ray_dir.z) + PI) * 48.0), 0.0));
        let el = u32(max(floor(asin(clamp(ray_dir.y, 0.0, 1.0)) * 48.0), 0.0));
        let h = (az * 374761393u + el * 668265263u) ^ (az * 1274126177u);
        if ((h % 113u) == 0u) {
            let twinkle = 0.65 + 0.35 * sin(u.cam_up_time.w * 2.1 + f32(h & 255u));
            let star = vec3<f32>(148.0, 158.0, 190.0) * twinkle;
            let ch = select(46u, 42u, (h & 7u) == 0u);
            return GpuCell(ch, pack_rgb_u32(star), pack_rgb_u32(bg), 0u);
        }
    }
    let _unused = x + y;
    let bgp = pack_rgb_u32(bg);
    return GpuCell(32u, bgp, bgp, 0u);
}

fn sample_refl_sky(refl_dir: vec3<f32>) -> vec3<f32> {
    let fog_col = u.fog_rgb_outdoor.xyz;
    let out_f = clamp(u.fog_rgb_outdoor.w, 0.0, 1.0);
    let out_scale = 0.45 + 0.55 * out_f;
    let moon_dir = normalize(vec3<f32>(-0.32, 0.34, -0.88));
    let mdot = dot(refl_dir, moon_dir);
    if (mdot > 0.994) { return vec3<f32>(210.0, 198.0, 178.0) * out_scale; }
    if (mdot > 0.985) { return vec3<f32>(98.0, 92.0, 108.0) * out_scale; }
    let horizon = clamp(1.0 - max(refl_dir.y, 0.0) * 1.65, 0.0, 1.0);
    let bot_col = mix(fog_col, vec3<f32>(22.0, 24.0, 36.0), 0.50);
    return mix(vec3<f32>(8.0, 10.0, 18.0), bot_col, horizon) * out_scale;
}

fn eval_gi_bounce(hit: HitRec) -> vec3<f32> {
    var lrgb = vec3<f32>(hit.emissive);
    let n_lights = u.scene_counts.w;
    for (var i = 0u; i < n_lights; i = i + 1u) {
        let l = lights[i];
        if (l.col_intensity.w <= 0.65) { continue; }
        let diff = l.pos_radius.xyz - hit.pos;
        let d2 = dot(diff, diff);
        let r = l.pos_radius.w;
        if (d2 >= r * r) { continue; }
        let dist = max(sqrt(d2), 0.05);
        let ldir = diff / dist;
        let falloff = 1.0 - (dist / r);
        let atten = falloff * falloff * l.col_intensity.w;
        let ndotl = max(dot(hit.normal, ldir) * 0.78 + 0.22, 0.0);
        lrgb = lrgb + l.col_intensity.xyz * (atten * ndotl);
    }
    let atten_d = 1.0 / (1.0 + hit.t * 0.5);
    return (hit.color / 255.0) * lrgb * atten_d;
}

fn shade_refl_hit(hit: HitRec) -> vec3<f32> {
    var lrgb = u.ambient_rgb_str.xyz + vec3<f32>(hit.emissive);
    let out_f = clamp(u.fog_rgb_outdoor.w, 0.0, 1.0);
    if (out_f > 0.001) {
        let sky_h = (hit.normal.y * 0.5 + 0.5) * 0.11 * out_f;
        lrgb = lrgb + vec3<f32>(0.55, 0.62, 0.82) * sky_h;
    }
    let n_lights = u.scene_counts.w;
    for (var i = 0u; i < n_lights; i = i + 1u) {
        let l = lights[i];
        let diff = l.pos_radius.xyz - hit.pos;
        let d2 = dot(diff, diff);
        let r = l.pos_radius.w;
        if (d2 >= r * r) { continue; }
        let dist = max(sqrt(d2), 0.05);
        let ldir = diff / dist;
        let falloff = 1.0 - (dist / r);
        let atten = falloff * falloff * l.col_intensity.w;
        let ndotl = max(dot(hit.normal, ldir) * 0.78 + 0.22, 0.0);
        lrgb = lrgb + l.col_intensity.xyz * (atten * ndotl);
    }
    let col = clamp(hit.color * lrgb, vec3<f32>(0.0), vec3<f32>(255.0));
    let fog_t = clamp(1.0 - exp(-hit.t * u.cam_fwd_fog.w), 0.0, 1.0);
    return mix(col, u.fog_rgb_outdoor.xyz, fog_t);
}

fn primary_ray_dir(x: u32, y: u32) -> vec4<f32> {
    let cols = f32(u.grid_dims.x);
    let rows = f32(u.grid_dims.y);
    let half_w = cols * 0.5;
    let half_h = rows * 0.5;
    let scale_y = half_h / u.cam_pos_fov.w;
    let scale_x = scale_y / u.cam_right_aspect.w;
    let vx = (f32(x) + 0.5 - half_w) / scale_x;
    let vy = (half_h - (f32(y) + 0.5)) / scale_y;
    let inv_len = 1.0 / sqrt(vx * vx + vy * vy + 1.0);
    let wdir = normalize(u.cam_right_aspect.xyz * vx + u.cam_up_time.xyz * vy + u.cam_fwd_fog.xyz);
    return vec4<f32>(wdir, inv_len);
}

@compute @workgroup_size(8, 8, 1)
fn cs_primary(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cols = u.grid_dims.x;
    let rows = u.grid_dims.y;
    if (gid.x >= cols || gid.y >= rows) { return; }
    let idx = gid.y * cols + gid.x;

    let rd = primary_ray_dir(gid.x, gid.y);
    let ray_dir = rd.xyz;
    let inv_len = rd.w;
    let min_t = NEAR_Z / inv_len;
    let max_t = (FAR_Z - NEAR_Z) / inv_len;
    let origin = u.cam_pos_fov.xyz + ray_dir * min_t;

    if (u.dyn_offsets.z != 0u) {
        atomicAdd(&ray_stats[0], 1u);
    }

    let hit = scene_closest_hit(origin, ray_dir, max_t);
    if (hit.hit) {
        let planar_depth = (min_t + hit.t) * inv_len;
        gbuf[idx].pos_depth = vec4<f32>(hit.pos, planar_depth);
        gbuf[idx].norm_mat = vec4<f32>(hit.normal, bitcast<f32>(hit.material));
        gbuf[idx].albedo_em = vec4<f32>(hit.color, hit.emissive);
    } else {
        gbuf[idx].pos_depth = vec4<f32>(0.0, 0.0, 0.0, 1e30);
        gbuf[idx].norm_mat = vec4<f32>(0.0, 1.0, 0.0, bitcast<f32>(MAT_SKY));
        gbuf[idx].albedo_em = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
}

fn eval_water_wave(wp: vec3<f32>, t: f32) -> vec4<f32> {
    var dx = cos(wp.x * 1.45 + t * 1.7) * 0.022 + cos((wp.x * 0.7 - wp.z * 1.1) * 1.9 - t * 2.3) * 0.016;
    var dz = sin(wp.z * 1.35 - t * 1.5) * 0.022 + sin((wp.x * 1.1 + wp.z * 0.8) * 1.7 + t * 2.0) * 0.016;
    var crest: f32 = 0.0;
    let n_rip = min(u.dyn_offsets.w, 16u);
    for (var i = 0u; i < n_rip; i = i + 1u) {
        let rip = u.water_ripples[i];
        let age = t - rip.z;
        if (rip.w <= 0.001 || age < 0.0 || age > 3.8) { continue; }
        let rx = wp.x - rip.x;
        let rz = wp.z - rip.y;
        let d2 = rx * rx + rz * rz;
        if (d2 > 225.0) { continue; }
        let d = sqrt(d2);
        let wave_r = age * 3.8;
        let dr = d - wave_r;
        let band = exp(-(dr * dr) / 1.35) * exp(-age * 0.78) * exp(-d * 0.11);
        if (band < 0.004) { continue; }
        let phase = dr * 7.2;
        let slope = rip.w * band * cos(phase) * 0.38;
        let inv_d = 1.0 / max(d, 0.06);
        dx = dx + rx * inv_d * slope;
        dz = dz + rz * inv_d * slope;
        let c = rip.w * band * (sin(phase) * 0.5 + 0.5);
        crest = max(crest, c);
    }
    let nrm = normalize(vec3<f32>(-dx, 1.0, -dz));
    return vec4<f32>(nrm, clamp(crest, 0.0, 1.5));
}

@compute @workgroup_size(8, 8, 1)
fn cs_shade(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cols = u.grid_dims.x;
    let rows = u.grid_dims.y;
    if (gid.x >= cols || gid.y >= rows) { return; }
    let idx = gid.y * cols + gid.x;

    let gp = gbuf[idx];
    let depth = gp.pos_depth.w;
    var cell: GpuCell;
    var s_rays: u32 = 0u;
    var r_rays: u32 = 0u;
    var a_rays: u32 = 0u;

    if (depth >= 1e29) {
        let rd = primary_ray_dir(gid.x, gid.y);
        cell = shade_sky(gid.x, gid.y, cols, rows, rd.xyz);
    } else {
        let wp = gp.pos_depth.xyz;
        let base_normal = normalize(gp.norm_mat.xyz);
        let mat = bitcast<u32>(gp.norm_mat.w);
        let albedo = gp.albedo_em.xyz;
        let emissive = gp.albedo_em.w;
        let rt_mode = u.grid_dims.z;
        let rt_qual = u.grid_dims.w;

        var normal = base_normal;
        var water_crest: f32 = 0.0;
        if (mat == MAT_WATER) {
            let ww = eval_water_wave(wp, u.cam_up_time.w);
            normal = ww.xyz;
            water_crest = ww.w;
        }

        let fog_t = clamp(1.0 - exp(-depth * u.cam_fwd_fog.w), 0.0, 1.0);
        let is_translucent = (mat == MAT_FOG_GATE || mat == MAT_WEAPON_TRAIL);
        let ray_origin = wp + base_normal * 0.03;

        var base_rgb = u.ambient_rgb_str.xyz;
        let out_f = clamp(u.fog_rgb_outdoor.w, 0.0, 1.0);
        if (out_f > 0.001) {
            let sky_h = (normal.y * 0.5 + 0.5) * 0.11 * out_f;
            base_rgb = base_rgb + vec3<f32>(0.55, 0.62, 0.82) * sky_h;
        }
        var gi_rgb = vec3<f32>(0.0);

        // GPU Stratified AO + 1-Bounce GI (enabled in Hybrid & Full)
        if (rt_mode > 0u && !is_translucent) {
            let ao_fog_cap = select(select(0.75, 0.82, rt_qual == 1u), 0.88, rt_qual >= 2u);
            if (fog_t < ao_fog_cap) {
                let basis = make_basis(normal);
                let tang = basis[0];
                let bitang = basis[1];
                let bayer = bayer_norm(gid.x, gid.y);

                let ao_count = select(
                    select(1u, 2u, rt_qual == 1u),
                    select(3u, 4u, rt_mode == 2u),
                    rt_qual >= 2u
                );
                let gi_rays = select(
                    0u,
                    select(1u, 2u, rt_mode == 2u && rt_qual >= 2u),
                    rt_qual >= 2u || (rt_mode == 2u && rt_qual == 1u)
                );
                let max_ao_t = select(select(1.4, 1.9, rt_qual == 1u), 2.3, rt_qual >= 2u);
                let r_disk = select(0.58, 0.64, rt_qual >= 1u);
                let h_up = sqrt(max(1.0 - r_disk * r_disk, 0.0));
                let step_ang = TAU / f32(ao_count);
                let base_ang = bayer * step_ang;
                var occ: f32 = 0.0;

                for (var s = 0u; s < ao_count; s = s + 1u) {
                    let ang = base_ang + f32(s) * step_ang;
                    let hdir = normalize(tang * (r_disk * cos(ang)) + bitang * (r_disk * sin(ang)) + normal * h_up);
                    a_rays = a_rays + 1u;
                    if (s < gi_rays) {
                        let gh = scene_closest_hit(ray_origin, hdir, 5.0);
                        if (gh.hit) {
                            if (gh.t < max_ao_t && gh.material != MAT_FOG_GATE && gh.material != MAT_WEAPON_TRAIL) {
                                occ = occ + 1.0;
                            }
                            let bounce = eval_gi_bounce(gh);
                            gi_rgb = gi_rgb + min(bounce * (0.38 / f32(gi_rays)), vec3<f32>(0.42));
                        } else if (out_f > 0.001) {
                            gi_rgb = gi_rgb + (vec3<f32>(0.022, 0.027, 0.038) * out_f) / f32(ao_count);
                        }
                    } else {
                        if (scene_any_hit_masked(ray_origin, hdir, max_ao_t, 0u)) {
                            occ = occ + 1.0;
                        } else if (out_f > 0.001) {
                            gi_rgb = gi_rgb + (vec3<f32>(0.024, 0.029, 0.042) * out_f) / f32(ao_count);
                        }
                    }
                }
                let ao_str = select(select(0.28, 0.45, rt_qual == 1u), 0.58, rt_qual >= 2u);
                let ao_fac = clamp(1.0 - (occ / f32(ao_count)) * ao_str, 0.30, 1.0);
                base_rgb = base_rgb * ao_fac;
            }
        }

        var lrgb = base_rgb + gi_rgb;
        let view_dir = normalize(u.cam_pos_fov.xyz - wp);
        let n_lights = u.scene_counts.w;

        // Top-K light selection (up to 4 shadowed lights per cell on GPU)
        let max_k = select(select(2u, 3u, rt_qual == 1u), 4u, rt_qual >= 2u);
        var top_idx: array<u32, 4> = array<u32, 4>(0u, 0u, 0u, 0u);
        var top_score: array<f32, 4> = array<f32, 4>(0.0, 0.0, 0.0, 0.0);
        var top_cnt: u32 = 0u;

        for (var li = 0u; li < n_lights; li = li + 1u) {
            let l = lights[li];
            let diff = l.pos_radius.xyz - wp;
            let d2 = dot(diff, diff);
            let rad = l.pos_radius.w;
            if (d2 >= rad * rad) { continue; }
            let dist = max(sqrt(d2), 0.05);
            let ldir = diff / dist;
            let falloff = 1.0 - (dist / rad);
            let atten = falloff * falloff * l.col_intensity.w;
            let ndotl = max(dot(normal, ldir) * 0.78 + 0.22, 0.0);
            let raw_c = atten * ndotl;
            if (raw_c < 0.04) { continue; }

            if (rt_mode == 0u) {
                var c = raw_c;
                if (mat == MAT_METAL && ndotl > 0.1) {
                    let hv = normalize(ldir + view_dir);
                    c = c + atten * pow(max(dot(normal, hv), 0.0), 10.0) * 0.75;
                }
                lrgb = lrgb + l.col_intensity.xyz * c;
            } else {
                if (top_cnt < max_k) {
                    var pos = top_cnt;
                    while (pos > 0u && top_score[pos - 1u] < raw_c) {
                        top_score[pos] = top_score[pos - 1u];
                        top_idx[pos] = top_idx[pos - 1u];
                        pos = pos - 1u;
                    }
                    top_score[pos] = raw_c;
                    top_idx[pos] = li;
                    top_cnt = top_cnt + 1u;
                } else if (raw_c > top_score[max_k - 1u]) {
                    let bumped_i = top_idx[max_k - 1u];
                    let bumped_s = top_score[max_k - 1u];
                    if (bumped_s >= 0.08) {
                        lrgb = lrgb + lights[bumped_i].col_intensity.xyz * (bumped_s * 0.22);
                    }
                    var pos = max_k - 1u;
                    while (pos > 0u && top_score[pos - 1u] < raw_c) {
                        top_score[pos] = top_score[pos - 1u];
                        top_idx[pos] = top_idx[pos - 1u];
                        pos = pos - 1u;
                    }
                    top_score[pos] = raw_c;
                    top_idx[pos] = li;
                } else if (raw_c >= 0.08) {
                    lrgb = lrgb + l.col_intensity.xyz * (raw_c * 0.22);
                }
            }
        }

        if (rt_mode > 0u) {
            let bayer = bayer_norm(gid.x, gid.y);
            for (var slot = 0u; slot < top_cnt; slot = slot + 1u) {
                let li = top_idx[slot];
                let l = lights[li];
                let diff = l.pos_radius.xyz - wp;
                let dist = max(length(diff), 0.05);
                let ldir = diff / dist;
                let falloff = 1.0 - (dist / l.pos_radius.w);
                let atten = falloff * falloff * l.col_intensity.w;
                let ndotl = max(dot(normal, ldir) * 0.78 + 0.22, 0.0);
                let raw_c = atten * ndotl;

                var vis: f32 = 1.0;
                if (!is_translucent) {
                    let s_diff = l.pos_radius.xyz - ray_origin;
                    let s_dist = length(s_diff);
                    if (s_dist > 0.06) {
                        let s_dir = s_diff / s_dist;
                        let soft_samples = select(
                            1u,
                            select(2u, 4u, rt_mode == 2u && rt_qual >= 2u),
                            slot == 0u && raw_c >= 0.14 && (rt_qual >= 2u || (rt_mode == 2u && rt_qual == 1u))
                        );
                        s_rays = s_rays + soft_samples;
                        if (soft_samples == 1u) {
                            if (scene_any_hit_masked(ray_origin, s_dir, max(s_dist - 0.05, 0.01), l.ignore_mask)) {
                                vis = 0.0;
                            }
                        } else {
                            let lb = make_basis(s_dir);
                            let disk_r = 0.15;
                            let step_a = TAU / f32(soft_samples);
                            let base_a = bayer * step_a;
                            var unocc: f32 = 0.0;
                            for (var si = 0u; si < soft_samples; si = si + 1u) {
                                let a = base_a + f32(si) * step_a;
                                let tgt = l.pos_radius.xyz + (lb[0] * cos(a) + lb[1] * sin(a)) * disk_r;
                                let jd = tgt - ray_origin;
                                let jlen = length(jd);
                                if (jlen <= 0.06 || !scene_any_hit_masked(ray_origin, jd / jlen, max(jlen - 0.05, 0.01), l.ignore_mask)) {
                                    unocc = unocc + 1.0;
                                }
                            }
                            vis = unocc / f32(soft_samples);
                        }
                    }
                }

                if (vis > 0.0) {
                    var c = raw_c * vis;
                    if (ndotl > 0.1) {
                        if (mat == MAT_METAL) {
                            let hv = normalize(ldir + view_dir);
                            c = c + atten * pow(max(dot(normal, hv), 0.0), 10.0) * 0.75 * vis;
                        } else if (mat == MAT_POLISHED_METAL) {
                            let hv = normalize(ldir + view_dir);
                            c = c + atten * pow(max(dot(normal, hv), 0.0), 28.0) * 1.25 * vis;
                        } else if (mat == MAT_WATER) {
                            let hv = normalize(ldir + view_dir);
                            c = c + atten * pow(max(dot(normal, hv), 0.0), 32.0) * 1.15 * vis;
                        } else if (mat == MAT_ICE) {
                            let hv = normalize(ldir + view_dir);
                            c = c + atten * pow(max(dot(normal, hv), 0.0), 24.0) * 0.65 * vis;
                        } else if (mat == MAT_WET_STONE) {
                            let hv = normalize(ldir + view_dir);
                            c = c + atten * pow(max(dot(normal, hv), 0.0), 14.0) * 0.35 * vis;
                        } else if (mat == MAT_SNOW) {
                            let hv = normalize(ldir + view_dir);
                            c = c + atten * pow(max(dot(normal, hv), 0.0), 18.0) * 0.42 * vis;
                        }
                    }
                    lrgb = lrgb + l.col_intensity.xyz * c;
                }
            }
        }

        lrgb = lrgb + vec3<f32>(emissive);
        var col = clamp(albedo * lrgb, vec3<f32>(0.0), vec3<f32>(255.0));

        // 1-Bounce GPU Fresnel Reflections on Water, Polished Metal, Metal, Ice, Wet Stone
        if (rt_mode > 0u && !is_translucent) {
            let max_rd = select(select(26.0, 40.0, rt_qual == 1u), 52.0, rt_qual >= 2u);
            let wet_cap = select(max_rd, 18.0, rt_qual == 0u);
            let do_refl =
                (mat == MAT_WATER && fog_t < 0.92 && depth <= 72.0) ||
                (mat == MAT_POLISHED_METAL && fog_t < 0.88 && depth <= 56.0) ||
                (fog_t < 0.86 && (
                    ((mat == MAT_METAL || mat == MAT_ICE) && depth <= max_rd) ||
                    (mat == MAT_WET_STONE && depth <= wet_cap)
                ));
            if (do_refl) {
                let cos_t = clamp(dot(normal, view_dir), 0.0, 1.0);
                let om = pow(1.0 - cos_t, 5.0);
                var strength: f32 = 0.0;
                var tint = vec3<f32>(1.0);
                if (mat == MAT_WATER) {
                    strength = clamp(0.30 + (1.0 - 0.30) * pow(1.0 - cos_t, 3.2), 0.30, 0.94);
                    tint = vec3<f32>(0.84, 0.93, 1.04);
                } else if (mat == MAT_POLISHED_METAL) {
                    strength = clamp(0.80 + (1.0 - 0.80) * om, 0.80, 0.96);
                    tint = 0.35 * (albedo / 255.0) + vec3<f32>(0.65);
                } else if (mat == MAT_METAL) {
                    strength = 0.62 + (1.0 - 0.62) * om;
                    tint = 0.6 * (albedo / 255.0) + vec3<f32>(0.4);
                } else if (mat == MAT_ICE) {
                    strength = (0.36 + (1.0 - 0.36) * om) * 0.85;
                    tint = vec3<f32>(0.85, 0.95, 1.05);
                } else {
                    strength = (0.14 + (1.0 - 0.14) * om) * 0.58;
                }
                var rdir = normalize(2.0 * dot(normal, view_dir) * normal - view_dir);
                let ndr = dot(rdir, normal);
                if (ndr < 0.02) {
                    rdir = normalize(rdir + normal * (0.04 - ndr));
                }
                r_rays = r_rays + 1u;
                var trace_len = select(select(26.0, 34.0, rt_qual == 1u), 44.0, rt_qual >= 2u);
                if (mat == MAT_WATER) { trace_len = 58.0; }
                else if (mat == MAT_POLISHED_METAL) { trace_len = 46.0; }
                let rh = scene_closest_hit(ray_origin, rdir, trace_len);
                let rcol = select(sample_refl_sky(rdir), shade_refl_hit(rh), rh.hit);
                let blend = clamp(strength, 0.0, 0.96);
                col = mix(col, clamp(rcol * tint, vec3<f32>(0.0), vec3<f32>(255.0)), blend);
            }
        }

        if (mat == MAT_WATER && water_crest > 0.08) {
            let foam = min(water_crest * 76.0, 125.0);
            col = min(col + vec3<f32>(foam * 0.72, foam * 0.88, foam * 1.05), vec3<f32>(255.0));
        } else if (mat == MAT_VOID) {
            let cos_t = clamp(abs(dot(normal, view_dir)), 0.0, 1.0);
            let rim = pow(1.0 - cos_t, 2.6);
            let swirl = (sin(wp.y * 5.0 + u.cam_up_time.w * 4.2 + wp.x * 3.0) * 0.5 + 0.5) * 0.35 + 0.65;
            col = clamp(vec3<f32>(3.0 + rim * swirl * 155.0, 1.0 + rim * swirl * 62.0, 7.0 + rim * swirl * 235.0), vec3<f32>(0.0), vec3<f32>(255.0));
        }

        // Abyssal depth fog
        col = mix(col, u.fog_rgb_outdoor.xyz, fog_t);

        // Screen-space depth & normal edge detection for crisp 3D silhouettes
        var edge_ch: u32 = 0u;
        if (gid.x + 1u < cols && gid.y + 1u < rows && fog_t < 0.88) {
            let right_gp = gbuf[idx + 1u];
            let down_gp = gbuf[idx + cols];
            let dr = right_gp.pos_depth.w;
            let dd = down_gp.pos_depth.w;
            let d_thresh = max(depth * 0.14, 0.45);
            let r_edge = (abs(dr - depth) > d_thresh) || (dr < 1e29 && dot(base_normal, normalize(right_gp.norm_mat.xyz)) < 0.62);
            let d_edge = (abs(dd - depth) > d_thresh) || (dd < 1e29 && dot(base_normal, normalize(down_gp.norm_mat.xyz)) < 0.62);
            if (r_edge || d_edge) {
                let rim = (1.0 - fog_t) * 28.0;
                col = min(col + vec3<f32>(rim, rim, rim * 1.15), vec3<f32>(255.0));
                if (r_edge && d_edge) { edge_ch = 43u; } // '+'
                else if (r_edge) { edge_ch = 124u; }     // '|'
                else { edge_ch = 95u; }                  // '_'
            }
        }

        var ch: u32 = 32u;
        if (mat == MAT_FOG_GATE) {
            let wave = sin(wp.x * 2.3 + wp.y * 1.7 + u.cam_up_time.w * 3.8) * 0.5 + 0.5;
            if (wave > 0.65) { ch = 37u; } else if (wave > 0.35) { ch = 58u; } else { ch = 126u; }
        } else if (mat == MAT_WEAPON_TRAIL) {
            ch = 47u; // '/'
        } else if (mat == MAT_WATER && water_crest > 0.22) {
            ch = select(126u, 61u, water_crest > 0.62); // '~' or '='
        } else if (mat == MAT_VOID) {
            let lum = (0.299 * col.x + 0.587 * col.y + 0.114 * col.z) / 255.0;
            if (lum > 0.35) { ch = 64u; } else if (lum > 0.16) { ch = 126u; } else { ch = 32u; }
        } else {
            let lum = (0.299 * col.x + 0.587 * col.y + 0.114 * col.z) / 255.0;
            if (edge_ch != 0u) {
                ch = select(46u, edge_ch, lum > 0.08);
            } else {
                let idx_c = u32(clamp(pow(max(lum, 0.0), 0.82) * 66.0, 0.0, 66.0));
                ch = ASCII_RAMP[idx_c];
            }
        }

        var bg = col * 0.13 + u.fog_rgb_outdoor.xyz * 0.87;
        if (mat == MAT_VOID) { bg = vec3<f32>(2.0, 0.0, 5.0); }
        let bold_flag = select(0u, 1u, emissive > 0.45 || mat == MAT_WEAPON_TRAIL || (mat == MAT_WATER && water_crest > 0.45));
        cell = GpuCell(ch, pack_rgb_u32(col), pack_rgb_u32(bg), bold_flag);
    }

    // Screen flash tint (Flashbang detonation or Spike Tomb crimson slam)
    let f_str = u.flash_rgb_str.w;
    if (f_str > 0.005) {
        let fg = mix(unpack_color_f32(cell.fg_packed), u.flash_rgb_str.xyz, f_str);
        let bg = mix(unpack_color_f32(cell.bg_packed), u.flash_rgb_str.xyz, f_str * 0.65);
        cell.fg_packed = pack_rgb_u32(fg);
        cell.bg_packed = pack_rgb_u32(bg);
        if (f_str > 0.55 && cell.ch == 32u) { cell.ch = 46u; }
    }

    out_cells[idx] = cell;

    if (u.dyn_offsets.z != 0u) {
        if (s_rays > 0u) { atomicAdd(&ray_stats[1], s_rays); }
        if (r_rays > 0u) { atomicAdd(&ray_stats[2], r_rays); }
        if (a_rays > 0u) { atomicAdd(&ray_stats[3], a_rays); }
    }
}
"#;

// ============================================================================
// WGSL Shader 2: Direct-to-Swapchain Fullscreen GPU ASCII Renderer (Zero Readback)
// ============================================================================
const ASCII_PRESENT_WGSL: &str = r#"
const OVERLAY_FLAG_BOLD: u32 = 1u;
const OVERLAY_FLAG_DIM: u32 = 2u;
const OVERLAY_FLAG_DEPTH_PARTICLE: u32 = 4u;

struct PresentUniforms {
    grid_cols: u32,
    grid_rows: u32,
    cell_w: u32,
    cell_h: u32,
    origin_x: u32,
    origin_y: u32,
    glyph_wh: u32,
    surface_flags: u32,
};

struct GpuCell {
    ch: u32,
    fg_packed: u32,
    bg_packed: u32,
    flags: u32,
};

struct GbufPixel {
    pos_depth: vec4<f32>,
    norm_mat: vec4<f32>,
    albedo_em: vec4<f32>,
};

@group(0) @binding(0) var<uniform> pu: PresentUniforms;
@group(0) @binding(1) var<storage, read> gpu_cells: array<GpuCell>;
@group(0) @binding(2) var<storage, read> overlay_cells: array<GpuCell>;
@group(0) @binding(3) var<storage, read> gbuf: array<GbufPixel>;
@group(0) @binding(4) var font_tex: texture_2d<f32>;
@group(0) @binding(5) var font_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    var out: VsOut;
    out.pos = vec4<f32>(pts[vid], 0.0, 1.0);
    return out;
}

fn unpack_srgb(p: u32) -> vec3<f32> {
    let s = vec3<f32>(f32(p & 255u), f32((p >> 8u) & 255u), f32((p >> 16u) & 255u)) / 255.0;
    if ((pu.surface_flags & 1u) != 0u) {
        return pow(s, vec3<f32>(2.2));
    }
    return s;
}

fn sample_glyph(ascii_code: u32, gx: u32, gy: u32) -> f32 {
    let gw = pu.glyph_wh & 65535u;
    let gh = (pu.glyph_wh >> 16u) & 65535u;
    let idx = select(0u, ascii_code - 32u, ascii_code >= 32u && ascii_code <= 127u);
    let tx = idx * gw + min(gx, gw - 1u);
    let ty = min(gy, gh - 1u);
    return textureLoad(font_tex, vec2<i32>(i32(tx), i32(ty)), 0).r;
}

@fragment
fn fs_main(@builtin(position) frag_coord: vec4<f32>) -> @location(0) vec4<f32> {
    let px = u32(frag_coord.x);
    let py = u32(frag_coord.y);

    if (px < pu.origin_x || py < pu.origin_y) {
        return vec4<f32>(0.005, 0.005, 0.010, 1.0);
    }
    let rx = px - pu.origin_x;
    let ry = py - pu.origin_y;
    let cx = rx / pu.cell_w;
    let cy = ry / pu.cell_h;
    if (cx >= pu.grid_cols || cy >= pu.grid_rows) {
        return vec4<f32>(0.005, 0.005, 0.010, 1.0);
    }

    let idx = cy * pu.grid_cols + cx;
    let base = gpu_cells[idx];
    let ov = overlay_cells[idx];

    var ch = base.ch;
    var fg = unpack_srgb(base.fg_packed);
    var bg = unpack_srgb(base.bg_packed);
    var bold = (base.flags & OVERLAY_FLAG_BOLD) != 0u;

    let is_particle = (ov.flags & OVERLAY_FLAG_DEPTH_PARTICLE) != 0u;
    let is_dim = (ov.flags & OVERLAY_FLAG_DIM) != 0u;

    if (is_particle) {
        let p_depth = f32(ov.flags >> 16u) * 0.01;
        let scene_depth = gbuf[idx].pos_depth.w;
        if (p_depth <= scene_depth + 0.30) {
            ch = ov.ch;
            fg = unpack_srgb(ov.fg_packed);
            bold = (ov.flags & OVERLAY_FLAG_BOLD) != 0u;
        }
        if (is_dim) {
            let dim_f = f32((ov.flags >> 8u) & 255u) / 255.0;
            fg = fg * dim_f;
            bg = bg * dim_f;
        }
    } else if (ov.ch != 0u) {
        // Opaque HUD / Menu overlay cell
        ch = ov.ch;
        fg = unpack_srgb(ov.fg_packed);
        bg = unpack_srgb(ov.bg_packed);
        bold = (ov.flags & OVERLAY_FLAG_BOLD) != 0u;
    } else if (is_dim) {
        let dim_f = f32((ov.flags >> 8u) & 255u) / 255.0;
        fg = fg * dim_f;
        bg = bg * dim_f;
    }

    let gw = pu.glyph_wh & 65535u;
    let gh = (pu.glyph_wh >> 16u) & 65535u;
    let gx = ((rx % pu.cell_w) * gw) / pu.cell_w;
    let gy = ((ry % pu.cell_h) * gh) / pu.cell_h;
    var cov = sample_glyph(ch, gx, gy);
    if (bold) {
        // Crisp 1-px bold stroke + subtle luminous lift for flames, highlights & UI headers
        if (gx > 0u) {
            cov = max(cov, sample_glyph(ch, gx - 1u, gy) * 0.85);
        }
        fg = min(fg * 1.16, vec3<f32>(1.0));
    }

    let final_rgb = mix(bg, fg, cov);
    return vec4<f32>(final_rgb, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_struct_sizes_and_wgsl_validation() {
        assert_eq!(std::mem::size_of::<GpuLight>(), 48);
        assert_eq!(std::mem::size_of::<GpuCell>(), 16);
        assert_eq!(std::mem::size_of::<GpuFrameUniforms>(), 416);
        assert_eq!(std::mem::size_of::<PresentUniforms>(), 32);

        // Validate both WGSL shaders parse & type-check cleanly via naga (even without a GPU!)
        let rt_mod = wgpu::naga::front::wgsl::parse_str(RT_COMPUTE_WGSL)
            .expect("RT_COMPUTE_WGSL must parse cleanly");
        let mut validator = wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        );
        validator
            .validate(&rt_mod)
            .expect("RT_COMPUTE_WGSL must pass naga validation");

        let pres_mod = wgpu::naga::front::wgsl::parse_str(ASCII_PRESENT_WGSL)
            .expect("ASCII_PRESENT_WGSL must parse cleanly");
        validator
            .validate(&pres_mod)
            .expect("ASCII_PRESENT_WGSL must pass naga validation");
    }
}
