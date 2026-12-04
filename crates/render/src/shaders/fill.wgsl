// Tessellated vector fills and strokes. Colours arrive linear and premultiplied.
//
// A stroke vertex arrives where it sits on its path, with its normal, and the vertex stage
// moves it out by half its stroke's width, read from `stroke_widths` (ADR 0021), so a width
// change is a write to that table, not a new mesh. The fourth byte of `tex` says which kind a
// vertex is: 1 for a stroke (`STROKE` in `vector/chunk.rs`), else 0. A stroke's `look` is its
// normal as two f16 values and its `tint` its width slot, as a u32. Strokes have no grain,
// mottle or texture, so the fragment stage gets zeros for those.
//
// A fill can carry grain (fine speckle), a mottle (large soft patches of a second colour) and
// a texture (a tiling image). All are worked out from the Canvas position, so they stay put
// under pan and zoom and are the same in every export tile. The settings arrive packed into
// three 4-byte attributes (see `pack_style` and `pack_texture` in `vector/chunk.rs`, which
// this must agree with):
//   look = (grain amount, grain size, mottle contrast, mottle scale), each 0..1;
//   tint = (mottle colour in sRGB, a byte that moves the patches about);
//   tex = (texture slot, texture amount, texture scale, kind). The slot is 0 for no texture,
//         else slot * 255 is one more than its layer in the texture array. The kind byte is 1
//         for a stroke (read in the vertex stage), 2 for a fill whose mottle is cloudy, else 0.
// The sizes and the scales are on log scales: min * pow(max / min, value).
// The three attributes arrive as u32s, their first byte lowest, and a fill's are unpacked here.

@group(1) @binding(0) var fill_textures: texture_2d_array<f32>;
@group(1) @binding(1) var fill_sampler: sampler;
// One width per texel, `WIDTH_ROW` a row (`WIDTH_ROW` in `vector/renderer.rs`).
@group(2) @binding(0) var stroke_widths: texture_2d<f32>;

const WIDTH_ROW: u32 = 1024u;

struct VertexIn {
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) look: u32,
    @location(3) tint: u32,
    @location(4) tex: u32,
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) @interpolate(flat) look: vec4<f32>,
    @location(2) @interpolate(flat) tint: vec4<f32>,
    @location(3) canvas: vec2<f32>,
    @location(4) @interpolate(flat) tex: vec4<f32>,
};

// Four bytes as numbers from 0 to 1, as a Unorm8x4 attribute gives them. Written out because
// GLSL ES 3.0 has no unpackUnorm4x8.
fn unorm_bytes(packed: u32) -> vec4<f32> {
    return vec4<f32>(
        f32(packed & 255u),
        f32((packed >> 8u) & 255u),
        f32((packed >> 16u) & 255u),
        f32(packed >> 24u),
    ) / 255.0;
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    var position = in.position;
    if ((in.tex >> 24u) == 1u) {
        let normal = unpack2x16float(in.look);
        let slot = vec2<i32>(i32(in.tint % WIDTH_ROW), i32(in.tint / WIDTH_ROW));
        let width = textureLoad(stroke_widths, slot, 0).r;
        position = in.position + normal * (width * 0.5);
        out.look = vec4<f32>(0.0);
        out.tint = vec4<f32>(0.0);
        out.tex = vec4<f32>(0.0);
    } else {
        out.look = unorm_bytes(in.look);
        out.tint = unorm_bytes(in.tint);
        out.tex = unorm_bytes(in.tex);
    }
    out.position = to_clip(position);
    out.color = in.color;
    out.canvas = position;
    return out;
}

// A number from 0 to 1 that is the same for every sample in one cell.
fn cell_noise(cell: vec2<i32>) -> f32 {
    var h = bitcast<u32>(cell.x) * 374761393u + bitcast<u32>(cell.y) * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h & 65535u) / 65535.0;
}

