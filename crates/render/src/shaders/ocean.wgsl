// The ocean texture: soft light and dark mottling over the Canvas background fill, a fine
// paper grain, faint wandering stain lines, and a tint towards the edges of the board (a
// vignette). The paper style draws aged paper from the same settings instead (`paper_style`),
// and the clouds style cloudy paper (`clouds_style`). Any style can have rows of small wave
// marks drawn over it (`wave_cover`).
// Noise is evaluated in Canvas units, so it is the same on screen and in export, and it uses
// integer hashing so software and hardware adapters agree closely.

struct Ocean {
    canvas_size: vec2<f32>,
    strength: f32,
    scale: f32,
    origin: vec2<f32>,
    // Picks the sheet: mixed into every hash, so each seed draws different noise.
    seed: u32,
    light: vec4<f32>,
    dark: vec4<f32>,
    vignette_color: vec4<f32>,
    // x: grain amount, y: grain size, z: vignette strength, w: vignette width.
    paper: vec4<f32>,
    // x: stain strength; y: 0 for mottled, 1 for the paper style, 2 for clouds; the rest is
    // padding.
    stains: vec4<f32>,
    // The water (in the paper style, the paper) colour, linear.
    water: vec4<f32>,
    // The clouds style: x cloud detail, y cloud coverage, z vignette corners, w vignette mottle.
    clouds: vec4<f32>,
    // The wave marks' colour, linear and premultiplied, with their opacity in its alpha.
    wave_color: vec4<f32>,
    // x, y: spacing along a row and between rows; z: length; w: height. Canvas units.
    wave_grid: vec4<f32>,
    // x: humps; y: line width (Canvas units); z: jitter; w: stagger.
    wave_shape: vec4<f32>,
    // x: pairs; y: 1 when there are wave marks, else 0; the rest is padding.
    wave_more: vec4<f32>,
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
    var h = bitcast<u32>(cell.x) * 374761393u + bitcast<u32>(cell.y) * 668265263u
        + ocean.seed * 2654435761u;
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

// How many stain rims the mottled style's field is cut into: few, so the tide marks are sparse.
const STAIN_BANDS: f32 = 2.88;

// Value noise over four octaves, each turned against the last so the lattice doesn't show;
// 0 to 1, bunched around 0.5.
fn value_fbm(start: vec2<f32>) -> f32 {
    let turn = mat2x2<f32>(vec2(0.8, -0.6), vec2(0.6, 0.8));
    var p = start;
    var sum = 0.0;
    var amplitude = 0.5;
    var total = 0.0;
    for (var i = 0; i < 4; i++) {
        sum += amplitude * value_noise(p + vec2(f32(i) * 17.3));
        total += amplitude;
        p = turn * p * 2.03;
        amplitude *= 0.5;
    }
    return sum / total;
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
    if (ocean.stains.y > 1.5) {
        return with_waves_srgb(clouds_style(in.canvas, pixel), in.canvas, pixel);
    }
    if (ocean.stains.y > 0.5) {
        return with_waves_srgb(paper_style(in.canvas, pixel), in.canvas, pixel);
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

    // Stains: the faint tide marks of old parchment, the dried edges of water stains. They
    // are contour lines of a slow noise field that is warped at a large and a medium scale and
    // jittered finely, so the few lines there are wander, curl and close into loops. Each is a
    // thin rim, firm on its outer side and softer inside, with a faint wash fading from it
    // into the stain; its strength drifts along its length, and a second noise fades whole
    // stretches out, so only some of each rim shows. Widths are kept in Canvas units.
    let stains = ocean.stains.x;
    let w1 = vec2(value_fbm(p / 380.0), value_fbm(p / 380.0 + vec2(19.0, 7.0))) - vec2(0.5);
    var r = p + w1 * 320.0;
    let w2 = vec2(value_fbm(r / 90.0 + vec2(3.0, 9.0)), value_fbm(r / 90.0 + vec2(41.0, 13.0)))
        - vec2(0.5);
    r += w2 * 35.0;
    r += (vec2(value_noise(r / 14.0), value_noise(r / 14.0 + vec2(77.0, 23.0))) - vec2(0.5)) * 3.0;
    // The fbm bunches around 0.5, so it is stretched before being cut into bands; the offset
    // keeps the field positive.
    let field = (value_fbm(r / 700.0) - 0.5) * STAIN_BANDS + 10.0;
    let slope = length(vec2(dpdx(field), dpdy(field)))
        / max(length(vec2(dpdx(in.canvas.x), dpdy(in.canvas.y))), 1e-6);
    if (stains > 0.0) {
        let band = fract(field);
        // Canvas units into the stain from its rim, and to the next rim the other way.
        let inside = band / max(slope, 1e-6);
        let outside = (1.0 - band) / max(slope, 1e-6);
        let width = mix(3.0, 10.8, value_fbm(p / 160.0 + vec2(11.0, 5.0)));
        let rim = max(
            1.0 - smoothstep(0.0, width * 0.35, outside),
            1.0 - smoothstep(width * 0.2, width, inside),
        );
        let wash = exp(-inside / 45.0) * 0.3;
        let shown = smoothstep(0.444, 0.624, value_fbm(p / 520.0 + vec2(53.0, 17.0)));
        let drift = mix(0.35, 1.0, smoothstep(0.25, 0.75, value_noise(p / 140.0 + vec2(91.0, 13.0))));
        let speckle = 0.7 + 0.6 * hash(vec2<i32>(floor(in.canvas / 2.0)) + vec2(4241, 977));
        let mark = max(rim * drift, wash) * speckle * shown * stains * 0.6;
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
    if (ocean.wave_more.y > 0.5) {
        color = over(ocean.wave_color * wave_cover(in.canvas, pixel), color);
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

// The clouds style, ported from the look tuned by hand against a Wonderdraft sea. Every part
// mixes in sRGB, as an image editor would:
// - clouds: fractal value noise whose finer octaves keep `cloud detail` of the one before,
//   pushed away from the water colour by `cloud coverage` and softened by tanh, so washes of
//   `light` and `dark` fill the whole sheet;
// - faint stain lines towards `dark`, from ridged slow noise;
// - a burn towards `vignette_color` along each edge: full at the rim and eased to nothing
//   `vignette width` in, heavier in the corners (`vignette corners`) and deeper under dark
//   clouds (`vignette mottle`);
// - a clumped grain with sparse dark specks, which fades once a speck is under a pixel.

// The size of the clouds at scale 1, in Canvas units.
const CLOUD_SIZE: f32 = 666.0;

// Value noise from -1 to 1.
fn signed_noise(p: vec2<f32>) -> f32 {
    return value_noise(p) * 2.0 - 1.0;
}

// Value noise over `octaves` octaves, each keeping `gain` of the last; -1 to 1.
fn cloud_fbm(start: vec2<f32>, octaves: i32, gain: f32) -> f32 {
    var sum = 0.0;
    var total = 0.0;
    var amplitude = 1.0;
    var f = 1.0;
    for (var i = 0; i < octaves; i++) {
        let o = f32(i);
        sum += amplitude * signed_noise(start * f + vec2(o * 17.3, -o * 9.1));
        total += amplitude;
        f *= 2.03;
        amplitude *= gain;
    }
    return sum / total;
}

fn clouds_style(canvas: vec2<f32>, pixel: f32) -> vec4<f32> {
    let local = canvas - ocean.origin;
    let water = to_srgb(ocean.water.rgb);
    let light = to_srgb(ocean.light.rgb);
    let dark = to_srgb(ocean.dark.rgb);
    let edge = to_srgb(ocean.vignette_color.rgb);
    var color = water;

    let raw = cloud_fbm(local / (CLOUD_SIZE * ocean.scale), 7, ocean.clouds.x) * ocean.clouds.y;
    let c = tanh(raw) * ocean.strength;
    if (c > 0.0) {
        color = mix(color, light, min(c, 1.0));
    } else {
        color = mix(color, dark, min(-c, 1.0));
    }

    let stains = ocean.stains.x;
    if (stains > 0.0) {
        let n = cloud_fbm(local / 1075.0 + vec2(40.0, -20.0), 3, 0.5) * 0.5;
        let ridge = max(0.0, 1.0 - abs(n) * 28.0);
        color = mix(color, dark, ridge * ridge * stains * 0.35);
    }

    let vignette = ocean.paper.z;
    if (vignette > 0.0) {
        let reach = ocean.paper.w;
        let n = local / ocean.canvas_size;
        let jx = signed_noise(local / 179.0 + vec2(0.0, 9.0)) * 0.015;
        let jy = signed_noise(local / 179.0 + vec2(5.0, 0.0)) * 0.015;
        let gx = smoothstep(0.0, 1.0, 1.0 - (min(n.x, 1.0 - n.x) + jx) / reach);
        let gy = smoothstep(0.0, 1.0, 1.0 - (min(n.y, 1.0 - n.y) + jy) / reach);
        let corners = ocean.clouds.z;
        var t = max(gx, gy) * (1.0 - corners * 0.5) + gx * gy * corners;
        t *= 1.0 - ocean.clouds.w * tanh(raw) * 0.6;
        color = mix(color, edge, clamp(t * vignette, 0.0, 1.0));
    }

    let grain = ocean.paper.x;
    if (grain > 0.0) {
        let size = ocean.paper.y;
        let fade = clamp(size * 1.2 / pixel - 0.2, 0.0, 1.0);
        let gs = local / size;
        let fine = signed_noise(gs * 1.7) * 0.6 + signed_noise(gs * 0.6 + vec2(50.0, 0.0)) * 0.4;
        var k = fine * grain * 26.0 / 255.0;
        let speck = signed_noise(gs * 2.0 + vec2(300.0, -300.0));
        if (speck > 0.93) {
            k -= (speck - 0.93) * 600.0 * grain / 255.0;
        }
        color += vec3(k * fade);
    }
    return vec4(to_linear(clamp(color, vec3(0.0), vec3(1.0))), 1.0);
}

// Wave marks: rows of short wavy strokes over the water. Row `r` lies `spacing.y * r` down;
// every other row is shifted along by `stagger`, and every row by a little at random. Each
// mark strays from its place by up to `jitter` of a cell and has its own length, crest count,
// height, strength, phase and width; its height tapers off at the ends so it reads as drawn
// by hand. Some get a second mark just above or below (`pairs`).

// A random number from 0 to 1 for a cell of the wave grid and a salt.
fn wave_hash(row: i32, column: i32, salt: i32) -> f32 {
    return hash(vec2<i32>(column * 31 + salt * 7919, row * 17 + salt * 104729));
}

// How much of the mark with the given centre and seed salts covers `p`, times its strength.
fn wave_mark(p: vec2<f32>, centre: vec2<f32>, row: i32, column: i32, salt: i32, pixel: f32) -> f32 {
    let length_ = ocean.wave_grid.z * (0.6 + 0.8 * wave_hash(row, column, salt));
    let humps = max(0.5, ocean.wave_shape.x * (0.7 + 0.6 * wave_hash(row, column, salt + 1)));
    let amp = ocean.wave_grid.w * (0.7 + 0.6 * wave_hash(row, column, salt + 2));
    let strength = 0.55 + 0.45 * wave_hash(row, column, salt + 3);
    let phase = select(0.0, 3.14159265, wave_hash(row, column, salt + 4) >= 0.5);
    let width = ocean.wave_shape.y * (0.8 + 0.4 * wave_hash(row, column, salt + 5));

    let start = centre.x - length_ * 0.5;
    let u = (p.x - start) / length_;
    let uc = clamp(u, 0.0, 1.0);
    let k = humps * 6.2831853;
    let taper = sin(3.14159265 * min(1.0, uc * 1.15));
    let lift = amp * (0.4 + 0.6 * taper);
    let y = centre.y - sin(uc * k + phase) * lift;
    var dist: f32;
    if (u >= 0.0 && u <= 1.0) {
        let slope = cos(uc * k + phase) * lift * k / length_;
        dist = abs(p.y - y) / sqrt(1.0 + slope * slope);
    } else {
        dist = length(p - vec2(start + uc * length_, y));
    }
    let px = max(pixel, 1e-4);
    let cover = clamp((width * 0.5 - dist) / px + 0.5, 0.0, 1.0) * min(1.0, width / px);
    return cover * strength;
}

// How strongly the wave marks cover `canvas`, from 0 to 1, before their colour's alpha.
fn wave_cover(canvas: vec2<f32>, pixel: f32) -> f32 {
    let p = canvas - ocean.origin;
    let spacing = ocean.wave_grid.xy;
    let length_ = ocean.wave_grid.z;
    let amp = ocean.wave_grid.w;
    let width = ocean.wave_shape.y;
    let jitter = ocean.wave_shape.z;
    let pairs = ocean.wave_more.x;
    // How many rows and columns away a mark can still reach `p`.
    let rows = i32(clamp(ceil((0.5 * jitter * spacing.y + 0.38 * spacing.y + 1.3 * amp + width)
        / spacing.y), 1.0, 3.0));
    let columns = i32(clamp(ceil((0.5 * jitter * spacing.x + 1.3 * length_ + width) / spacing.x),
        1.0, 3.0));
    let row0 = i32(round(p.y / spacing.y));
    var cover = 0.0;
    for (var dr = -rows; dr <= rows; dr++) {
        let row = row0 + dr;
        let shift = select(0.0, ocean.wave_shape.w, (row & 1) == 1) * spacing.x
            + (wave_hash(row, 0, 90) - 0.5) * spacing.x * 0.3;
        let column0 = i32(round((p.x - shift) / spacing.x));
        for (var dc = -columns; dc <= columns; dc++) {
            let column = column0 + dc;
            let centre = vec2(
                shift + f32(column) * spacing.x + (wave_hash(row, column, 1) - 0.5) * spacing.x * jitter,
                f32(row) * spacing.y + (wave_hash(row, column, 2) - 0.5) * spacing.y * jitter,
            );
            cover = max(cover, wave_mark(p, centre, row, column, 10, pixel));
            if (wave_hash(row, column, 3) < pairs) {
                let side = select(-1.0, 1.0, wave_hash(row, column, 4) < 0.5);
                let twin = centre + vec2(
                    (wave_hash(row, column, 5) - 0.3) * length_ * 0.8,
                    spacing.y * 0.38 * side,
                );
                cover = max(cover, wave_mark(p, twin, row, column, 20, pixel));
            }
        }
    }
    return cover;
}

// Lays the wave marks over an opaque colour by multiplying, in sRGB, as an image editor's
// Multiply layer does: a mark darkens the paper by its colour wherever it lies, so it reads
// as ink on the pale middle and on the burnt edge alike, where a plain colour laid over
// would match the edge and vanish.
fn with_waves_srgb(base: vec4<f32>, canvas: vec2<f32>, pixel: f32) -> vec4<f32> {
    if (ocean.wave_more.y < 0.5) {
        return base;
    }
    let a = ocean.wave_color.a * wave_cover(canvas, pixel);
    if (a <= 0.0) {
        return base;
    }
    let paper = to_srgb(base.rgb);
    let ink = to_srgb(ocean.wave_color.rgb / max(ocean.wave_color.a, 1e-6));
    return vec4(to_linear(mix(paper, paper * ink, a)), base.a);
}
