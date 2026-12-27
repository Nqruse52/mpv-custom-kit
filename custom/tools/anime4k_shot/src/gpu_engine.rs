use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::mpsc;

use wgpu::util::DeviceExt;

use crate::shader_parser::{eval_rpn, parse_shader_list, ShaderPass};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputPixelFormat {
    Bgr0,
    Rgba,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Avif,
    Webp,
}

pub struct Yuv420p10Frame {
    pub width: u32,
    pub height: u32,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

pub enum GpuOutputFrame {
    Yuv420p10(Yuv420p10Frame),
    Rgba8 {
        width: u32,
        height: u32,
        data: Vec<u8>,
    },
}

struct CompiledPass {
    meta: ShaderPass,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
}

struct CompiledChain {
    main_passes: Vec<CompiledPass>,
    prekernel_passes: Vec<CompiledPass>,
}

struct TexEntry {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
}

pub struct GpuEngine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    backend_info: String,
    linear_sampler: wgpu::Sampler,
    vs_module: wgpu::ShaderModule,
    upload_pipeline: wgpu::RenderPipeline,
    upload_bgl: wgpu::BindGroupLayout,
    resize_pipeline: wgpu::RenderPipeline,
    resize_bgl: wgpu::BindGroupLayout,
    yuv_y_pipeline: wgpu::RenderPipeline,
    yuv_u_pipeline: wgpu::RenderPipeline,
    yuv_v_pipeline: wgpu::RenderPipeline,
    rgba8_pipeline: wgpu::RenderPipeline,
    yuv_bgl: wgpu::BindGroupLayout,
    chain_cache: HashMap<String, CompiledChain>,
}

const FULLSCREEN_VS_WGSL: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var out: VsOut;
    let x = f32(i32(idx & 1u) * 4 - 1);
    let y = f32(i32(idx & 2u) * 2 - 1);
    out.pos = vec4<f32>(x, -y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (y + 1.0) * 0.5);
    return out;
}
"#;

const UPLOAD_FS_WGSL: &str = r#"
@group(0) @binding(0) var s_lin: sampler;
@group(0) @binding(1) var t_in: texture_2d<f32>;
@group(0) @binding(2) var<uniform> u_mode: vec4<u32>;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let c = textureSample(t_in, s_lin, uv);
    if (u_mode.x == 1u) {
        return vec4<f32>(c.b, c.g, c.r, 1.0);
    }
    return vec4<f32>(c.r, c.g, c.b, 1.0);
}
"#;

const BICUBIC_RESIZE_FS_WGSL: &str = r#"
@group(0) @binding(0) var s_lin: sampler;
@group(0) @binding(1) var t_in: texture_2d<f32>;
@group(0) @binding(2) var<uniform> u_src: vec4<f32>; // xy = src_size, zw = 1/src_size

fn catmull_rom(x: f32) -> f32 {
    let ax = abs(x);
    if (ax < 1.0) {
        return 1.5 * ax * ax * ax - 2.5 * ax * ax + 1.0;
    } else if (ax < 2.0) {
        return -0.5 * ax * ax * ax + 2.5 * ax * ax - 4.0 * ax + 2.0;
    }
    return 0.0;
}

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let pos = uv * u_src.xy - vec2<f32>(0.5, 0.5);
    let base = floor(pos);
    let f = pos - base;
    var sum = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var j: i32 = -1; j <= 2; j = j + 1) {
        let wy = catmull_rom(f32(j) - f.y);
        for (var i: i32 = -1; i <= 2; i = i + 1) {
            let wx = catmull_rom(f32(i) - f.x);
            let w = wx * wy;
            let coord = (base + vec2<f32>(f32(i) + 0.5, f32(j) + 0.5)) * u_src.zw;
            sum = sum + textureSample(t_in, s_lin, coord) * w;
            wsum = wsum + w;
        }
    }
    return clamp(sum / max(wsum, 1e-6), vec4<f32>(0.0), vec4<f32>(1.0));
}
"#;

// BT.709 Studio/Limited range 10-bit YUV 4:2:0 output (R16Uint planes)
const YUV_CONVERT_FS_WGSL: &str = r#"
@group(0) @binding(0) var s_lin: sampler;
@group(0) @binding(1) var t_in: texture_2d<f32>;
@group(0) @binding(2) var<uniform> u_size: vec4<f32>; // xy = full w,h; zw = 1/w, 1/h

