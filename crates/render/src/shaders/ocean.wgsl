// The ocean texture: soft light and dark mottling over the Canvas background fill, a fine
// paper grain, faint wandering stain lines, and a tint towards the edges of the board (a
// vignette). The paper style draws aged paper from the same settings instead (`paper_style`).
// Noise is evaluated in Canvas units, so it is the same on screen and in export, and it uses
// integer hashing so software and hardware adapters agree closely.

struct Ocean {
    canvas_size: vec2<f32>,
    strength: f32,
    scale: f32,
    origin: vec2<f32>,
    light: vec4<f32>,
    dark: vec4<f32>,
    vignette_color: vec4<f32>,
    // x: grain amount, y: grain size, z: vignette strength, w: vignette width.
    paper: vec4<f32>,
    // x: stain strength; y: 1 for the paper style, 0 for mottled; the rest is padding.
    stains: vec4<f32>,
    // The water (in the paper style, the paper) colour, linear.
    water: vec4<f32>,
};

@group(1) @binding(0) var<uniform> ocean: Ocean;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) canvas: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VertexOut {
    // Two triangles covering the Canvas rectangle.
    var corners = array<vec2<f32>, 6>(
        vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
        vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
    );
    let canvas = ocean.origin + corners[i] * ocean.canvas_size;
    var out: VertexOut;
    out.position = to_clip(canvas);
    out.canvas = canvas;
    return out;
}

fn hash(cell: vec2<i32>) -> f32 {
    var h = bitcast<u32>(cell.x) * 374761393u + bitcast<u32>(cell.y) * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h & 0xffffffu) / 16777216.0;
}

fn value_noise(p: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(p));
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash(cell);
    let b = hash(cell + vec2(1, 0));
    let c = hash(cell + vec2(0, 1));
    let d = hash(cell + vec2(1, 1));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

// Lightens towards `light` for a positive amount and darkens towards `dark` for a negative
// one; premultiplied. Blending is linear, where white reads far stronger than black, so
// lightening is scaled down to balance.
fn tone(amount: f32) -> vec4<f32> {
    if (amount >= 0.0) {
        return ocean.light * (amount * 0.35);
    }
    return ocean.dark * -amount;
}

