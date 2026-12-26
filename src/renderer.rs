use std::sync::Arc;
use winit::window::Window;
use wgpu::util::DeviceExt;

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Everything the renderer needs to draw a frame.
pub struct RenderResources {
    pub scene_pipeline: wgpu::RenderPipeline,
    /// Alpha-blended cutout pipeline for leaves/glass (same shader, blended).
    pub cutout_pipeline: wgpu::RenderPipeline,
    pub water_pipeline: wgpu::RenderPipeline,
    pub post_pipeline: wgpu::RenderPipeline,
    /// Plume directional sky pass.
    pub sky_pipeline: wgpu::RenderPipeline,
    pub sky_bind_group: wgpu::BindGroup,
    /// Screen-space HUD (crosshair + hotbar) pipeline.
    pub hud_pipeline: wgpu::RenderPipeline,
    pub hud_bind_group: wgpu::BindGroup,
    pub hud_instance_buffer: wgpu::Buffer,
    pub hud_instance_capacity: u32,
    pub scene_view: wgpu::TextureView,
    pub water_view: wgpu::TextureView,
    pub scene_view_texture: wgpu::Texture,
    pub water_view_texture: wgpu::Texture,
    pub depth_view: wgpu::TextureView,
    pub depth_texture: wgpu::Texture,
    pub depth_sample_view: wgpu::TextureView,
    pub depth_sample_texture: wgpu::Texture,
    pub scene_bind_group: wgpu::BindGroup,
    pub water_bind_group: wgpu::BindGroup,
    pub post_bind_group: wgpu::BindGroup,
    pub camera_buffer: wgpu::Buffer,
    pub scene_size: (u32, u32),
    /// Full-resolution output texture DLSS writes into.
    pub dlss_output_texture: wgpu::Texture,
    pub dlss_output_view: wgpu::TextureView,
    /// Motion-vector target (Rg16Float) for DLSS.
    pub dlss_motion_texture: wgpu::Texture,
    pub dlss_motion_view: wgpu::TextureView,
    /// Internal render size used for the DLSS path.
    pub dlss_render_size: (u32, u32),
    pub dlss_output_size: (u32, u32),
    /// Fullscreen blit pipeline + bind group (presents the final image to the
    /// surface). The bind group samples the DLSS output texture.
    pub blit_pipeline: wgpu::RenderPipeline,
    pub blit_bind_group: wgpu::BindGroup,
    /// A second blit bind group sampling the plain post output (DLSS-off path).
    pub blit_bind_group_post: wgpu::BindGroup,
    /// Minimap texture (updated from the CPU) and its blit bind group.
    pub minimap_texture: wgpu::Texture,
    pub minimap_bind_group: wgpu::BindGroup,
    /// Dedicated post-process output target (post reads water_view, so it needs
    /// its own target to write into).
    pub post_texture: wgpu::Texture,
    pub post_view: wgpu::TextureView,
    /// Directional shadow map (depth-only) and the pipeline that renders the
    /// scene depth from the sun's point of view.
    pub shadow_texture: wgpu::Texture,
    pub shadow_view: wgpu::TextureView,
    pub shadow_pipeline: wgpu::RenderPipeline,
    pub shadow_sampler: wgpu::Sampler,
    /// Bind group for the shadow pass (camera + atlas + sampler, no shadow map).
    pub shadow_bind_group: wgpu::BindGroup,
}

pub async fn create_device(window: &Arc<Window>) -> (wgpu::Device, wgpu::Queue, wgpu::Surface<'static>, wgpu::TextureFormat, wgpu::Adapter, wgpu::SurfaceConfiguration) {
    let instance = wgpu::Instance::default();
    let surface = instance.create_surface(Arc::clone(window)).unwrap();
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })
        .await
        .unwrap();

    let (device, queue) = adapter
        .request_device(
            &wgpu::DeviceDescriptor {
                label: Some("voxel_device"),
                ..Default::default()
            },
            None,
        )
        .await
        .unwrap();

    let caps = surface.get_capabilities(&adapter);
    let format = caps.formats[0];

    // Report which GPU backend/adapter is actually in use.
    let info = adapter.get_info();
    eprintln!(
        "[gpu] backend={:?} name={:?} device_type={:?} driver={:?}",
        info.backend, info.name, info.device_type, info.driver
    );

    let size = window.inner_size();
    // On wasm winit's inner_size is 0x0 until a resize event arrives; use the
    // canvas' real backing-store size so the surface is configured correctly.
    let size = if cfg!(target_arch = "wasm32") && (size.width == 0 || size.height == 0) {
        crate::wasm_canvas_size()
    } else {
        size
    };
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        format,
        width: size.width.max(1),
        height: size.height.max(1),
        // Present mode: default to Immediate (no vsync) because the Windows
        // compositor was throttling this fast game to half the refresh rate
        // (~31fps). The GPU renders far faster than the display, so uncapped is
        // smooth. VOXEL_VSYNC=1 restores vsync (Fifo).
        present_mode: if cfg!(target_arch = "wasm32") || crate::env_is("VOXEL_VSYNC") {
            wgpu::PresentMode::Fifo
        } else {
            wgpu::PresentMode::Immediate
        },
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
        // Frame latency 1 avoids the Windows/DWM "half-rate vsync" artifact
        // (which caps a fast game to exactly half the refresh rate, e.g. 30fps
        // on a 60Hz display).
        desired_maximum_frame_latency: 1,
    };
    surface.configure(&device, &config);

    (device, queue, surface, format, adapter, config)
}