fn sample_rgb(uv: vec2<f32>) -> vec3<f32> {
    return clamp(textureSample(t_in, s_lin, uv).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn sample_chroma_2x2(uv: vec2<f32>) -> vec3<f32> {
    let half_px = u_size.zw * 0.5;
    let c0 = sample_rgb(uv + vec2<f32>(-half_px.x, -half_px.y));
    let c1 = sample_rgb(uv + vec2<f32>( half_px.x, -half_px.y));
    let c2 = sample_rgb(uv + vec2<f32>(-half_px.x,  half_px.y));
    let c3 = sample_rgb(uv + vec2<f32>( half_px.x,  half_px.y));
    return (c0 + c1 + c2 + c3) * 0.25;
}

@fragment
fn fs_y(@location(0) uv: vec2<f32>) -> @location(0) vec4<u32> {
    let rgb = sample_rgb(uv);
    let y = 0.2126 * rgb.r + 0.7152 * rgb.g + 0.0722 * rgb.b;
    let y10 = u32(clamp(round(64.0 + 876.0 * y), 64.0, 940.0));
    return vec4<u32>(y10, 0u, 0u, 0u);
}

@fragment
fn fs_u(@location(0) uv: vec2<f32>) -> @location(0) vec4<u32> {
    let rgb = sample_chroma_2x2(uv);
    let cb = -0.114572106 * rgb.r - 0.385427894 * rgb.g + 0.5 * rgb.b;
    let u10 = u32(clamp(round(512.0 + 896.0 * cb), 64.0, 960.0));
    return vec4<u32>(u10, 0u, 0u, 0u);
}

@fragment
fn fs_v(@location(0) uv: vec2<f32>) -> @location(0) vec4<u32> {
    let rgb = sample_chroma_2x2(uv);
    let cr = 0.5 * rgb.r - 0.454152908 * rgb.g - 0.045847092 * rgb.b;
    let v10 = u32(clamp(round(512.0 + 896.0 * cr), 64.0, 960.0));
    return vec4<u32>(v10, 0u, 0u, 0u);
}

@fragment
fn fs_rgba8(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let rgb = sample_rgb(uv);
    return vec4<f32>(rgb, 1.0);
}
"#;

impl GpuEngine {
    pub fn new() -> Result<Self, String> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::from_env()
            .unwrap_or(wgpu::Backends::DX12 | wgpu::Backends::VULKAN);
        let instance = wgpu::Instance::new(desc);

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .map_err(|e| format!("Failed to find GPU adapter (DX12/Vulkan): {}", e))?;

        let info = adapter.get_info();
        let backend_info = format!("{:?} / {}", info.backend, info.name);

        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("anime4k_shot_device"),
            required_features: wgpu::Features::empty(),
            required_limits: limits,
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
            ..Default::default()
        }))
        .map_err(|e| format!("Failed to create GPU device: {}", e))?;

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear_clamp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let vs_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fullscreen_vs"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(FULLSCREEN_VS_WGSL)),
        });

        let simple_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("simple_1tex_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let upload_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("upload_fs"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(UPLOAD_FS_WGSL)),
        });
        let upload_pipeline = create_fs_pipeline(
            &device,
            "upload_pipe",
            &vs_module,
            &upload_mod,
            "fs_main",
            &simple_bgl,
            wgpu::TextureFormat::Rgba16Float,
        );

        let resize_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("resize_fs"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(BICUBIC_RESIZE_FS_WGSL)),
        });
        let resize_pipeline = create_fs_pipeline(
            &device,
            "resize_pipe",
            &vs_module,
            &resize_mod,
            "fs_main",
            &simple_bgl,
            wgpu::TextureFormat::Rgba16Float,
        );

        let yuv_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("yuv_fs"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(YUV_CONVERT_FS_WGSL)),
        });
        let yuv_y_pipeline = create_fs_pipeline(
            &device,
            "yuv_y_pipe",
            &vs_module,
            &yuv_mod,
            "fs_y",
            &simple_bgl,
            wgpu::TextureFormat::R16Uint,
        );
        let yuv_u_pipeline = create_fs_pipeline(
            &device,
            "yuv_u_pipe",
            &vs_module,
            &yuv_mod,
            "fs_u",
            &simple_bgl,
            wgpu::TextureFormat::R16Uint,
        );
        let yuv_v_pipeline = create_fs_pipeline(
            &device,
            "yuv_v_pipe",
            &vs_module,
            &yuv_mod,
            "fs_v",
            &simple_bgl,
            wgpu::TextureFormat::R16Uint,
        );
        let rgba8_pipeline = create_fs_pipeline(
            &device,
            "rgba8_pipe",
            &vs_module,
            &yuv_mod,
            "fs_rgba8",
            &simple_bgl,
            wgpu::TextureFormat::Rgba8Unorm,
        );

        Ok(Self {
            device,
            queue,
            backend_info,
            linear_sampler,
            vs_module,
            upload_pipeline,
            upload_bgl: simple_bgl.clone(),
            resize_pipeline,
            resize_bgl: simple_bgl.clone(),
            yuv_y_pipeline,
            yuv_u_pipeline,
            yuv_v_pipeline,
            rgba8_pipeline,
            yuv_bgl: simple_bgl,
            chain_cache: HashMap::new(),
        })
    }

    pub fn backend_info(&self) -> &str {
        &self.backend_info
    }

    pub fn prewarm_chain(&mut self, shader_list: &str) -> Result<(), String> {
        self.get_or_compile_chain(shader_list)
    }

    fn get_or_compile_chain(&mut self, shader_list: &str) -> Result<(), String> {
        if self.chain_cache.contains_key(shader_list) {
            return Ok(());
        }
        let parsed = parse_shader_list(shader_list)?;
        let mut main_passes = Vec::with_capacity(parsed.main_passes.len());
        for pass in parsed.main_passes {
            main_passes.push(self.compile_pass(pass)?);
        }
        let mut prekernel_passes = Vec::with_capacity(parsed.prekernel_passes.len());
        for pass in parsed.prekernel_passes {
            prekernel_passes.push(self.compile_pass(pass)?);
        }
        self.chain_cache.insert(
            shader_list.to_string(),
            CompiledChain {
                main_passes,
                prekernel_passes,
            },
        );
        Ok(())
    }

    fn compile_pass(&self, meta: ShaderPass) -> Result<CompiledPass, String> {
        let mut entries = Vec::with_capacity(meta.binds.len() + 2);
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        });
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });
        for i in 0..meta.binds.len() {
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: (i + 2) as u32,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            });
        }

        let bgl = self
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(&meta.desc),
                entries: &entries,
            });

        let error_scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let fs_module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&meta.desc),
                source: wgpu::ShaderSource::Glsl {
                    shader: Cow::Borrowed(&meta.glsl_source),
                    stage: wgpu::naga::ShaderStage::Fragment,
                    defines: &[],
                },
            });
        if let Some(err) = pollster::block_on(error_scope.pop()) {
            return Err(format!("GLSL compile error in '{}': {}", meta.desc, err));
        }

        let target_format = match meta.components {
            1 => wgpu::TextureFormat::R16Float,
            2 => wgpu::TextureFormat::Rg16Float,
            _ => wgpu::TextureFormat::Rgba16Float,
        };

        let pipeline = create_fs_pipeline(
            &self.device,
            &meta.desc,
            &self.vs_module,
            &fs_module,
            "main",
            &bgl,
            target_format,
        );

        Ok(CompiledPass {
            meta,
            pipeline,
            bind_group_layout: bgl,
            target_format,
        })
    }

    pub fn process_to_yuv420p10(
        &mut self,
        pixels: &[u8],
        src_w: u32,
        src_h: u32,
        src_stride: u32,
        pixel_fmt: InputPixelFormat,
        shader_list: &str,
        target_w: u32,
        target_h: u32,
    ) -> Result<Yuv420p10Frame, String> {
        match self.process_frame(
            pixels,
            src_w,
            src_h,
            src_stride,
            pixel_fmt,
            shader_list,
            target_w,
            target_h,
            OutputFormat::Avif,
        )? {
            GpuOutputFrame::Yuv420p10(f) => Ok(f),
            _ => unreachable!(),
        }
    }

    pub fn process_frame(
        &mut self,
        pixels: &[u8],
        src_w: u32,
        src_h: u32,
        src_stride: u32,
        pixel_fmt: InputPixelFormat,
        shader_list: &str,
        target_w: u32,
        target_h: u32,
        output_fmt: OutputFormat,
    ) -> Result<GpuOutputFrame, String> {
        let (out_w, out_h) = compute_target_size(src_w, src_h, target_w, target_h);

        self.get_or_compile_chain(shader_list)?;

        // 1. Upload source 8-bit texture
        let raw_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("src_rgba8"),
            size: wgpu::Extent3d {
                width: src_w,
                height: src_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });

        let row_bytes = (src_w as usize) * 4;
        let aligned_bpr = align_to(row_bytes, wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
        if src_stride as usize == aligned_bpr && pixels.len() >= aligned_bpr * (src_h as usize) {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &raw_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &pixels[..aligned_bpr * (src_h as usize)],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(aligned_bpr as u32),
                    rows_per_image: Some(src_h),
                },
                wgpu::Extent3d {
                    width: src_w,
                    height: src_h,
                    depth_or_array_layers: 1,
                },
            );
        } else {
            let mut packed = vec![0u8; aligned_bpr * (src_h as usize)];
            for row in 0..(src_h as usize) {
                let s_off = row * (src_stride as usize);
                let d_off = row * aligned_bpr;
                if s_off + row_bytes > pixels.len() {
                    return Err("Input pixel buffer too small".to_string());
                }
                packed[d_off..d_off + row_bytes]
                    .copy_from_slice(&pixels[s_off..s_off + row_bytes]);
            }
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &raw_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &packed,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(aligned_bpr as u32),
                    rows_per_image: Some(src_h),
                },
                wgpu::Extent3d {
                    width: src_w,
                    height: src_h,
                    depth_or_array_layers: 1,
                },
            );
        }

        let raw_view = raw_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("anime4k_encoder"),
            });

        // 2. Convert 8-bit BGR0/RGBA -> Rgba16Float NATIVE & MAIN
        let native_entry = create_rt(&self.device, "NATIVE", src_w, src_h, wgpu::TextureFormat::Rgba16Float);
        let main_init = create_rt(&self.device, "MAIN", src_w, src_h, wgpu::TextureFormat::Rgba16Float);
        let mode_val: [u32; 4] = [
            if pixel_fmt == InputPixelFormat::Bgr0 { 1 } else { 0 },
            0,
            0,
            0,
        ];
        let mode_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("upload_mode"),
                contents: u32_slice_as_bytes(&mode_val),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let upload_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("upload_bg"),
            layout: &self.upload_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&raw_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: mode_buf.as_entire_binding(),
                },
            ],
        });
        run_fullscreen_pass(&mut encoder, "to_native", &self.upload_pipeline, &upload_bg, &native_entry.view);
        run_fullscreen_pass(&mut encoder, "to_main", &self.upload_pipeline, &upload_bg, &main_init.view);

        let mut textures: HashMap<String, TexEntry> = HashMap::new();
        textures.insert("NATIVE".to_string(), native_entry);
        textures.insert("MAIN".to_string(), main_init);

        // 3. Execute MAIN passes, then PREKERNEL passes
        let chain = self
            .chain_cache
            .get(shader_list)
            .ok_or_else(|| "Compiled shader chain missing".to_string())?;

        execute_stage_passes(
            &self.device,
            &self.linear_sampler,
            &mut encoder,
            &chain.main_passes,
            &mut textures,
            (out_w, out_h),
        )?;

        execute_stage_passes(
            &self.device,
            &self.linear_sampler,
            &mut encoder,
            &chain.prekernel_passes,
            &mut textures,
            (out_w, out_h),
        )?;

        // 4. Final Catmull-Rom resize if MAIN != OUTPUT
        let main_now = textures
            .get("MAIN")
            .ok_or_else(|| "MAIN texture missing".to_string())?;
        let final_entry = if main_now.width != out_w || main_now.height != out_h {
            let resized = create_rt(
                &self.device,
                "FINAL_4K",
                out_w,
                out_h,
                wgpu::TextureFormat::Rgba16Float,
            );
            let src_params: [f32; 4] = [
                main_now.width as f32,
                main_now.height as f32,
                1.0 / (main_now.width as f32),
                1.0 / (main_now.height as f32),
            ];
            let src_buf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("resize_params"),
                    contents: f32_slice_as_bytes(&src_params),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("resize_bg"),
                layout: &self.resize_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&main_now.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: src_buf.as_entire_binding(),
                    },
                ],
            });
            run_fullscreen_pass(&mut encoder, "final_resize", &self.resize_pipeline, &bg, &resized.view);
            resized
        } else {
            textures.remove("MAIN").unwrap()
        };

        // 5. Convert & readback according to target format
        let yuv_params: [f32; 4] = [
            out_w as f32,
            out_h as f32,
            1.0 / (out_w as f32),
            1.0 / (out_h as f32),
        ];
        let yuv_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("yuv_params"),
                contents: f32_slice_as_bytes(&yuv_params),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let yuv_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("yuv_bg"),
            layout: &self.yuv_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&final_entry.view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: yuv_buf.as_entire_binding(),
                },
            ],
        });

        match output_fmt {
            OutputFormat::Webp => {
                let rgba_tex = create_rt_readback(
                    &self.device,
                    "RGBA8",
                    out_w,
                    out_h,
                    wgpu::TextureFormat::Rgba8Unorm,
                );
                run_fullscreen_pass(
                    &mut encoder,
                    "to_rgba8",
                    &self.rgba8_pipeline,
                    &yuv_bg,
                    &rgba_tex.view,
                );
                let unpadded_bpr = (out_w as usize) * 4;
                let padded_bpr =
                    align_to(unpadded_bpr, wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
                let stage = create_readback_buffer(
                    &self.device,
                    "rgba8_stage",
                    (padded_bpr * out_h as usize) as u64,
                );
                copy_plane(
                    &mut encoder,
                    &rgba_tex.texture,
                    &stage,
                    padded_bpr as u32,
                    out_w,
                    out_h,
                );
                self.queue.submit(Some(encoder.finish()));

                let data = read_stage_buffer(
                    &self.device,
                    &stage,
                    padded_bpr,
                    unpadded_bpr,
                    out_h as usize,
                )?;
                Ok(GpuOutputFrame::Rgba8 {
                    width: out_w,
                    height: out_h,
                    data,
                })
            }
            OutputFormat::Avif => {
                let uv_w = out_w / 2;
                let uv_h = out_h / 2;
                let y_tex = create_rt_readback(
                    &self.device,
                    "Y10",
                    out_w,
                    out_h,
                    wgpu::TextureFormat::R16Uint,
                );
                let u_tex = create_rt_readback(
                    &self.device,
                    "U10",
                    uv_w,
                    uv_h,
                    wgpu::TextureFormat::R16Uint,
                );
                let v_tex = create_rt_readback(
                    &self.device,
                    "V10",
                    uv_w,
                    uv_h,
                    wgpu::TextureFormat::R16Uint,
                );

                run_fullscreen_pass(&mut encoder, "yuv_y", &self.yuv_y_pipeline, &yuv_bg, &y_tex.view);
                run_fullscreen_pass(&mut encoder, "yuv_u", &self.yuv_u_pipeline, &yuv_bg, &u_tex.view);
                run_fullscreen_pass(&mut encoder, "yuv_v", &self.yuv_v_pipeline, &yuv_bg, &v_tex.view);

                let y_bpr =
                    align_to((out_w as usize) * 2, wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
                let uv_bpr =
                    align_to((uv_w as usize) * 2, wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);

                let y_stage = create_readback_buffer(
                    &self.device,
                    "y_stage",
                    (y_bpr * out_h as usize) as u64,
                );
                let u_stage = create_readback_buffer(
                    &self.device,
                    "u_stage",
                    (uv_bpr * uv_h as usize) as u64,
                );
                let v_stage = create_readback_buffer(
                    &self.device,
                    "v_stage",
                    (uv_bpr * uv_h as usize) as u64,
                );

                copy_plane(&mut encoder, &y_tex.texture, &y_stage, y_bpr as u32, out_w, out_h);
                copy_plane(&mut encoder, &u_tex.texture, &u_stage, uv_bpr as u32, uv_w, uv_h);
                copy_plane(&mut encoder, &v_tex.texture, &v_stage, uv_bpr as u32, uv_w, uv_h);

                self.queue.submit(Some(encoder.finish()));

                let y_data = read_stage_buffer(
                    &self.device,
                    &y_stage,
                    y_bpr,
                    (out_w as usize) * 2,
                    out_h as usize,
                )?;
                let u_data = read_stage_buffer(
                    &self.device,
                    &u_stage,
                    uv_bpr,
                    (uv_w as usize) * 2,
                    uv_h as usize,
                )?;
                let v_data = read_stage_buffer(
                    &self.device,
                    &v_stage,
                    uv_bpr,
                    (uv_w as usize) * 2,
                    uv_h as usize,
                )?;

                Ok(GpuOutputFrame::Yuv420p10(Yuv420p10Frame {
                    width: out_w,
                    height: out_h,
                    y: y_data,
                    u: u_data,
                    v: v_data,
                }))
            }
        }
    }
}

