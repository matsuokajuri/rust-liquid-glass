// What CSS paints besides glass: boxes, borders, shadows, gradients, pictures, lines, and groups of them.
// Everything is drawn as a quad whose numbers stand in `all`, eight `vec4` each (see `Shape` in painter.rs);
// `d` has the clips, the stops of gradients and the points of lines.

@group(0) @binding(0) var<storage, read> all: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read> d: array<vec4<f32>>;
@group(0) @binding(2) var smooth_: sampler;
@group(0) @binding(3) var pic: texture_2d<f32>;

struct Quad {
    @builtin(position) place: vec4<f32>,
    @location(0) @interpolate(flat) at: u32,
}

@vertex
fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) n: u32) -> Quad {
    let at = n * 8u;
    let q = all[at + 6u];
    let c = vec2(f32(i & 1u), f32(i >> 1u));
    return Quad(vec4(mix(q.xy, q.zw, c), 0.0, 1.0), at);
}

// From device px to a shape's own.
fn own(m: vec4<f32>, t: vec2<f32>, p: vec2<f32>) -> vec2<f32> {
    return vec2(m.x * p.x + m.z * p.y, m.y * p.x + m.w * p.y) + t;
}
// How many of the shape's own px a device px is, along `n` (a direction in the shape's own px).
fn along(m: vec4<f32>, n: vec2<f32>) -> f32 {
    return max(length(vec2(m.x * n.x + m.y * n.y, m.z * n.x + m.w * n.y)), 1e-6);
}

// How far outside a rounded box, and the way out there.
struct Edge { far: f32, out: vec2<f32> }
fn edge(p: vec2<f32>, box_: vec4<f32>, round: vec4<f32>) -> Edge {
    let half = box_.zw * 0.5;
    let q = p - box_.xy - half;
    // round: top left, top right, bottom right, bottom left.
    let r = select(select(round.x, round.y, q.x > 0.0), select(round.w, round.z, q.x > 0.0), q.y > 0.0);
    let s = select(vec2(-1.0), vec2(1.0), q >= vec2(0.0));
    let c = abs(q) - half + r;
    if all(c > vec2(0.0)) {
        let l = length(c);
        return Edge(l - r, s * c / max(l, 1e-6));
    }
    if c.x > c.y { return Edge(c.x - r, vec2(s.x, 0.0)); }
    return Edge(c.y - r, vec2(0.0, s.y));
}
// How much of the pixel a rounded box covers.
fn covered(m: vec4<f32>, p: vec2<f32>, box_: vec4<f32>, round: vec4<f32>) -> f32 {
    if all(round <= vec4(0.0)) && m.y == 0.0 && m.z == 0.0 {
        let h = abs(vec2(m.x, m.w)) * 0.5;
        let lo = max(p - h, box_.xy);
        let hi = min(p + h, box_.xy + box_.zw);
        let c = clamp((hi - lo) / (2.0 * h), vec2(0.0), vec2(1.0));
        return c.x * c.y;
    }
    let e = edge(p, box_, round);
    return clamp(0.5 - e.far / along(m, e.out), 0.0, 1.0);
}

// A closed outline, non-zero: `at` its first point, two to a vec4.
fn point(at: u32, i: u32) -> vec2<f32> {
    let v = d[at + i / 2u];
    return select(v.xy, v.zw, (i & 1u) == 1u);
}
fn outlined(m: vec4<f32>, p: vec2<f32>, at: u32, count: u32) -> f32 {
    var wind = 0;
    var least = 1e12;
    var out = vec2(1.0, 0.0);
    var a = point(at, count - 1u);
    for (var i = 0u; i < count; i++) {
        let b = point(at, i);
        let e = b - a;
        let v = p - a;
        let w = v - e * clamp(dot(v, e) / max(dot(e, e), 1e-12), 0.0, 1.0);
        let l = dot(w, w);
        if l < least { least = l; out = w; }
        let turn = e.x * v.y - e.y * v.x;
        if a.y <= p.y { if b.y > p.y && turn > 0.0 { wind++; } }
        else if b.y <= p.y && turn < 0.0 { wind--; }
        a = b;
    }
    let far = sqrt(least);
    let n = select(vec2(1.0, 0.0), out / max(far, 1e-9), far > 1e-9);
    return clamp(0.5 + select(-1.0, 1.0, wind != 0) * far / along(m, n), 0.0, 1.0);
}

