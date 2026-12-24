// Draws a video frame inside its box: whole picture, rounded corners.
struct Medidas {
    caixa: vec2f,
    video: vec2f,
    raio: f32,
}

@group(0) @binding(0) var<uniform> m: Medidas;
@group(0) @binding(1) var quadro: texture_2d<f32>;
@group(0) @binding(2) var filtro: sampler;

struct Ponto {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Ponto {
    // One triangle that covers the viewport.
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Ponto(vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

@fragment
fn fs(p: Ponto) -> @location(0) vec4f {
    let escala = min(m.caixa.x / m.video.x, m.caixa.y / m.video.y);
    let meio = m.video * escala * 0.5;
    let d = p.uv * m.caixa - m.caixa * 0.5;

    // Four taps inside the pixel: a 1080p frame in a small box would shimmer.
    let uv = d / (meio * 2.0) + 0.5;
    let passo = 0.25 / (meio * 2.0) * step(escala, 1.0);
    var cor = vec3f(0.0);
    cor += textureSampleLevel(quadro, filtro, uv + passo * vec2f(-1.0, -1.0), 0.0).rgb;
    cor += textureSampleLevel(quadro, filtro, uv + passo * vec2f(1.0, -1.0), 0.0).rgb;
    cor += textureSampleLevel(quadro, filtro, uv + passo * vec2f(-1.0, 1.0), 0.0).rgb;
    cor += textureSampleLevel(quadro, filtro, uv + passo * vec2f(1.0, 1.0), 0.0).rgb;

    let q = abs(d) - meio + m.raio;
    let fora = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - m.raio;
    let a = clamp(0.5 - fora, 0.0, 1.0);
    return vec4f(cor * 0.25 * a, a);
}