fn execute_stage_passes(
    device: &wgpu::Device,
    sampler: &wgpu::Sampler,
    encoder: &mut wgpu::CommandEncoder,
    passes: &[CompiledPass],
    textures: &mut HashMap<String, TexEntry>,
    output_size: (u32, u32),
) -> Result<(), String> {
    for pass in passes {
        let mut sizes: HashMap<String, (u32, u32)> = HashMap::with_capacity(textures.len() + 2);
        for (name, tex) in textures.iter() {
            sizes.insert(name.clone(), (tex.width, tex.height));
        }
        if let Some(&(mw, mh)) = sizes.get("MAIN") {
            sizes.insert("HOOKED".to_string(), (mw, mh));
        }
        sizes.insert("OUTPUT".to_string(), output_size);

        if let Some(ref when_expr) = pass.meta.when_expr {
            let cond = eval_rpn(when_expr, &sizes)?;
            if cond == 0.0 {
                continue;
            }
        }

        let (hooked_w, hooked_h) = *sizes.get("MAIN").unwrap();
        let target_w = match pass.meta.width_expr {
            Some(ref expr) => (eval_rpn(expr, &sizes)?.round() as i64).max(1) as u32,
            None => hooked_w,
        };
        let target_h = match pass.meta.height_expr {
            Some(ref expr) => (eval_rpn(expr, &sizes)?.round() as i64).max(1) as u32,
            None => hooked_h,
        };

        let mut params = [[0.0f32; 4]; 16];
        let mut bound_names: Vec<&str> = Vec::with_capacity(pass.meta.binds.len());
        for (i, bname) in pass.meta.binds.iter().enumerate() {
            let resolved = if bname == "HOOKED" { "MAIN" } else { bname.as_str() };
            let entry = textures.get(resolved).ok_or_else(|| {
                format!(
                    "Pass '{}' references unbound texture '{}'",
                    pass.meta.desc, bname
                )
            })?;
            params[i] = [
                entry.width as f32,
                entry.height as f32,
                1.0 / (entry.width as f32),
                1.0 / (entry.height as f32),
            ];
            bound_names.push(resolved);
        }

        let flat_params: [f32; 64] = unsafe { std::mem::transmute(params) };
        let ubo = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tex_params_ubo"),
            contents: f32_slice_as_bytes(&flat_params),
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let mut bg_entries = Vec::with_capacity(bound_names.len() + 2);
        bg_entries.push(wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Sampler(sampler),
        });
        bg_entries.push(wgpu::BindGroupEntry {
            binding: 1,
            resource: ubo.as_entire_binding(),
        });
        for (i, resolved) in bound_names.iter().enumerate() {
            let entry = textures.get(*resolved).unwrap();
            bg_entries.push(wgpu::BindGroupEntry {
                binding: (i + 2) as u32,
                resource: wgpu::BindingResource::TextureView(&entry.view),
            });
        }

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&pass.meta.desc),
            layout: &pass.bind_group_layout,
            entries: &bg_entries,
        });

        let dest_name = pass
            .meta
            .save
            .as_deref()
            .map(|s| if s == "HOOKED" { "MAIN" } else { s })
            .unwrap_or("MAIN")
            .to_string();

        // Always allocate a fresh destination texture if it is also bound as input (ping-pong safety)
        // or if dimensions/format differ.
        let need_new = bound_names.iter().any(|&b| b == dest_name)
            || match textures.get(&dest_name) {
                Some(t) => t.width != target_w || t.height != target_h || t.format != pass.target_format,
                None => true,
            };

        if need_new {
            let new_rt = create_rt(device, &dest_name, target_w, target_h, pass.target_format);
            run_fullscreen_pass(encoder, &pass.meta.desc, &pass.pipeline, &bind_group, &new_rt.view);
            textures.insert(dest_name, new_rt);
        } else {
            let existing = textures.get(&dest_name).unwrap();
            run_fullscreen_pass(encoder, &pass.meta.desc, &pass.pipeline, &bind_group, &existing.view);
        }
    }
    Ok(())
}