// What the clips around a shape leave of it. A clip is four vec4: matrix; shift, kind, the next one; box; corners.
fn clipped(first: f32, px: vec2<f32>) -> f32 {
    var left = 1.0;
    var next = first;
    for (var i = 0; i < 16 && next > 0.0; i++) {
        let at = u32(next);
        let m = d[at];
        let t = d[at + 1u];
        let p = own(m, t.xy, px);
        if t.z > 0.5 { left *= outlined(m, p, u32(d[at + 2u].x), u32(d[at + 2u].y)); }
        else { left *= covered(m, p, d[at + 2u], d[at + 3u]); }
        next = t.w;
    }
    return left;
}

// A gradient's colour, premultiplied: a position, then a colour, for each of `count` stops.
fn stops(t: f32, at: u32, count: u32) -> vec4<f32> {
    var from_ = d[at].x;
    var color = d[at + 1u];
    if t <= from_ { return color; }
    for (var i = 1u; i < count; i++) {
        let to = d[at + 2u * i].x;
        let next = d[at + 2u * i + 1u];
        if t <= to { return mix(color, next, select((t - from_) / (to - from_), 1.0, to <= from_)); }
        from_ = to;
        color = next;
    }
    return color;
}
// kind: 0 flat (premultiplied), 1 linear (a: direction over length), 2 radial (a: centre, radii).
fn painted(kind: f32, p: vec2<f32>, box_: vec4<f32>, a: vec4<f32>, at: u32, count: u32) -> vec4<f32> {
    if kind < 0.5 { return a; }
    if kind < 1.5 { return stops(dot(p - box_.xy - box_.zw * 0.5, a.xy) + 0.5, at, count); }
    return stops(length((p - box_.xy - a.xy) / max(a.zw, vec2(1e-6))), at, count);
}

// The integral of a Gaussian.
fn summed(x: f32) -> f32 {
    let a = abs(x) * 0.70710678;
    let t = 1.0 / (1.0 + 0.3275911 * a);
    let erf = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-a * a);
    return 0.5 + 0.5 * sign(x) * erf;
}
fn blurred(p: vec2<f32>, box_: vec4<f32>, round: vec4<f32>, sigma: f32) -> f32 {
    let lo = box_.xy;
    let hi = box_.xy + box_.zw;
    if all(round <= vec4(0.0)) {
        return (summed((p.x - lo.x) / sigma) - summed((p.x - hi.x) / sigma)) * (summed((p.y - lo.y) / sigma) - summed((p.y - hi.y) / sigma));
    }
    let from_ = max(lo.y - p.y, -3.2 * sigma);
    let to = min(hi.y - p.y, 3.2 * sigma);
    if to <= from_ { return 0.0; }
    var sum = 0.0;
    let one = (to - from_) / 24.0;
    for (var i = 0; i < 24; i++) {
        let y = from_ + (f32(i) + 0.5) * one;
        let at = p.y + y;
        let top = vec2(round.x, round.y);
        let low = vec2(round.w, round.z);
        let up = max(lo.y + top - at, vec2(0.0));
        let down = max(at - hi.y + low, vec2(0.0));
        let in_ = select(vec2(0.0), top - sqrt(max(top * top - up * up, vec2(0.0))), up > vec2(0.0))
            + select(vec2(0.0), low - sqrt(max(low * low - down * down, vec2(0.0))), down > vec2(0.0));
        let here = summed((p.x - lo.x - in_.x) / sigma) - summed((p.x - hi.x + in_.y) / sigma);
        sum += here * exp(-0.5 * y * y / (sigma * sigma)) * one;
    }
    return clamp(sum / (sigma * 2.50662827), 0.0, 1.0);
}