// Smooth noise from 0 to 1: the four nearest cell numbers, eased and blended, so there are no
// hard cell edges.
fn smooth_noise(p: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = cell_noise(cell);
    let b = cell_noise(cell + vec2<i32>(1, 0));
    let c = cell_noise(cell + vec2<i32>(0, 1));
    let d = cell_noise(cell + vec2<i32>(1, 1));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Smooth noise at five sizes, each turned against the last so the grid doesn't show; 0 to 1,
// bunched around 0.5.
fn cloud_noise(start: vec2<f32>) -> f32 {
    let turn = mat2x2<f32>(vec2<f32>(0.8, 0.6), vec2<f32>(-0.6, 0.8));
    var p = start;
    var sum = 0.0;
    var amplitude = 0.5;
    var total = 0.0;
    for (var i = 0; i < 5; i++) {
        sum += amplitude * smooth_noise(p + vec2<f32>(f32(i) * 31.0, f32(i) * 17.0));
        total += amplitude;
        p = turn * p * 2.03 + vec2<f32>(17.3, 9.1);
        amplitude *= 0.5;
    }
    return sum / total;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // The derivatives are taken before any branch, so every sample in a quad runs them.
    let pixel = max((abs(dpdx(in.canvas.x)) + abs(dpdy(in.canvas.y))) * 0.5, 0.000001);
    let grain_amount = in.look.x;
    let contrast = in.look.z;
    // The texture's coordinates and their slopes are also taken before any branch. One tile is
    // `tex_scale` Canvas units wide, and the sampler repeats it.
    let tex_scale = 8.0 * pow(625.0, in.tex.z);
    let tex_uv = in.canvas / tex_scale;
    let tex_dx = dpdx(tex_uv);
    let tex_dy = dpdy(tex_uv);
    let layer = i32(round(in.tex.x * 255.0)) - 1;
    if (grain_amount <= 0.0 && contrast <= 0.0 && layer < 0) {
        return in.color;
    }
    var color = in.color;

    if (layer >= 0) {
        // Mid-grey leaves the fill as it is, lighter and darker parts of the image lighten and
        // darken it, and a coloured image tints it. The image is not a replacement for the
        // colour: `amount` only says how far the fill moves towards the image's effect. The
        // gradient is explicit because this branch is not uniform across a quad, and it makes
        // the mip level follow the zoom.
        let layers = i32(textureNumLayers(fill_textures));
        let texel = textureSampleGrad(fill_textures, fill_sampler, tex_uv, min(layer, layers - 1), tex_dx, tex_dy).rgb;
        let factor = mix(vec3<f32>(1.0), texel * 2.0, in.tex.y);
        color = vec4<f32>(min(color.rgb * factor, vec3<f32>(color.a)), color.a);
    }

    if (contrast > 0.0) {
        // Wide soft patches: two sizes of smooth noise, shifted by the seed byte, pushed
        // through a smoothstep so there are clear patches with soft edges, not a haze.
        let scale = 10.0 * pow(500.0, in.look.w);
        let shift = in.tint.w * 255.0 * 7.31;
        let q = in.canvas / scale + vec2<f32>(shift, shift * 0.618);
        // The patch colour takes the fill's alpha, as the fill colour does.
        let other = srgb_to_linear(in.tint.rgb) * color.a;
        if (round(in.tex.w * 255.0) == 2.0) {
            // Cloudy (issue 921): five sizes of noise with no edge, so it reads as the soft
            // tone of old paper; the darker clouds go towards the mottle colour and the
            // lightest lift a little towards a pale cream.
            let n = cloud_noise(q);
            let dark = clamp((n - 0.5) * 2.4 + 0.5, 0.0, 1.0) * contrast;
            color = vec4<f32>(mix(color.rgb, other, dark), color.a);
            let lift = clamp((0.42 - n) * 3.0, 0.0, 1.0) * contrast * 0.25;
            let cream = srgb_to_linear(vec3<f32>(1.0, 0.98, 0.91)) * color.a;
            color = vec4<f32>(mix(color.rgb, cream, lift), color.a);
        } else {
            let n = 0.7 * smooth_noise(q) + 0.3 * smooth_noise(q * 2.3 + vec2<f32>(11.0, 5.0));
            let blot = smoothstep(0.3, 0.7, n) * contrast;
            color = vec4<f32>(mix(color.rgb, other, blot), color.a);
        }
    }

    if (grain_amount > 0.0) {
        let size = 0.25 * pow(64.0, in.look.y);
        // Specks smaller than a pixel would only shimmer, so the grain fades out as it gets there.
        let visible = smoothstep(0.75, 2.0, size / pixel);
        // Fine flecks of the given size, with softer, wider ones under them (the second sample
        // is shifted and turned a little so the two never line up). Blending smooth noise pulls
        // it towards the middle, so it is stretched back out to fill the range from -1 to 1.
        let p = in.canvas / size;
        let fine = smooth_noise(p);
        let broad = smooth_noise(vec2<f32>(p.x * 0.31 + p.y * 0.14, p.y * 0.31 - p.x * 0.14) + 37.0);
        let speck = clamp((0.65 * fine + 0.35 * broad - 0.5) * 3.4, -1.0, 1.0);
        let factor = 1.0 + grain_amount * visible * speck * 0.5;
        color = vec4<f32>(min(color.rgb * factor, vec3<f32>(color.a)), color.a);
    }
    return color;
}