pub fn compute_target_size(src_w: u32, src_h: u32, target_w: u32, target_h: u32) -> (u32, u32) {
    let (w, h) = if target_w > 0 && target_h > 0 {
        (target_w, target_h)
    } else {
        // Fit inside 4K (3840x2160) preserving aspect ratio; never downscale if already >= 4K
        let max_w = 3840.0f64;
        let max_h = 2160.0f64;
        let sw = src_w as f64;
        let sh = src_h as f64;
        if sw >= max_w || sh >= max_h {
            (src_w, src_h)
        } else {
            let scale = (max_w / sw).min(max_h / sh);
            ((sw * scale).round() as u32, (sh * scale).round() as u32)
        }
    };
    // Ensure even dimensions for YUV 4:2:0
    ((w & !1).max(2), (h & !1).max(2))
}

fn create_fs_pipeline(
    device: &wgpu::Device,
    label: &str,
    vs: &wgpu::ShaderModule,
    fs: &wgpu::ShaderModule,
    fs_entry: &str,
    bgl: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(bgl)],
        immediate_size: 0,
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: vs,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: fs,
            entry_point: Some(fs_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn create_rt(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> TexEntry {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    TexEntry {
        texture,
        view,
        width,
        height,
        format,
    }
}

fn create_rt_readback(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> TexEntry {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    TexEntry {
        texture,
        view,
        width,
        height,
        format,
    }
}

fn create_readback_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}

fn copy_plane(
    encoder: &mut wgpu::CommandEncoder,
    tex: &wgpu::Texture,
    buf: &wgpu::Buffer,
    bpr: u32,
    width: u32,
    height: u32,
) {
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bpr),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

fn read_stage_buffer(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
    padded_bpr: usize,
    unpadded_bpr: usize,
    rows: usize,
) -> Result<Vec<u8>, String> {
    let slice = buffer.slice(..);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| format!("GPU poll error: {:?}", e))?;
    rx.recv()
        .map_err(|e| format!("GPU map recv error: {}", e))?
        .map_err(|e| format!("GPU buffer map failed: {:?}", e))?;

    let view = slice
        .get_mapped_range()
        .map_err(|e| format!("GPU map range error: {:?}", e))?;
    let out = if padded_bpr == unpadded_bpr {
        view[..unpadded_bpr * rows].to_vec()
    } else {
        let mut buf = vec![0u8; unpadded_bpr * rows];
        for r in 0..rows {
            let s = r * padded_bpr;
            let d = r * unpadded_bpr;
            buf[d..d + unpadded_bpr].copy_from_slice(&view[s..s + unpadded_bpr]);
        }
        buf
    };
    drop(view);
    buffer.unmap();
    Ok(out)
}

fn run_fullscreen_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
    target_view: &wgpu::TextureView,
) {
    let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target_view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    rpass.set_pipeline(pipeline);
    rpass.set_bind_group(0, bind_group, &[]);
    rpass.draw(0..3, 0..1);
}

fn align_to(value: usize, alignment: usize) -> usize {
    (value + alignment - 1) & !(alignment - 1)
}

fn f32_slice_as_bytes(data: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data)) }
}

fn u32_slice_as_bytes(data: &[u32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data)) }
}