@fragment
fn fs(q: Quad) -> @location(0) vec4<f32> {
    let m = all[q.at];
    let t = all[q.at + 1u];
    let box_ = all[q.at + 2u];
    let round = all[q.at + 3u];
    let color = all[q.at + 4u];
    let more = all[q.at + 5u];
    let extra = all[q.at + 7u];
    let px = q.place.xy + extra.zw;
    let p = own(m, t.xy, px);
    let keep = clipped(t.w, px);
    if keep <= 0.0 { return vec4(0.0); }
    let kind = u32(t.z);
    switch kind {
        // A box, in one colour or a gradient. extra.x: the stops, more.w: how many, more.z: the kind of paint.
        case 0u: {
            return painted(more.z, p, box_, color, u32(extra.x), u32(more.w)) * (covered(m, p, box_, round) * extra.y * keep);
        }
        // A border: the box without what lies `more.x` inside it.
        case 1u: {
            let w = more.x;
            let hole = vec4(box_.xy + w, max(box_.zw - 2.0 * w, vec2(0.0)));
            let inner = covered(m, p, hole, max(round - w, vec4(0.0)));
            return color * (covered(m, p, box_, round) * (1.0 - inner) * keep);
        }
        // A shadow of `box_`, `more.x` soft, not under the box at `d[extra.x]` (its corners follow).
        case 2u: {
            let at = u32(extra.x);
            let bare = 1.0 - covered(m, p, d[at], d[at + 1u]);
            if bare <= 0.0 { return vec4(0.0); }
            var a: f32;
            if more.x > 0.01 { a = blurred(p, box_, round, more.x); } else { a = covered(m, p, box_, round); }
            return color * (a * bare * keep);
        }
        // A shadow inside: all but `box_`, and only in the box at `d[extra.x]`.
        case 3u: {
            let at = u32(extra.x);
            let here = covered(m, p, d[at], d[at + 1u]);
            if here <= 0.0 { return vec4(0.0); }
            var a: f32;
            if more.x > 0.01 { a = blurred(p, box_, round, more.x); } else { a = covered(m, p, box_, round); }
            return color * ((1.0 - a) * here * keep);
        }
        // A picture; more: its mip level, whether it is drawn in `color`, and how far to keep from its edge.
        case 4u: {
            let uv = (p - box_.xy) / box_.zw;
            let c = textureSampleLevel(pic, smooth_, uv, more.x);
            let here = covered(m, p, box_, vec4(0.0)) * keep;
            if more.y > 0.5 { return color * (c.a * here); }
            return c * (color.a * here);
        }
        // A line through points, round at its ends and corners.
        case 5u: {
            let at = u32(extra.x);
            let count = u32(more.w);
            var least = 1e12;
            var out = vec2(1.0, 0.0);
            for (var i = 1u; i < max(count, 2u); i++) {
                let a = point(at, i - 1u);
                let e = point(at, min(i, count - 1u)) - a;
                let v = p - a;
                let w = v - e * clamp(dot(v, e) / max(dot(e, e), 1e-12), 0.0, 1.0);
                if dot(w, w) < least { least = dot(w, w); out = w; }
            }
            let far = sqrt(least);
            let one = along(m, select(vec2(1.0, 0.0), out / max(far, 1e-9), far > 1e-9));
            return color * (min(clamp(0.5 - (far - more.x * 0.5) / one, 0.0, 1.0), more.x / one) * keep);
        }
        // A group, already drawn: `round` is where its picture lies (device px) and how large it is, more: opacity,
        // brightness, saturation, the kind of its mask (-1 = none), with the mask's box, colour and stops.
        default: {
            var c = textureSampleLevel(pic, smooth_, (px - round.xy) / round.zw, 0.0);
            if c.a <= 0.0 { return vec4(0.0); }
            if more.y != 1.0 || more.z != 1.0 {
                var v = clamp(c.rgb / c.a * more.y, vec3(0.0), vec3(1.0));
                let s = more.z;
                v = vec3(
                    dot(v, vec3(0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s)),
                    dot(v, vec3(0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s)),
                    dot(v, vec3(0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s)),
                );
                c = vec4(clamp(v, vec3(0.0), vec3(1.0)) * c.a, c.a);
            }
            var shown = more.x * keep;
            if more.w >= 0.0 {
                shown *= covered(m, p, box_, vec4(0.0)) * painted(more.w, p, box_, color, u32(extra.x), u32(extra.y)).a;
            }
            return c * shown;
        }
    }
}