fn create_depth_texture(device: &wgpu::Device, width: u32, height: u32) -> (wgpu::TextureView, wgpu::Texture) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth_texture"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (view, tex)
}

/// A second depth texture that the water shader samples (a copy of the scene
/// depth, so there is no read-write hazard during the water pass).
fn create_depth_sample_texture(device: &wgpu::Device, width: u32, height: u32) -> (wgpu::TextureView, wgpu::Texture) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth_sample_texture"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (view, tex)
}

/// Write an RGBA buffer to a BMP file for debugging (no external crates).
#[allow(dead_code)]
fn write_rgba_png(path: &str, width: u32, height: u32, rgba: &[u8]) {
    use std::io::Write;
    let row_size = (width * 3).div_ceil(4) * 4;
    let pixel_data_size = row_size * height;
    let file_size = 54 + pixel_data_size;
    let mut out = Vec::with_capacity(file_size as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&pixel_data_size.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..height).rev() {
        let mut row = Vec::with_capacity(row_size as usize);
        for x in 0..width {
            let i = ((y * width + x) * 4) as usize;
            row.push(rgba[i + 2]);
            row.push(rgba[i + 1]);
            row.push(rgba[i]);
        }
        while row.len() < row_size as usize { row.push(0); }
        out.extend_from_slice(&row);
    }
    if let Ok(mut f) = std::fs::File::create(path) { let _ = f.write_all(&out); }
}