// Premultiplied `top` over premultiplied `bottom`.
fn over(top: vec4<f32>, bottom: vec4<f32>) -> vec4<f32> {
    return top + bottom * (1.0 - top.a);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Canvas units per screen pixel, taken here where control flow is uniform.
    let pixel = max(length(dpdx(in.canvas)), length(dpdy(in.canvas)));
    if (ocean.stains.y > 0.5) {
        return paper_style(in.canvas, pixel);
    }
    let p = in.canvas / ocean.scale;
    let n = value_noise(p / 180.0) * 0.6
        + value_noise(p / 60.0) * 0.3
        + value_noise(p / 20.0) * 0.1;
    var color = tone(clamp((n - 0.5) * 2.0, -1.0, 1.0) * ocean.strength);

    // Grain: one random value per speck, in Canvas units, so it holds still as the view moves.
    let grain = ocean.paper.x;
    if (grain > 0.0) {
        let speck = hash(vec2<i32>(floor(in.canvas / ocean.paper.y)) + vec2(7919, 104729));
        color = over(tone((speck - 0.5) * 2.0 * grain), color);
    }

    // Stains: the faint tide marks of old parchment. They are contour lines of a slow noise
    // field, warped by finer noise so they wobble, so they wander, curve and close on
    // themselves. Each line is darkest at its edge and fades into a faint stain on one side,
    // varies in width, and is speckled; a second noise fades whole stretches out, so only
    // some of each line shows. Widths are kept in Canvas units.
    let stains = ocean.stains.x;
    let warp = vec2(value_noise(p / 45.0), value_noise(p / 45.0 + vec2(31.0, 71.0))) - vec2(0.5);
    let fine = vec2(value_noise(p / 11.0 + vec2(5.0, 3.0)), value_noise(p / 11.0 + vec2(17.0, 29.0)))
        - vec2(0.5);
    let q = p + warp * 40.0 + fine * 7.0;
    let field = (value_noise(q / 520.0) * 0.75 + value_noise(q / 190.0) * 0.25) * 4.5;
    let slope = length(vec2(dpdx(field), dpdy(field)))
        / max(length(vec2(dpdx(in.canvas.x), dpdy(in.canvas.y))), 1e-6);
    if (stains > 0.0) {
        let band = fract(field);
        // Distance in Canvas units to the line on the band's low side, and to the one above.
        let below = band / max(slope, 1e-6);
        let above = (1.0 - band) / max(slope, 1e-6);
        let width = mix(4.0, 14.0, value_noise(p / 90.0 + vec2(11.0, 5.0)));
        let edge = 1.0 - smoothstep(width * 0.2, width, min(below, above));
        // The faint stain spreads from each line into the band above it.
        let wash = (1.0 - smoothstep(0.0, 70.0, below)) * 0.35;
        let shown = smoothstep(0.38, 0.68, value_noise(p / 340.0 + vec2(53.0, 17.0)));
        let speckle = 0.25 + 1.5 * hash(vec2<i32>(floor(in.canvas / 2.0)) + vec2(4241, 977));
        // Patchy along its length, like a smudge rather than a drawn line.
        let patchy = smoothstep(0.2, 0.8, value_noise(p / 55.0 + vec2(91.0, 13.0)));
        let mark = max(edge * (0.35 + 0.65 * patchy), wash) * speckle * shown * stains * 0.4;
        color = over(ocean.dark * clamp(mark, 0.0, 1.0), color);
    }

    // Vignette: strongest in the corners, where both edges are near, fading inward over a
    // share of the width from the left and right edges and of the height from the others.
    let vignette = ocean.paper.z;
    if (vignette > 0.0) {
        let local = in.canvas - ocean.origin;
        let reach = ocean.paper.w * ocean.canvas_size;
        let edge = min(local, ocean.canvas_size - local);
        let near = vec2(1.0) - clamp(edge / reach, vec2(0.0), vec2(1.0));
        let both = 1.0 - (1.0 - near.x * near.x) * (1.0 - near.y * near.y);
        // Stained edges are uneven: the large noise breaks the tint's inner boundary up.
        let ragged = clamp(both * (0.75 + 0.5 * value_noise(in.canvas / 140.0)), 0.0, 1.0);
        color = over(ocean.vignette_color * (ragged * vignette), color);
    }
    return color;
}

// The paper style. Every part moves one number along a colour ramp, from `light` through the
// paper (`water`) and the burnt edge (`vignette_color`) to `dark`, as on aged paper, where
// the corners, specks and tide lines all turn the same warm brown. The parts are:
// - an oval vignette, 0 in the middle, 1 at the middle of each edge and about 1.41 in the
//   corners, whose boundary wobbles with slow noise while its amount stays smooth;
// - soft cloudy washes from domain-warped gradient noise (`strength`, `scale`);
// - a sandy grain clumped into patches, with sparse dark specks (`paper.x`, `paper.y`); each
//   layer fades out once its features are smaller than a pixel, so the zoomed-out paper
//   averages to its tone instead of turning to static;
// - a few large water stains: where a slow, warped noise field rises above a level, a tide
//   line hugs the edge and fades inward, and some stretches of edge are faded out.
// Ramp colours mix in sRGB, as an image editor would.

fn gradient(cell: vec2<i32>) -> vec2<f32> {
    let a = hash(cell + vec2(23757, 314187)) * 6.2831853;
    return vec2(cos(a), sin(a));
}

