// The page's lean and its ripple: FRAGMENT in glass-gather.ts, GLSL to WGSL line by line.
// Ported there from GlimmScope, the page effect of glimm (glimm.dev, MIT, Noman Ijaz).
// MIT — https://github.com/bilalgursen/liquid-glass
//
// Names, order and numbers are the original's. Only where it is drawn differs: the original draws
// into a canvas laid over the page, this draws on the page itself, at the canvas's place (uAt, uShown).

struct Field {
    uKeep: vec4<f32>,       // what is left as it is: its centre and its half size, CSS px (no size: nothing is)
    uWave: vec4<f32>,       // the haze, the crest, the trough and the wake, CSS px
    uRes: vec2<f32>,        // the field, CSS px
    uO: vec2<f32>,          // the point, CSS px from the field's top left
    uLean: vec2<f32>,       // the pull at the point, and the share of the span it fades over
    uAt: vec2<f32>,         // the field's top left on the page, device px
    uShown: vec2<f32>,      // the field's size on the page, device px
    uDpr: f32,
    uSpan: f32,             // the length the lean is measured by, CSS px
    uReach: f32,            // where the field ends, CSS px from the point
    uScale: f32,            // 0..1, how hard the page moves, by the span
    uGather: f32,           // 0..1, pull towards the point (a lean its caller drives: up to 2)
    uHaze: f32,             // 0..1, how much the gather softens
    uFront: f32,            // the crest, CSS px from the point
    uWidth: f32,            // crest half-width, CSS px
    uRing: f32,             // 0..1, ripple strength (fades as it travels)
    uSplit: f32,            // how far apart the colours are read at the crest, CSS px
    uKeepR: f32,            // its corner radius, CSS px
    uKeepSoft: f32,         // how far in from its edge the picture fades out, CSS px (0: at the edge)
    uPad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> g: Field;
@group(0) @binding(1) var smooth_: sampler;
@group(0) @binding(2) var uPage: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let a = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(a[i], 0.0, 1.0);
}

// GLSL's smoothstep, by its formula.
fn ease(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn page(p: vec2<f32>, lod: f32) -> vec4<f32> {
    return textureSampleLevel(uPage, smooth_, clamp(p / g.uRes, vec2(0.0), vec2(1.0)), lod);
}

fn soft(p: vec2<f32>, r: f32) -> vec4<f32> {
    if r < 0.4 { return page(p, 0.0); }
    let lod = max(0.0, log2(r * g.uDpr / 5.0));
    var acc = page(p, lod);
    for (var i = 1; i < 16; i++) {
        let fi = f32(i);
        let a = fi * 2.39996;
        acc += page(p + vec2(cos(a), sin(a)) * sqrt(fi / 16.0) * r, lod);
    }
    return acc / 16.0;
}

@fragment
fn fs(@builtin(position) place: vec4<f32>) -> @location(0) vec4<f32> {
    let px = (place.xy - g.uAt) / g.uShown * g.uRes;
    let d = px - g.uO;
    let dist = length(d);
    var dir = vec2(0.0);
    if dist > 0.001 { dir = d / dist; }
    // The field ends where nothing is moved any more: past it the page itself shows.
    let within = 1.0 - ease(0.6 * g.uReach, g.uReach, dist);

    // Gather: read further out near the point, so the page there is drawn in towards it. The
    // softening rings it: the point is where something is about to stand, and the blur comes in around it.
    let near = exp(-dist / (g.uLean.y * g.uSpan));
    var move_ = d * g.uGather * g.uLean.x * near;
    var blur = g.uHaze * g.uWave.x * g.uScale * near * near * ease(48.0, 48.0 + 0.22 * g.uSpan, dist);

    // The crest pushes the page on as it passes and a weaker trough behind it pulls back, so the
    // surface ripples and springs flat. It runs out of the point, every way alike.
    let u = (dist - g.uFront) / g.uWidth;
    let crest = exp(-u * u);
    let trough = exp(-pow(abs((u + 2.6) / 1.4), 2.0));
    move_ -= dir * (crest * g.uWave.y - trough * g.uWave.z) * g.uRing * g.uScale;
    // Heaviest just behind the crest, easing out ahead of it and over a longer run behind.
    blur += g.uWave.w * g.uScale * g.uRing * exp(-pow(abs((u * 0.5 + 0.2) / 0.9), 2.0));

    move_ *= within;
    blur *= within;

    // The picture shows only where it differs from the page under it.
    var shown = ease(0.2, 1.2, length(move_) + blur);
    // What was pressed is left as it is, live: the page leans in around it.
    if g.uKeep.z > 0.0 {
        let q = abs(px - g.uKeep.xy) - g.uKeep.zw + g.uKeepR;
        // (A box of room around what was pressed lets the picture go softly, over its room: light
        // that reaches past the glass, a lit thumb's halo, fades there and is not cut off on a line.)
        shown *= ease(-0.5 - g.uKeepSoft, 0.5, length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - g.uKeepR);
    }
    // Where it does not show, the picture is not read at all.
    if shown <= 0.0 { discard; }

    let sp = px + move_;
    var col = soft(sp, blur);

    // A hairline of colour either side of the crest, as soft as the page around it.
    let split = crest * g.uRing * g.uSplit * g.uScale * within;
    if split > 0.3 {
        let lod = max(0.0, log2(blur * g.uDpr / 5.0));
        col.r = page(sp + dir * split, lod).r;
        col.b = page(sp - dir * split, lod).b;
    }

    return vec4(col.rgb * shown, shown);
}

// Taking the picture, and each level of it from the one before: a part of a texture (its top left
// and its size, as shares of it) over the whole target.
struct Part { from_: vec4<f32>, size: vec4<f32> }
@group(0) @binding(0) var<uniform> part: Part;
@group(0) @binding(1) var copied: sampler;
@group(0) @binding(2) var source: texture_2d<f32>;

@fragment
fn copy(@builtin(position) place: vec4<f32>) -> @location(0) vec4<f32> {
    let st = part.from_.xy + place.xy / part.size.xy * part.from_.zw;
    return textureSampleLevel(source, copied, st, 0.0);
}