fn create_atlas(device: &wgpu::Device, queue: &wgpu::Queue) -> (wgpu::TextureView, wgpu::TextureView, wgpu::Sampler) {
    let data = crate::textures::build_atlas();
    let normal_data = crate::textures::build_normal_atlas();
    let mips = crate::textures::mip_levels();
    let size = wgpu::Extent3d {
        width: crate::textures::ATLAS_W,
        height: crate::textures::ATLAS_H,
        depth_or_array_layers: 1,
    };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("block_atlas"),
        size,
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let color_levels = crate::textures::generate_mips(&data, crate::textures::ATLAS_W, crate::textures::ATLAS_H);
    for (level, bytes) in color_levels.iter().enumerate() {
        let w = (crate::textures::ATLAS_W >> level).max(1);
        let h = (crate::textures::ATLAS_H >> level).max(1);
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &tex,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());

    // Normal map atlas (linear, not sRGB).
    let ntex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("block_normal_atlas"),
        size,
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let normal_levels = crate::textures::generate_mips(&normal_data, crate::textures::ATLAS_W, crate::textures::ATLAS_H);
    for (level, bytes) in normal_levels.iter().enumerate() {
        let w = (crate::textures::ATLAS_W >> level).max(1);
        let h = (crate::textures::ATLAS_H >> level).max(1);
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &ntex,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }
    let nview = ntex.create_view(&wgpu::TextureViewDescriptor::default());

    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("atlas_sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        // Nearest mipmap selection avoids blending between atlas tiles at
        // coarse levels (which produced bright seam lines along block edges).
        // Linear within a level keeps the texture itself smooth.
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    (view, nview, sampler)
}

/// Build all render resources for the given surface size.
pub fn create_resources(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    surface_format: wgpu::TextureFormat,
    width: u32,
    height: u32,
) -> RenderResources {
    let (width, height) = (width.max(1), height.max(1));

    // Internal render resolution. When DLSS is available we render the scene at
    // a reduced resolution and let DLSS reconstruct the full-res image; this is
    // the whole point of DLSS. The offscreen targets are therefore low-res and
    // in a linear (non-sRGB) format DLSS expects.
    let dlss_scale = 0.667f32;
    let rw = ((width as f32 * dlss_scale) as u32).max(1);
    let rh = ((height as f32 * dlss_scale) as u32).max(1);
    let offscreen_format = wgpu::TextureFormat::Rgba8Unorm;

    // Offscreen scene colour target (low-res, linear).
    let scene_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene_texture"),
        size: wgpu::Extent3d { width: rw, height: rh, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: offscreen_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let scene_view = scene_texture.create_view(&wgpu::TextureViewDescriptor::default());

    // Second colour target: water composites into this (it samples scene_view,
    // so it cannot write to the same texture).
    let water_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("water_texture"),
        size: wgpu::Extent3d { width: rw, height: rh, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: offscreen_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let water_view = water_texture.create_view(&wgpu::TextureViewDescriptor::default());

    let (depth_view, depth_texture) = create_depth_texture(device, rw, rh);
    let (depth_sample_view, depth_sample_texture) = create_depth_sample_texture(device, rw, rh);

    // --- Directional sun shadow map ---
    // A depth-only texture rendered from the sun's point of view. The scene
    // shader samples it to darken surfaces occluded from the sun, giving real
    // cast shadows (trees, terrain, blocks) rather than only baked AO.
    const SHADOW_SIZE: u32 = 2048;
    let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadow_map"),
        size: wgpu::Extent3d { width: SHADOW_SIZE, height: SHADOW_SIZE, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let shadow_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("shadow_sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        compare: Some(wgpu::CompareFunction::LessEqual),
        ..Default::default()
    });

    let (atlas_view, normal_view, atlas_sampler) = create_atlas(device, queue);

    // --- Scene pipeline ---
    let scene_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("voxel_scene_shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
    });

    let scene_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene_bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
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
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                count: None,
            },
        ],
    });

    let camera_uniform = CameraUniform {
        view_proj: perspective(1.0, 0.1, 1000.0),
        inv_view_proj: perspective(1.0, 0.1, 1000.0),
        cam_pos: [0.0, 0.0, 0.0, 0.0],
        time: [0.0, 0.0, 0.0, 0.0],
        screen: [rw as f32, rh as f32, 1.0 / rw as f32, 1.0 / rh as f32],
        light_view_proj: identity4(),
        water_style: [0.0, 0.0, 0.0, 0.0],
    };
    let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("camera_uniform"),
        contents: bytemuck::cast_slice(&[camera_uniform]),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let scene_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene_bind_group"),
        layout: &scene_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: camera_buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&atlas_sampler) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&normal_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&shadow_view) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&shadow_sampler) },
        ],
    });

    let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("scene_pl"),
        bind_group_layouts: &[&scene_bgl],
        push_constant_ranges: &[],
    });

    let scene_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("scene_pipeline"),
        layout: Some(&scene_layout),
        vertex: wgpu::VertexState {
            module: &scene_shader,
            entry_point: "vs_main",
            buffers: &[mesh_vertex_buffer_layout()],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &scene_shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: offscreen_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });

    // Cutout pipeline: same shader as the scene, but alpha-blended and with
    // depth writes disabled so leaves/glass blend over what's behind them.
    let cutout_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("cutout_pipeline"),
        layout: Some(&scene_layout),
        vertex: wgpu::VertexState {
            module: &scene_shader,
            entry_point: "vs_main",
            buffers: &[mesh_vertex_buffer_layout()],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &scene_shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: offscreen_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            // Write depth for cutout foliage/glass so leaves and lily pads
            // occlude each other and the water pass (which depth-tests against
            // this buffer) doesn't paint over floating lily pads.
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });

    // --- Water pipeline (deferred: samples scene colour + depth for SSR) ---
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("scene_sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });

    let water_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("water_shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("water.wgsl").into()),
    });

    let water_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("water_bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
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
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 6,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                count: None,
            },
        ],
    });

    // Plume's water normal map (assets/plume/water-normal.png, linear + repeat).
    let water_normal_data = crate::textures::decode_plume_normal();
    let water_normal_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("water_normal_map"),
        size: wgpu::Extent3d { width: 256, height: 256, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &water_normal_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &water_normal_data,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(256 * 4),
            rows_per_image: Some(256),
        },
        wgpu::Extent3d { width: 256, height: 256, depth_or_array_layers: 1 },
    );
    let water_normal_view = water_normal_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let water_normal_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("water_normal_sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });

    let water_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("water_bind_group"),
        layout: &water_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: camera_buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&scene_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&depth_sample_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&sampler) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&water_normal_view) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&water_normal_sampler) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&shadow_view) },
            wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&shadow_sampler) },
        ],
    });

    let water_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("water_pl"),
        bind_group_layouts: &[&water_bgl],
        push_constant_ranges: &[],
    });

    let water_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("water_pipeline"),
        layout: Some(&water_layout),
        vertex: wgpu::VertexState {
            module: &water_shader,
            entry_point: "vs_main",
            buffers: &[mesh_vertex_buffer_layout()],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &water_shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: offscreen_format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            // Water tests against the scene depth but must NOT write it, because
            // the shader also samples the depth texture (read-write hazard).
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });

    // --- Post-process pipeline (Plume-derived grade) ---
    let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("plume_tonemap"),
        source: wgpu::ShaderSource::Wgsl(include_str!("tonemap.wgsl").into()),
    });

    let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("post_bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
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

    let post_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("post_bind_group"),
        layout: &post_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&water_view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            wgpu::BindGroupEntry { binding: 2, resource: camera_buffer.as_entire_binding() },
        ],
    });

    let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("post_pl"),
        bind_group_layouts: &[&post_bgl],
        push_constant_ranges: &[],
    });

    let post_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("post_pipeline"),
        layout: Some(&post_layout),
        vertex: wgpu::VertexState {
            module: &post_shader,
            entry_point: "vs_main",
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &post_shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: offscreen_format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });

    // --- Sky pipeline (Plume directional sky) ---
    let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("plume_sky"),
        source: wgpu::ShaderSource::Wgsl(include_str!("sky.wgsl").into()),
    });
    // Plume cloud noise texture (512x512, repeat-sampled for procedural clouds).
    let cloud_noise_data = crate::textures::decode_plume_cloud_noise();
    let cloud_noise_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cloud_noise"),
        size: wgpu::Extent3d { width: 512, height: 512, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &cloud_noise_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &cloud_noise_data,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(512 * 4),
            rows_per_image: Some(512),
        },
        wgpu::Extent3d { width: 512, height: 512, depth_or_array_layers: 1 },
    );
    let cloud_noise_view = cloud_noise_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let cloud_noise_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("cloud_noise_sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });

    let sky_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sky_bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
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
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let sky_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky_bind_group"),
        layout: &sky_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: camera_buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&cloud_noise_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&cloud_noise_sampler) },
        ],
    });
    let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sky_pl"),
        bind_group_layouts: &[&sky_bgl],
        push_constant_ranges: &[],
    });
    let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sky_pipeline"),
        layout: Some(&sky_layout),
        vertex: wgpu::VertexState {
            module: &sky_shader,
            entry_point: "vs_main",
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &sky_shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: offscreen_format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Always,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });

    // --- HUD pipeline (crosshair + hotbar) ---
    let hud_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("hud_shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("hud.wgsl").into()),
    });
    let hud_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("hud_bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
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
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let hud_uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("hud_uniform"),
        contents: bytemuck::cast_slice(&[[0.0f32, 1.777, 0.0, 0.0]]),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    // Minimap: a small texture updated from the CPU heightmap and drawn over
    // the frame with the blit pipeline/linear sampler.
    const MINIMAP_TEX: u32 = 768;
    let minimap_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("minimap_texture"),
        size: wgpu::Extent3d { width: MINIMAP_TEX, height: MINIMAP_TEX, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let minimap_view = minimap_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let hud_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("hud_sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let hud_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("hud_bind_group"),
        layout: &hud_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: hud_uniform.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&minimap_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&hud_sampler) },
        ],
    });
    let hud_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("hud_pl"),
        bind_group_layouts: &[&hud_bgl],
        push_constant_ranges: &[],
    });
    let hud_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("hud_pipeline"),
        layout: Some(&hud_layout),
        vertex: wgpu::VertexState {
            module: &hud_shader,
            entry_point: "vs_main",
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<[f32; 12]>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &[
                    wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x2 },
                    wgpu::VertexAttribute { offset: 8, shader_location: 1, format: wgpu::VertexFormat::Float32x2 },
                    wgpu::VertexAttribute { offset: 16, shader_location: 2, format: wgpu::VertexFormat::Float32x4 },
                    wgpu::VertexAttribute { offset: 32, shader_location: 3, format: wgpu::VertexFormat::Float32x4 },
                ],
            }],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &hud_shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: surface_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });
    // Instance buffer sized for the HUD: crosshair + hotbar + the bitmap-font
    // FPS/system-info overlay (each glyph pixel is a small quad, ~2000+ quads).
    let hud_instance_capacity = 8192u32;
    let hud_instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("hud_instances"),
        size: (hud_instance_capacity as usize * std::mem::size_of::<[f32; 12]>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    // --- DLSS render targets ---
    // The scene/water/depth targets above are already the low-res DLSS input.
    // We only need a full-res output texture and a motion-vector target.
    let dlss_output_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("dlss_output"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        // DLSS writes its result through a storage image (UAV), so the output
        // texture must be usable as a storage binding — otherwise NGX cannot
        // write to it and the presented frame is black.
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let dlss_output_view = dlss_output_texture.create_view(&wgpu::TextureViewDescriptor::default());

    let dlss_motion_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("dlss_motion"),
        size: wgpu::Extent3d { width: rw, height: rh, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg16Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let dlss_motion_view = dlss_motion_texture.create_view(&wgpu::TextureViewDescriptor::default());

    // --- Post-process output target (low-res) ---
    let post_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("post_texture"),
        size: wgpu::Extent3d { width: rw, height: rh, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: offscreen_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let post_view = post_texture.create_view(&wgpu::TextureViewDescriptor::default());

    // --- Blit pipeline (present final image to the surface) ---
    let blit_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("blit_shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("blit.wgsl").into()),
    });
    let blit_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("blit_bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let blit_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("blit_pl"),
        bind_group_layouts: &[&blit_bgl],
        push_constant_ranges: &[],
    });
    let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("blit_pipeline"),
        layout: Some(&blit_layout),
        vertex: wgpu::VertexState {
            module: &blit_shader,
            entry_point: "vs_main",
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &blit_shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: surface_format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });
    let blit_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("blit_sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let blit_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("blit_bind_group"),
        layout: &blit_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&dlss_output_view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&blit_sampler) },
        ],
    });
    let blit_bind_group_post = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("blit_bind_group_post"),
        layout: &blit_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&post_view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&blit_sampler) },
        ],
    });

    let minimap_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("minimap_bind_group"),
        layout: &blit_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&minimap_view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&blit_sampler) },
        ],
    });

    // --- Directional sun shadow map ---
    // (texture + sampler created earlier, before the scene bind group)
    // Shadow pass pipeline: depth-only, renders opaque geometry from the sun.
    // It only needs the camera/light uniform (binding 0), so it uses its own
    // minimal bind-group layout — binding the shadow map as a resource while
    // also rendering into it would be a usage conflict.
    // Shadow pass bind group: camera uniform + atlas + sampler (so `fs_shadow`
    // can alpha-cutout plant/leaf silhouettes). It must NOT include the shadow
    // map itself — the shadow view is the depth attachment of this pass, and a
    // texture cannot be both a render target and a sampled resource in one pass.
    let shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("shadow_bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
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
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let shadow_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shadow_bind_group"),
        layout: &shadow_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: camera_buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&atlas_sampler) },
        ],
    });
    let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow_pl"),
        bind_group_layouts: &[&shadow_bgl],
        push_constant_ranges: &[],
    });
    let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("shadow_pipeline"),
        layout: Some(&shadow_layout),
        vertex: wgpu::VertexState {
            module: &scene_shader,
            entry_point: "vs_shadow",
            buffers: &[mesh_vertex_buffer_layout()],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &scene_shader,
            entry_point: "fs_shadow",
            // The shadow pass has no color attachment (depth only); the
            // fragment shader only discards transparent pixels.
            targets: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 2.0,
                clamp: 0.0,
            },
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });
    RenderResources {
        scene_pipeline,
        cutout_pipeline,
        water_pipeline,
        post_pipeline,
        sky_pipeline,
        sky_bind_group,
        hud_pipeline,
        hud_bind_group,
        hud_instance_buffer,
        hud_instance_capacity,
        scene_view,
        water_view,
        scene_view_texture: scene_texture,
        water_view_texture: water_texture,
        depth_view,
        depth_texture,
        depth_sample_view,
        depth_sample_texture,
        scene_bind_group,
        water_bind_group,
        post_bind_group,
        camera_buffer,
        scene_size: (rw, rh),
        dlss_output_texture,
        dlss_output_view,
        dlss_motion_texture,
        dlss_motion_view,
        dlss_render_size: (rw, rh),
        dlss_output_size: (width, height),
        blit_pipeline,
        blit_bind_group,
        blit_bind_group_post,
        minimap_texture,
        minimap_bind_group,
        post_texture,
        post_view,
        shadow_texture,
        shadow_view,
        shadow_pipeline,
        shadow_sampler,
        shadow_bind_group,
    }
}

