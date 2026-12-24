//! Video on the GPU. Each stream owns one texture that every new frame
//! overwrites. Going through iced's `image` instead meant a new atlas entry per
//! frame, uploaded in the background: at most one frame in flight, so 60 fps
//! streams were shown choppy.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use iced::widget::shader::{self, Viewport};
use iced::{Element, Length, Rectangle, mouse, wgpu};

use crate::Msg;
use crate::sala::Quadro;

/// Corner radius of the picture, in logical pixels.
const RAIO: f32 = 8.0;
/// See [`Desenho::trim`].
const VIDA: u8 = 30;

/// A received frame, cheap to clone.
#[derive(Debug, Clone)]
pub struct Imagem {
    pub quadro: Arc<Quadro>,
    /// Tells a new frame from the one already on the GPU.
    versao: u64,
    /// Which stream this is (owner + screen or camera).
    chave: u64,
}

impl Imagem {
    pub fn nova(quadro: Quadro) -> Self {
        static VERSAO: AtomicU64 = AtomicU64::new(1);
        let mut h = std::hash::DefaultHasher::new();
        (&quadro.dono, quadro.de_tela).hash(&mut h);
        Self {
            quadro: Arc::new(quadro),
            versao: VERSAO.fetch_add(1, Ordering::Relaxed),
            chave: h.finish(),
        }
    }
}

pub fn superficie<'a>(imagem: Imagem, largura: Length, altura: Length) -> Element<'a, Msg> {
    shader::Shader::new(Programa(imagem))
        .width(largura)
        .height(altura)
        .into()
}

struct Programa(Imagem);

impl<M> shader::Program<M> for Programa {
    type State = ();
    type Primitive = Imagem;

    fn draw(&self, _: &(), _: mouse::Cursor, _: Rectangle) -> Imagem {
        self.0.clone()
    }
}

struct Textura {
    textura: wgpu::Texture,
    medidas: wgpu::Buffer,
    ligacao: wgpu::BindGroup,
    tamanho: (u32, u32),
    versao: u64,
    /// Frames left before it is thrown away.
    vida: u8,
}

pub struct Desenho {
    pipeline: wgpu::RenderPipeline,
    formato: wgpu::TextureFormat,
    filtro: wgpu::Sampler,
    texturas: HashMap<u64, Textura>,
}

impl shader::Pipeline for Desenho {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let modulo = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("video"),
            source: wgpu::ShaderSource::Wgsl(include_str!("superficie.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("video"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &modulo,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &modulo,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        Self {
            pipeline,
            // Same color handling as the window, so the bytes come out unchanged.
            formato: if format.is_srgb() {
                wgpu::TextureFormat::Rgba8UnormSrgb
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
            filtro: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            texturas: HashMap::new(),
        }
    }

    /// Runs after each frame of any window: a stream no window has drawn for a
    /// while frees its texture. Not at once, because the main window's frames
    /// also come here while the stream is in a window of its own.
    fn trim(&mut self) {
        self.texturas
            .retain(|_, t| t.vida.checked_sub(1).map(|v| t.vida = v).is_some());
    }
}

impl shader::Primitive for Imagem {
    type Pipeline = Desenho;

    fn prepare(
        &self,
        desenho: &mut Desenho,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let q = &*self.quadro;
        let tamanho = (q.largura, q.altura);
        let limite = device.limits().max_texture_dimension_2d;
        let bytes = q.largura as usize * q.altura as usize * 4;
        // wgpu aborts the app on an invalid upload.
        if bytes == 0 || q.rgba.len() < bytes || tamanho.0.max(tamanho.1) > limite {
            return;
        }
        if desenho
            .texturas
            .get(&self.chave)
            .is_none_or(|t| t.tamanho != tamanho)
        {
            let t = desenho.cria(device, tamanho);
            desenho.texturas.insert(self.chave, t);
        }
        let Some(t) = desenho.texturas.get_mut(&self.chave) else {
            return;
        };
        t.vida = VIDA;
        let escala = viewport.scale_factor();
        let medidas = [
            bounds.width * escala,
            bounds.height * escala,
            q.largura as f32,
            q.altura as f32,
            RAIO * escala,
            0.0,
            0.0,
            0.0,
        ];
        let medidas: Vec<u8> = medidas.iter().flat_map(|f| f.to_ne_bytes()).collect();
        queue.write_buffer(&t.medidas, 0, &medidas);
        if t.versao == self.versao {
            return;
        }
        t.versao = self.versao;
        queue.write_texture(
            t.textura.as_image_copy(),
            &q.rgba[..bytes],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(q.largura * 4),
                rows_per_image: None,
            },
            t.textura.size(),
        );
        super::video::conta_exibido();
    }

    fn draw(&self, desenho: &Desenho, passo: &mut wgpu::RenderPass<'_>) -> bool {
        if let Some(t) = desenho.texturas.get(&self.chave) {
            passo.set_pipeline(&desenho.pipeline);
            passo.set_bind_group(0, &t.ligacao, &[]);
            passo.draw(0..3, 0..1);
        }
        true
    }
}

impl Desenho {
    fn cria(&self, device: &wgpu::Device, tamanho: (u32, u32)) -> Textura {
        let textura = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("video"),
            size: wgpu::Extent3d {
                width: tamanho.0,
                height: tamanho.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.formato,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let medidas = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("video"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ligacao = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("video"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: medidas.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &textura.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.filtro),
                },
            ],
        });
        Textura {
            textura,
            medidas,
            ligacao,
            tamanho,
            versao: 0,
            vida: VIDA,
        }
    }
}