// Gradient noise, about -0.7 to 0.7.
fn perlin(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = dot(gradient(i), f);
    let b = dot(gradient(i + vec2(1, 0)), f - vec2(1.0, 0.0));
    let c = dot(gradient(i + vec2(0, 1)), f - vec2(0.0, 1.0));
    let d = dot(gradient(i + vec2(1, 1)), f - vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(start: vec2<f32>, octaves: i32) -> f32 {
    var p = start;
    var sum = 0.0;
    var amplitude = 0.5;
    for (var i = 0; i < octaves; i++) {
        sum += amplitude * perlin(p);
        p = mat2x2<f32>(1.6, 1.2, -1.2, 1.6) * p + vec2(17.1, 9.3);
        amplitude *= 0.5;
    }
    return sum;
}

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let k = max(c, vec3(0.0));
    return select(1.055 * pow(k, vec3(1.0 / 2.4)) - 0.055, k * 12.92, k <= vec3(0.0031308));
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

// Light (0), paper (0.25), edge (0.75), dark (1); sRGB in and out.
fn ramp(amount: f32) -> vec3<f32> {
    let t = clamp(amount, 0.0, 1.0);
    let light = to_srgb(ocean.light.rgb);
    let paper = to_srgb(ocean.water.rgb);
    let edge = to_srgb(ocean.vignette_color.rgb);
    let dark = to_srgb(ocean.dark.rgb);
    if (t < 0.25) {
        return mix(light, paper, t / 0.25);
    }
    if (t < 0.75) {
        return mix(paper, edge, (t - 0.25) / 0.5);
    }
    return mix(edge, dark, (t - 0.75) / 0.25);
}

fn paper_style(canvas: vec2<f32>, pixel: f32) -> vec4<f32> {
    let half_size = 0.5 * ocean.canvas_size;
    let local = canvas - ocean.origin;
    let d = (local - half_size) / half_size;

    let r = length(d) + fbm(canvas / 900.0 + vec2(3.0, 7.0), 3) * 0.22;
    let inner = max(0.0, 1.0 - 2.0 * ocean.paper.w);
    let vignette = pow(clamp((r - inner) / (1.41421356 - inner), 0.0, 1.0), 1.35);

    let ms = canvas / ocean.scale;
    let warp = vec2(fbm(ms / 1400.0, 3), fbm(ms / 1400.0 + vec2(5.2, 1.3), 3)) * 500.0;
    let washes = fbm((ms + warp) / 650.0, 5);

    let grain_size = ocean.paper.y;
    let gs = canvas / grain_size;
    let fine_fade = clamp(grain_size * 1.2 / pixel - 0.2, 0.0, 1.0);
    let mid_fade = clamp(grain_size * 5.0 / pixel - 0.2, 0.0, 1.0);
    let clump = 0.6 + 0.8 * (perlin(gs / 9.0 + vec2(41.0, 3.0)) + 0.5);
    let grain = (perlin(gs) * 0.6 + perlin(gs * 0.5 + vec2(9.0, 2.0)) * 0.4) * clump * fine_fade
        + fbm(gs / 8.0 + vec2(3.0, 91.0), 3) * 0.75 * mid_fade;
    let speck = smoothstep(0.82, 0.98, value_noise(gs * 0.7 + vec2(77.0, 31.0)))
        * smoothstep(0.1, 0.4, perlin(canvas / 300.0 + vec2(13.0, 5.0)) + 0.3) * fine_fade;

    let sw = vec2(fbm(canvas / 700.0 + vec2(19.0, 2.0), 3), fbm(canvas / 700.0 + vec2(4.0, 23.0), 3))
        * 220.0;
    let field = fbm((canvas + sw) / 2300.0 + vec2(9.3, 0.0), 4);
    let slope = length(vec2(dpdx(field), dpdy(field))) / max(pixel, 1e-6);
    // Canvas units inside the stain's edge; negative outside.
    let dist = (field - 0.06) / max(slope, 1e-7);
    let inside = smoothstep(-1.5 * pixel, 1.5 * pixel, dist);
    let tide = exp(-max(dist, 0.0) / 22.0) * 0.8 + exp(-max(dist, 0.0) / 220.0) * 0.45;
    let shown = smoothstep(-0.05, 0.2, fbm(canvas / 500.0 + vec2(61.0, 7.0), 3) + 0.1);
    let stain = inside * (tide * shown - 0.12);

    let grain_amount = ocean.paper.x;
    let t = 0.25
        + vignette * ocean.paper.z * 0.62
        + washes * ocean.strength * 0.8
        + grain * grain_amount * (0.7 + 0.1 * vignette)
        + speck * grain_amount * 0.22
        + stain * ocean.stains.x * 0.2;
    return vec4(to_linear(ramp(t)), 1.0);
}