fn mesh_vertex_buffer_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<crate::mesh::Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x3 },
            wgpu::VertexAttribute { offset: std::mem::size_of::<[f32; 3]>() as u64, shader_location: 1, format: wgpu::VertexFormat::Float32x3 },
            wgpu::VertexAttribute { offset: std::mem::size_of::<[f32; 6]>() as u64, shader_location: 2, format: wgpu::VertexFormat::Float32x2 },
            wgpu::VertexAttribute { offset: std::mem::size_of::<[f32; 8]>() as u64, shader_location: 3, format: wgpu::VertexFormat::Float32 },
            wgpu::VertexAttribute { offset: std::mem::size_of::<[f32; 9]>() as u64, shader_location: 4, format: wgpu::VertexFormat::Float32 },
        ],
    }
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform {
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub cam_pos: [f32; 4],
    pub time: [f32; 4],
    pub screen: [f32; 4],
    /// World -> sun light-space matrix used to sample the shadow map.
    pub light_view_proj: [[f32; 4]; 4],
    /// x = water style blend: 0.0 = forest-green lake, 1.0 = turquoise.
    pub water_style: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PostUniforms {
    pub exposure: f32,
    pub gamma: f32,
    pub saturation: f32,
}

/// Load `vkGetInstanceProcAddr` directly from the Vulkan loader DLL.
fn load_vk_get_instance_proc_addr() -> *mut std::ffi::c_void {
    // Leak the library so the function pointer stays valid for the process.
    #[cfg(target_arch = "wasm32")]
    return std::ptr::null_mut();
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(lib) = unsafe { libloading::Library::new("vulkan-1.dll") } {
        if let Ok(f) = unsafe {
            lib.get::<unsafe extern "system" fn() -> *mut std::ffi::c_void>(b"vkGetInstanceProcAddr\0")
        } {
            let ptr = *f as *mut std::ffi::c_void;
            std::mem::forget(lib);
            return ptr;
        }
    }
    std::ptr::null_mut()
}

/// Load `vkGetDeviceProcAddr` directly from the Vulkan loader DLL.
fn load_vk_get_device_proc_addr() -> *mut std::ffi::c_void {
    #[cfg(target_arch = "wasm32")]
    return std::ptr::null_mut();
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(lib) = unsafe { libloading::Library::new("vulkan-1.dll") } {
        if let Ok(f) = unsafe {
            lib.get::<unsafe extern "system" fn() -> *mut std::ffi::c_void>(b"vkGetDeviceProcAddr\0")
        } {
            let ptr = *f as *mut std::ffi::c_void;
            std::mem::forget(lib);
            return ptr;
        }
    }
    std::ptr::null_mut()
}

/// Extract the raw Vulkan handles from a wgpu device/adapter and initialise
/// NGX (DLSS) on them. Returns true if DLSS was successfully initialised.
pub fn init_dlss_vulkan(
    device: &wgpu::Device,
    adapter: &wgpu::Adapter,
    dlss: &mut crate::dlss::DlssInstance,
) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (device, adapter, dlss);
        return false; // NGX/Vulkan DLLs don't exist on the web.
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
    use wgpu::hal::api::Vulkan;
    use std::ffi::c_void;
    use ash::vk::Handle;

    // SAFETY: as_hal is unsafe because the returned handles are only valid while
    // the wgpu objects are alive. We use them immediately to init NGX.
    unsafe {
        // Get the raw device handle.
        let raw_device = match device.as_hal::<Vulkan, _, _>(|d| {
            d.map(|d| d.raw_device().handle().as_raw() as usize as *mut c_void)
        }) {
            Some(Some(h)) => h,
            _ => {
                eprintln!("[dlss] device is not Vulkan; DLSS unavailable");
                return false;
            }
        };
        // Get the raw physical device + instance + vkGetInstanceProcAddr.
        let hal_pair = adapter.as_hal::<Vulkan, _, _>(|a| {
            a.map(|a| {
                let inst = a.shared_instance().raw_instance();
                // Load vkGetInstanceProcAddr / vkGetDeviceProcAddr straight from
                // the Vulkan loader so they match the instance wgpu created.
                let get_proc = load_vk_get_instance_proc_addr();
                let get_dev_proc = load_vk_get_device_proc_addr();
                (
                    a.raw_physical_device().as_raw() as usize as *mut c_void,
                    inst.handle().as_raw() as usize as *mut c_void,
                    get_proc,
                    get_dev_proc,
                )
            })
        });
        let (raw_physical, raw_instance, get_proc, get_dev_proc) = match hal_pair {
            Some(t) => t,
            None => return false,
        };

        dlss.init_vulkan(raw_instance, raw_physical, raw_device, get_proc, get_dev_proc)
    }
    }
    #[cfg(target_arch = "wasm32")]
    false
}
/// Create the DLSS feature on the device. Returns true on success.
#[allow(dead_code)]
pub fn create_dlss_feature(
    device: &wgpu::Device,
    dlss: &mut crate::dlss::DlssInstance,
    render_w: u32,
    render_h: u32,
    target_w: u32,
    target_h: u32,
) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (device, dlss, render_w, render_h, target_w, target_h);
        return false; // NGX/Vulkan DLLs don't exist on the web.
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
    use wgpu::hal::api::Vulkan;
    use ash::vk::Handle;
    use std::ffi::c_void;

    let raw_device = unsafe {
        device.as_hal::<Vulkan, _, _>(|d| {
            d.map(|d| d.raw_device().handle().as_raw() as usize as *mut c_void)
        })
    };
    let Some(Some(raw_device)) = raw_device else {
        return false;
    };
    // Creation can pass a null command buffer.
    dlss.create_feature(
        raw_device,
        std::ptr::null_mut(),
        render_w,
        render_h,
        target_w,
        target_h,
    )
    }
    #[cfg(target_arch = "wasm32")]
    false
}

