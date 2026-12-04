// The ocean texture: soft light and dark mottling over the Canvas background fill, a fine
// paper grain, faint wandering stain lines, and a tint towards the edges of the board (a
// vignette).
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
    // x: stain strength; the rest is padding.
    stains: vec4<f32>,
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