pub fn perspective(fov_radians: f32, near: f32, far: f32) -> [[f32; 4]; 4] {
    let f = 1.0 / (fov_radians / 2.0).tan();
    let mut m = [[0.0f32; 4]; 4];
    m[0][0] = f / 1.777;
    m[1][1] = f;
    m[2][2] = far / (near - far);
    m[2][3] = (far * near) / (near - far);
    m[3][2] = -1.0;
    m
}

/// Orthographic projection for the directional sun shadow map. Maps a box of
/// half-extent `extent` around the origin to clip space (wgpu 0..1 depth).
pub fn orthographic(extent: f32, near: f32, far: f32) -> [[f32; 4]; 4] {
    let mut m = [[0.0f32; 4]; 4];
    m[0][0] = 1.0 / extent;
    m[1][1] = 1.0 / extent;
    m[2][2] = 1.0 / (near - far);
    m[2][3] = near / (near - far);
    m[3][3] = 1.0;
    m
}

pub fn identity4() -> [[f32; 4]; 4] {
    let mut m = [[0.0f32; 4]; 4];
    m[0][0] = 1.0;
    m[1][1] = 1.0;
    m[2][2] = 1.0;
    m[3][3] = 1.0;
    m
}

/// Multiply two row-major 4x4 matrices (a * b).
pub fn mul4(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut r = [[0.0f32; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[i][k] * b[k][j];
            }
            r[i][j] = s;
        }
    }
    r
}

/// Invert a 4x4 matrix (row-major). Returns identity if singular.
pub fn invert4(m: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut inv = [[0.0f32; 4]; 4];
    inv[0][0] = m[1][1] * m[2][2] * m[3][3] - m[1][1] * m[2][3] * m[3][2]
        - m[2][1] * m[1][2] * m[3][3] + m[2][1] * m[1][3] * m[3][2]
        + m[3][1] * m[1][2] * m[2][3] - m[3][1] * m[1][3] * m[2][2];
    inv[1][0] = -m[1][0] * m[2][2] * m[3][3] + m[1][0] * m[2][3] * m[3][2]
        + m[2][0] * m[1][2] * m[3][3] - m[2][0] * m[1][3] * m[3][2]
        - m[3][0] * m[1][2] * m[2][3] + m[3][0] * m[1][3] * m[2][2];
    inv[2][0] = m[1][0] * m[2][1] * m[3][3] - m[1][0] * m[2][3] * m[3][1]
        - m[2][0] * m[1][1] * m[3][3] + m[2][0] * m[1][3] * m[3][1]
        + m[3][0] * m[1][1] * m[2][3] - m[3][0] * m[1][3] * m[2][1];
    inv[3][0] = -m[1][0] * m[2][1] * m[3][2] + m[1][0] * m[2][2] * m[3][1]
        + m[2][0] * m[1][1] * m[3][2] - m[2][0] * m[1][2] * m[3][1]
        - m[3][0] * m[1][1] * m[2][2] + m[3][0] * m[1][2] * m[2][1];
    inv[0][1] = -m[0][1] * m[2][2] * m[3][3] + m[0][1] * m[2][3] * m[3][2]
        + m[2][1] * m[0][2] * m[3][3] - m[2][1] * m[0][3] * m[3][2]
        - m[3][1] * m[0][2] * m[2][3] + m[3][1] * m[0][3] * m[2][2];
    inv[1][1] = m[0][0] * m[2][2] * m[3][3] - m[0][0] * m[2][3] * m[3][2]
        - m[2][0] * m[0][2] * m[3][3] + m[2][0] * m[0][3] * m[3][2]
        + m[3][0] * m[0][2] * m[2][3] - m[3][0] * m[0][3] * m[2][2];
    inv[2][1] = -m[0][0] * m[2][1] * m[3][3] + m[0][0] * m[2][3] * m[3][1]
        + m[2][0] * m[0][1] * m[3][3] - m[2][0] * m[0][3] * m[3][1]
        - m[3][0] * m[0][1] * m[2][3] + m[3][0] * m[0][3] * m[2][1];
    inv[3][1] = m[0][0] * m[2][1] * m[3][2] - m[0][0] * m[2][2] * m[3][1]
        - m[2][0] * m[0][1] * m[3][2] + m[2][0] * m[0][2] * m[3][1]
        + m[3][0] * m[0][1] * m[2][2] - m[3][0] * m[0][2] * m[2][1];
    inv[0][2] = m[0][1] * m[1][2] * m[3][3] - m[0][1] * m[1][3] * m[3][2]
        - m[1][1] * m[0][2] * m[3][3] + m[1][1] * m[0][3] * m[3][2]
        + m[3][1] * m[0][2] * m[1][3] - m[3][1] * m[0][3] * m[1][2];
    inv[1][2] = -m[0][0] * m[1][2] * m[3][3] + m[0][0] * m[1][3] * m[3][2]
        + m[1][0] * m[0][2] * m[3][3] - m[1][0] * m[0][3] * m[3][2]
        - m[3][0] * m[0][2] * m[1][3] + m[3][0] * m[0][3] * m[1][2];
    inv[2][2] = m[0][0] * m[1][1] * m[3][3] - m[0][0] * m[1][3] * m[3][1]
        - m[1][0] * m[0][1] * m[3][3] + m[1][0] * m[0][3] * m[3][1]
        + m[3][0] * m[0][1] * m[1][3] - m[3][0] * m[0][3] * m[1][1];
    inv[3][2] = -m[0][0] * m[1][1] * m[3][2] + m[0][0] * m[1][2] * m[3][1]
        + m[1][0] * m[0][1] * m[3][2] - m[1][0] * m[0][2] * m[3][1]
        - m[3][0] * m[0][1] * m[1][2] + m[3][0] * m[0][2] * m[1][1];
    inv[0][3] = -m[0][1] * m[1][2] * m[2][3] + m[0][1] * m[1][3] * m[2][2]
        + m[1][1] * m[0][2] * m[2][3] - m[1][1] * m[0][3] * m[2][2]
        - m[2][1] * m[0][2] * m[1][3] + m[2][1] * m[0][3] * m[1][2];
    inv[1][3] = m[0][0] * m[1][2] * m[2][3] - m[0][0] * m[1][3] * m[2][2]
        - m[1][0] * m[0][2] * m[2][3] + m[1][0] * m[0][3] * m[2][2]
        + m[2][0] * m[0][2] * m[1][3] - m[2][0] * m[0][3] * m[1][2];
    inv[2][3] = -m[0][0] * m[1][1] * m[2][3] + m[0][0] * m[1][3] * m[2][1]
        + m[1][0] * m[0][1] * m[2][3] - m[1][0] * m[0][3] * m[2][1]
        - m[2][0] * m[0][1] * m[1][3] + m[2][0] * m[0][3] * m[1][1];
    inv[3][3] = m[0][0] * m[1][1] * m[2][2] - m[0][0] * m[1][2] * m[2][1]
        - m[1][0] * m[0][1] * m[2][2] + m[1][0] * m[0][2] * m[2][1]
        + m[2][0] * m[0][1] * m[1][2] - m[2][0] * m[0][2] * m[1][1];

    let det = m[0][0] * inv[0][0] + m[0][1] * inv[1][0] + m[0][2] * inv[2][0] + m[0][3] * inv[3][0];
    if det.abs() < 1e-12 {
        return [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    }
    let inv_det = 1.0 / det;
    for i in 0..4 {
        for j in 0..4 {
            inv[i][j] *= inv_det;
        }
    }
    inv
}