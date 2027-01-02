// What CSS paints besides glass: boxes, borders, shadows, gradients, pictures, lines, and groups of them.
// Everything is drawn as a quad whose numbers stand in `drawn`, eight `vec4` each (see `Shape` in painter.rs);
// `d` has the clips, the stops of gradients and the points of lines.

@group(0) @binding(0) var<storage, read> drawn: array<vec4<f32>>;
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
    let q = drawn[at + 6u];
    let c = vec2(f32(i & 1u), f32(i >> 1u));
    return Quad(vec4(mix(q.xy, q.zw, c), 0.0, 1.0), at);
}

// From device px to a shape's own.
fn own(m: vec4<f32>, t: vec2<f32>, p: vec2<f32>) -> vec2<f32> {
    return vec2(m.x * p.x + m.z * p.y, m.y * p.x + m.w * p.y) + t;
}
// From the shape's own px back to the screen's.
fn undone(m: vec4<f32>) -> mat2x2<f32> {
    return mat2x2(vec2(m.w, -m.y), vec2(-m.z, m.x)) * (1.0 / (m.x * m.w - m.y * m.z));
}
// How many of the shape's own px a device px is, along `n` (a direction in the shape's own px).
fn along(m: vec4<f32>, n: vec2<f32>) -> f32 {
    return max(length(vec2(m.x * n.x + m.y * n.y, m.z * n.x + m.w * n.y)), 1e-6);
}

// How far outside a rounded box, and the way out there. round: top left, top right, bottom right, bottom left.
struct Edge { far: f32, out: vec2<f32> }
fn edge(p: vec2<f32>, box_: vec4<f32>, round: vec4<f32>) -> Edge {
    let lo = p - box_.xy;
    let hi = box_.zw - lo;
    let r = array(round.x, round.y, round.z, round.w);
    let c = array(r[0] - lo, r[1] - vec2(hi.x, lo.y), r[2] - hi, r[3] - vec2(lo.x, hi.y));
    let s = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    let near = min(lo, hi);
    for (var i = 0; i < 4; i++) {
        if all(c[i] > vec2(0.0)) {
            let l = length(c[i]);
            // (A corner that is as large as the box may be nearer to the side across from it.)
            if l - r[i] >= -min(near.x, near.y) { return Edge(l - r[i], s[i] * c[i] / max(l, 1e-6)); }
        }
    }
    let way = select(vec2(-1.0), vec2(1.0), lo > hi);
    if near.x < near.y { return Edge(-near.x, vec2(way.x, 0.0)); }
    return Edge(-near.y, vec2(0.0, way.y));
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
// Four numbers with another one at `i`. (Direct3D's older compiler unrolls a loop that writes to a place it is given, and
// gives up on the larger ones.)
fn placed(all_: vec4<f32>, i: i32, one: f32) -> vec4<f32> {
    return select(all_, vec4(one), vec4(0, 1, 2, 3) == vec4(i));
}
// The same for a straight line that is drawn among others: four samples a pixel then, and Skia's box is made of two
// parts, which meet along its very edge. Both smooth it by the distance from the pixel's middle, but the outer one never
// covers more than half, and each of the samples is in one of them.
fn by_four(m: vec4<f32>, p: vec2<f32>, box_: vec4<f32>, round: vec4<f32>) -> vec4<f32> {
    let here = covered(m, p, box_, round);
    // (A round end is made of one bent line a quarter, which stands out a little further than a circle; its inside is
    // smoothed by x² + y² - 1 over the slope of that.)
    let middle = box_.xy + box_.zw * 0.5;
    let lies = box_.z > box_.w;
    let round_ = max(round.x, 1e-6);
    let off = (abs(p - middle) - box_.zw * 0.5) / round_ + 1.0;
    let far = length(off);
    let end = select(off.y, off.x, lies) > 0.0;
    let bent = clamp(0.5 + (1.0 - far * far) / max(2.0 * far, 1e-6) * round_ / along(m, vec2(1.0, 0.0)), 0.0, 1.0);
    let s = spots(m, p);
    var all_ = vec4(0.0);
    for (var i = 0; i < 4; i++) {
        let q = vec2(s[0][i], s[1][i]);
        let at = (abs(q - middle) - box_.zw * 0.5) / round_ + 1.0;
        let a = select(at.yx, at, lies);
        let b = 0.5 * (a.y + 1.0 - a.x);
        let inside = select((edge(q, box_, round).far < 0.0), (b * b < 0.996 - a.x), (a.x > 0.0));
        all_ = placed(all_, i, select(min(here, 0.5), select(here, bent, (end && (far < 1.0))), inside));
    }
    return all_;
}
// The same for a box that is cut out of what is drawn: Skia cuts with a mask, and smooths the edge of that by `fwidth`, which
// makes it wider where it runs aslant.
fn holed(m: vec4<f32>, p: vec2<f32>, box_: vec4<f32>, round: vec4<f32>) -> f32 {
    let e = edge(p, box_, round);
    let wide = abs(m.x * e.out.x + m.y * e.out.y) + abs(m.z * e.out.x + m.w * e.out.y);
    return clamp(0.5 - e.far / max(wide, 1e-6), 0.0, 1.0);
}

// The same where the soft edge of a corner lies on a skirt: see `ringed`.
fn skirted(m: vec4<f32>, p: vec2<f32>, box_: vec4<f32>, round: vec4<f32>) -> f32 {
    let lo = p - box_.xy;
    let hi = box_.zw - lo;
    let r = array(round.x, round.y, round.z, round.w);
    let c = array(r[0] - lo, r[1] - vec2(hi.x, lo.y), r[2] - hi, r[3] - vec2(lo.x, hi.y));
    let s = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    for (var i = 0; i < 4; i++) {
        if any(c[i] <= vec2(0.0)) { continue; }
        let v = s[i] * c[i];
        let one = along(m, v / max(length(v), 1e-6));
        let side = s[i] * 0.70710678;
        let on = v + side * max(r[i] - dot(v, side), 0.0);
        let at = spots(m, v);
        var all_ = 0.0;
        for (var j = 0; j < 4; j++) {
            let far = dot(vec2(at[0][j], at[1][j]), side) > r[i];
            all_ += 0.25 * clamp(0.5 + (r[i] - length(select(v, on, far))) / one, 0.0, 1.0);
        }
        return all_;
    }
    return covered(m, p, box_, round);
}

// The same as a canvas cuts it (`roundRect`, then `fill`): four samples a pixel (1 where one is inside), and each
// corner `n` chords, whose ends are on the GPU's grid.
fn cut(m: vec4<f32>, px: vec2<f32>, p: vec2<f32>, box_: vec4<f32>, round: vec4<f32>, n: f32) -> vec4<f32> {
    let e = edge(p, box_, round);
    let far = e.far / along(m, e.out);
    if far > 1.5 { return vec4(0.0); }
    if far < -1.5 { return vec4(1.0); }
    let s = spots(m, p);
    let on = spots(vec4(1.0, 0.0, 0.0, 1.0), px);
    let back = undone(m);
    let ways = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    var all_ = vec4(0.0);
    for (var i = 0; i < 4; i++) {
        let lo = vec2(s[0][i], s[1][i]) - box_.xy;
        let hi = box_.zw - lo;
        if any(lo < vec2(0.0)) || any(hi <= vec2(0.0)) { continue; }
        let r = array(round.x, round.y, round.z, round.w);
        let c = array(r[0] - lo, r[1] - vec2(hi.x, lo.y), r[2] - hi, r[3] - vec2(lo.x, hi.y));
        var inside = 1.0;
        for (var k = 0; k < 4; k++) {
            if any(c[k] <= vec2(0.0)) { continue; }
            let way = ways[k];
            let round_ = way.x * way.y * sign(m.x * m.w - m.y * m.z);
            let q = vec2(on[0][i], on[1][i]);
            // (From the sample to the middle of the corner.)
            let to = -way * c[k];
            var a = fine(q + back * (to + way * vec2(r[k], 0.0)));
            for (var j = 1.0; j <= n; j += 1.0) {
                let b = fine(q + back * (to + way * quarter(j / n) * r[k]));
                if ((b.x - a.x) * (q.y - a.y) - (b.y - a.y) * (q.x - a.x)) * round_ < 0.0 { inside = 0.0; }
                a = b;
            }
        }
        all_ = placed(all_, i, inside);
    }
    return all_;
}
// A quarter of a circle as Skia has it: a conic.
fn quarter(t: f32) -> vec2<f32> {
    let u = 1.0 - t;
    let w = 1.41421356 * t * u;
    return vec2(u * u + w, t * t + w) / (u * u + w + t * t);
}

// A closed outline, non-zero: `at` its first point, two to a vec4.
fn point(at: u32, i: u32) -> vec2<f32> {
    let v = d[at + i / 2u];
    return select(v.xy, v.zw, (i & 1u) == 1u);
}
fn outlined(m: vec4<f32>, t: vec2<f32>, px: vec2<f32>, at: u32, count: u32) -> f32 {
    var wind = vec4(0);
    let s = spots(vec4(1.0, 0.0, 0.0, 1.0), px);
    let back = undone(m);
    var a = fine(back * (point(at, count - 1u) - t));
    for (var i = 0u; i < count; i++) {
        let b = fine(back * (point(at, i) - t));
        let e = b - a;
        let turn = e.x * (s[1] - a.y) - e.y * (s[0] - a.x);
        let from_ = vec4(a.y) <= s[1];
        let to = vec4(b.y) <= s[1];
        wind += select(vec4(0), vec4(1), from_ & !to & (turn > vec4(0.0)));
        wind -= select(vec4(0), vec4(1), !from_ & to & (turn < vec4(0.0)));
        a = b;
    }
    return dot(vec4<f32>(wind != vec4(0)), vec4(0.25));
}
// Chrome draws the edges of paths and of lines with four samples a pixel, where Direct3D has them: their x and y.
fn spots(m: vec4<f32>, p: vec2<f32>) -> array<vec4<f32>, 2> {
    let x = vec4(-2.0, 6.0, -6.0, 2.0) / 16.0;
    let y = vec4(-6.0, -2.0, 2.0, 6.0) / 16.0;
    return array(p.x + m.x * x + m.z * y, p.y + m.y * x + m.w * y);
}

// How much of a pixel a line covers as Skia draws it, by four samples: two triangles between every two points, square to
// the way the line goes at each, a fan of straight edges on the outside of each corner, and a whole turn of them around
// either end, which begins straight above and below. All in device px; the GPU has the corners of its triangles on a grid
// of 256 to the px.
fn lined(m: vec4<f32>, t: vec2<f32>, px: vec2<f32>, at: u32, count: u32, r: f32, turns: f32) -> vec4<f32> {
    let s = spots(vec4(1.0, 0.0, 0.0, 1.0), px);
    let back = undone(m);
    var all_ = vec4<bool>(false);
    var begins = at;
    for (var k = at + 1u; k <= at + count; k++) {
        if k < at + count && d[k].z < 500.0 { continue; }
        all_ |= one_line(s, back, t, px, begins, k - begins, r, turns);
        begins = k;
    }
    return select(vec4(0.0), vec4(1.0), all_);
}
// One of the lines of a path.
fn one_line(s: array<vec4<f32>, 2>, back: mat2x2<f32>, t: vec2<f32>, px: vec2<f32>, at: u32, count: u32, r: f32, turns: f32) -> vec4<bool> {
    var all_ = vec4<bool>(false);
    let first = d[at];
    let last = d[at + count - 1u];
    if first.z > 1500.0 {
        all_ |= joined(s, back * (last.xy - t), normalize(back * turned(last.z)), normalize(back * turned(first.w)), r, turns);
    } else {
        let steps = max(ceil(PI * turns), 1.0);
        for (var end = 0; end < 2; end++) {
            let c = back * (select(first.xy, last.xy, end == 1) - t);
            if distance(c, px) > r + 2.0 { continue; }
            var inside = vec4<bool>(true);
            for (var k = 0.0; k < 2.0 * steps; k += 1.0) {
                let a = PI * 0.5 + k * PI / steps;
                inside &= within(s, fine(c + r * turned(a)), fine(c + r * turned(a + PI / steps)));
            }
            all_ |= inside;
        }
    }
    for (var k = 1u; k < count; k++) {
        let from_ = d[at + k - 1u];
        let to = d[at + k];
        let a = back * (from_.xy - t);
        let b = back * (to.xy - t);
        let long = distance(a, b);
        if long < 1e-6 { continue; }
        // (What is not near is not looked at.)
        if distance(px, a + (b - a) * clamp(dot(px - a, b - a) / (long * long), 0.0, 1.0)) > r + 2.0 { continue; }
        let u = normalize(back * turned(from_.w));
        let v = normalize(back * turned(to.z));
        let n = r * vec2(-u.y, u.x);
        let o = r * vec2(-v.y, v.x);
        let c = array(fine(a + n), fine(a - n), fine(b + o), fine(b - o));
        all_ |= three(s, c[0], c[1], c[2]) | three(s, c[1], c[2], c[3]);
        if k + 1u < count { all_ |= joined(s, b, v, normalize(back * turned(to.w)), r, turns); }
    }
    return all_;
}
// The round corner between two ways: a fan on its outer side.
fn joined(s: array<vec4<f32>, 2>, at: vec2<f32>, u: vec2<f32>, v: vec2<f32>, r: f32, turns: f32) -> vec4<bool> {
    let angle = atan2(u.x * v.y - u.y * v.x, dot(u, v));
    var all_ = vec4<bool>(false);
    if abs(angle) < 1e-4 { return all_; }
    let side = -sign(angle);
    let from_ = atan2(side * u.x, -side * u.y);
    let parts = max(ceil(abs(angle) * turns), 1.0);
    for (var j = 0.0; j < parts; j += 1.0) {
        let a = fine(at + r * turned(from_ + angle * j / parts));
        let b = fine(at + r * turned(from_ + angle * (j + 1.0) / parts));
        all_ |= three(s, fine(at), a, b);
    }
    return all_;
}
// How much of a pixel the line of a whole circle covers: that is smoothed by the distance and not by samples. But its
// triangles end on an octagon around it, and a skirt of others, along each side of that, holds the soft edge: a sample
// that falls on the skirt has the color of where the skirt begins, if the middle of the pixel is not that far out.
// (Not where nothing else there is smoothed by samples: then it is `alone`.)
// `p` from the middle of the circle, `one` is a device px in its own.
fn ringed(m: vec4<f32>, p: vec2<f32>, far: f32, width: f32, one: f32, alone: bool) -> f32 {
    let s = spots(m, p);
    var all_ = 0.0;
    for (var i = 0; i < 4; i++) {
        let q = vec2(s[0][i], s[1][i]);
        var side = vec2(1.0, 0.0);
        for (var k = 1; k < 8; k++) {
            let n = turned(f32(k) * PI * 0.25);
            if dot(q, n) > dot(q, side) { side = n; }
        }
        let on = select(p, p + side * max(far - dot(p, side), 0.0), dot(q, side) > far && !alone);
        let r = vec2(far, max(far - width, 0.0));
        let d = max(length(on), 1e-6);
        let e = clamp((r * r - d * d) / (2.0 * d * one) * vec2(1.0, -1.0) + 0.5, vec2(0.0), vec2(1.0));
        all_ += e.x * e.y * 0.25;
    }
    return all_;
}
const PI: f32 = 3.14159265;
fn turned(angle: f32) -> vec2<f32> {
    return vec2(cos(angle), sin(angle));
}
fn fine(p: vec2<f32>) -> vec2<f32> {
    return round(p * 256.0) / 256.0;
}
// Which of the samples are on the inside of an edge that goes round clockwise, as seen with y downwards. One that lies
// right on it is inside only of what is below it or to the right of it, as a GPU has it (the top-left rule).
fn within(s: array<vec4<f32>, 2>, a: vec2<f32>, b: vec2<f32>) -> vec4<bool> {
    let e = b - a;
    let side = e.x * (s[1] - a.y) - e.y * (s[0] - a.x);
    return select(side > vec4(0.0), side >= vec4(0.0), vec4(e.y < 0.0 || (e.y == 0.0 && e.x > 0.0)));
}

fn three(s: array<vec4<f32>, 2>, a: vec2<f32>, b: vec2<f32>, c: vec2<f32>) -> vec4<bool> {
    let way = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if way == 0.0 { return vec4<bool>(false); }
    let p = select(c, b, way > 0.0);
    let q = select(b, c, way > 0.0);
    return within(s, a, p) & within(s, p, q) & within(s, q, a);
}

// How much of a pixel a rounded `clip-path: inset()` leaves. Skia measures the distance from an arc by `fwidth` of x² + y²
// there (FillRRectOp), which is softer where the arc is not upright. And as measured, in the quarter of each corner,
// going round clockwise, the straight edge its arc ends at counts once more (nothing, where that lies between two px).
fn loosely(m: vec4<f32>, p: vec2<f32>, box_: vec4<f32>, round: vec4<f32>) -> f32 {
    let e = edge(p, box_, round);
    let n = abs(e.out) / max(length(e.out), 1e-6);
    let here = clamp(0.5 - e.far / (along(m, e.out) * max(n.x + n.y, 1.0)), 0.0, 1.0);
    let lo = p - box_.xy;
    let hi = box_.zw - lo;
    var far = 1e6;
    if lo.x < round.x && lo.y < round.x { far = lo.y / abs(m.w); }
    else if hi.x < round.y && lo.y < round.y { far = hi.x / abs(m.x); }
    else if hi.x < round.z && hi.y < round.z { far = hi.y / abs(m.w); }
    else if lo.x < round.w && hi.y < round.w { far = lo.x / abs(m.x); }
    return here * clamp(0.5 + far, 0.0, 1.0);
}

// What the clips and masks around a shape leave of it. Each is four vec4: matrix; shift, kind, the next one; box;
// corners; kind -1 is a `clip-path`, and from -2 down a canvas's `clip()`, its corners in so many chords as it is below that. A path (1) has where its points stand and how many in place of the box. A mask (2) has the numbers of its
// paint in place of the corners, and a fifth: the kind of paint, where its stops stand, how many.
fn clipped(first: f32, px: vec2<f32>, four: bool) -> f32 {
    var left = 1.0;
    // (A canvas clipped twice paints the samples that both let through.)
    var kept = vec4(1.0);
    var next = first;
    for (var i = 0; i < 16 && next > 0.0; i++) {
        let at = u32(next);
        let m = d[at];
        let t = d[at + 1u];
        let p = own(m, t.xy, px);
        if t.z > 1.5 {
            let more = d[at + 4u];
            left *= covered(m, p, d[at + 2u], vec4(0.0)) * painted(more.x, p, d[at + 2u], d[at + 3u], u32(more.y), u32(more.z)).a;
        } else if t.z > 0.5 { left *= outlined(m, t.xy, px, u32(d[at + 2u].x), u32(d[at + 2u].y)); }
        else if four && t.z < 0.5 { left *= 1.0; }
        else if t.z < -1.5 { kept *= cut(m, px, p, d[at + 2u], d[at + 3u], -2.0 - t.z); }
        else if t.z < -0.5 { left *= loosely(m, p, d[at + 2u], d[at + 3u]); }
        else { left *= covered(m, p, d[at + 2u], d[at + 3u]); }
        next = t.w;
    }
    return left * dot(kept, vec4(0.25));
}

// Which samples the boxes that a canvas is clipped to let through.
fn let_through(first: f32, px: vec2<f32>) -> vec4<f32> {
    var left = vec4(1.0);
    var next = first;
    for (var i = 0; i < 16 && next > 0.0; i++) {
        let at = u32(next);
        let m = d[at];
        let t = d[at + 1u];
        if t.z < 0.5 { left *= cut(m, px, own(m, t.xy, px), d[at + 2u], d[at + 3u], max(-2.0 - t.z, 0.0)); }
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

// The picture as it is once it has been drawn on a grid of `size` px, and those are drawn here.
fn between(uv: vec2<f32>, size: vec2<f32>) -> vec4<f32> {
    let at = uv * size - 0.5;
    let from_ = floor(at);
    let f = at - from_;
    let a = (from_ + 0.5) / size;
    let b = (from_ + 1.5) / size;
    let up = mix(textureSampleLevel(pic, smooth_, a, 0.0), textureSampleLevel(pic, smooth_, vec2(b.x, a.y), 0.0), f.x);
    let down = mix(textureSampleLevel(pic, smooth_, vec2(a.x, b.y), 0.0), textureSampleLevel(pic, smooth_, b, 0.0), f.x);
    return mix(up, down, f.y);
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
    return shown(q, false);
}

// The same on a canvas that has four samples of its own: what lies on what is then told apart in every one of them.
struct Four {
    @location(0) color: vec4<f32>,
    @builtin(sample_mask) mask: u32,
}
@fragment
fn fs_four(q: Quad) -> Four {
    let m = drawn[q.at];
    let t = drawn[q.at + 1u];
    let px = q.place.xy + drawn[q.at + 7u].zw;
    var all_ = let_through(t.w, px);
    let chords = drawn[q.at + 5u].x;
    if t.z < 0.5 && chords >= 0.0 { all_ *= cut(m, px, own(m, t.xy, px), drawn[q.at + 2u], drawn[q.at + 3u], chords); }
    return Four(shown(q, true), u32(dot(all_, vec4(1.0, 2.0, 4.0, 8.0)) + 0.5));
}

// `four`: the samples of boxes, and of the clips they are in, are cut out by `fs_four`.
fn shown(q: Quad, four: bool) -> vec4<f32> {
    let m = drawn[q.at];
    let t = drawn[q.at + 1u];
    let box_ = drawn[q.at + 2u];
    let round = drawn[q.at + 3u];
    let color = drawn[q.at + 4u];
    let more = drawn[q.at + 5u];
    let extra = drawn[q.at + 7u];
    let px = q.place.xy + extra.zw;
    let p = own(m, t.xy, px);
    let keep = clipped(t.w, px, four);
    if keep <= 0.0 { return vec4(0.0); }
    let kind = u32(t.z);
    switch kind {
        // A box, in one colour or a gradient. extra.x: the stops, more.w: how many, more.z: the kind of paint.
        // more.x: it is painted on a canvas, its corners in so many chords (less than 0: it is a straight line). more.y: then there is another on it (`d`: its
        // box, corners and colour), and the two are blended sample by sample before the pixel is made of them.
        case 0u: {
            var here: f32;
            if four && more.x >= 0.0 { here = 1.0;
            } else if more.x > 0.0 {
                let lower = cut(m, px, p, box_, round, more.x);
                here = dot(lower, vec4(0.25));
                if more.y > 0.0 {
                    let at = u32(more.y);
                    let over = d[at + 2u];
                    let upper = cut(m, px, p, d[at], d[at + 1u], more.x);
                    let left = here - dot(lower * upper, vec4(0.25)) * over.a;
                    return (color * left + over * dot(upper, vec4(0.25))) * (extra.y * keep);
                }
            } else if more.x < 0.0 { here = dot(by_four(m, p, box_, round), vec4(0.25));
            } else { here = covered(m, p, box_, round); }
            return painted(more.z, p, box_, color, u32(extra.x), u32(more.w)) * (here * extra.y * keep);
        }
        // A border: the box without what lies `more.x` inside it. more.y: its corners have skirts.
        case 1u: {
            let w = more.x;
            let hole = vec4(box_.xy + w, max(box_.zw - 2.0 * w, vec2(0.0)));
            let inner = covered(m, p, hole, max(round - w, vec4(0.0)));
            var here: f32;
            if more.y > 0.0 { here = skirted(m, p, box_, round); } else { here = covered(m, p, box_, round); }
            return color * (here * (1.0 - inner) * keep);
        }
        // A shadow of `box_`, `more.x` soft, not under the box at `d[extra.x]` (its corners follow).
        case 2u: {
            let at = u32(extra.x);
            var bare = 1.0 - covered(m, p, d[at], d[at + 1u]);
            if more.x <= 0.01 && any(d[at + 1u] > vec4(0.0)) { bare = 1.0 - holed(m, p, d[at], d[at + 1u]); }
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
        // A picture; more: its mip level, whether it is drawn in `color`, whether an upright one has a hard edge, and how
        // many px to each of its box the picture in between has that it is laid on first (none: it is laid here straight).
        // round: that picture is its host's, with texels this large, the first of which begins there.
        case 4u: {
            let uv = (p - box_.xy) / box_.zw;
            var c: vec4<f32>;
            if round.x > 0.0 {
                let on = (p - round.zw) / round.xy - 0.5;
                let u = on - floor(on);
                for (var i = 0; i < 4; i++) {
                    let k = vec2(f32(i & 1), f32(i >> 1));
                    let way = mix(1.0 - u, u, k);
                    let at = round.zw + (floor(on) + k + 0.5) * round.xy;
                    c += textureSampleLevel(pic, smooth_, (at - box_.xy) / box_.zw, more.x) * (way.x * way.y);
                }
            } else if more.w > 0.0 {
                c = between(uv, floor(box_.zw * more.w + 0.5));
            } else {
                c = textureSampleLevel(pic, smooth_, uv, more.x);
            }
            var here = covered(m, p, box_, vec4(0.0)) * keep;
            if more.z > 0.5 && m.y == 0.0 && m.z == 0.0 {
                here = select(0.0, keep, all(p >= box_.xy) && all(p < box_.xy + box_.zw));
            }
            if more.y > 0.5 { return color * (c.a * here); }
            return c * (color.a * here);
        }
        // A line through points, round at its ends and corners; each with the angles by which the line comes there and
        // goes on. more.y: so many edges to a radian, or 0 where it is a circle. Where a line begins, its first angle is
        // 1000, or 2000 where it is closed. more.z: smoothed by the distance, not by samples.
        case 5u: {
            let at = u32(extra.x);
            let count = u32(more.w);
            var least = 1e12;
            var out = vec2(1.0, 0.0);
            for (var i = 1u; i < max(count, 2u); i++) {
                if i < count && d[at + i].z > 500.0 { continue; }
                let a = d[at + i - 1u].xy;
                let e = d[at + min(i, count - 1u)].xy - a;
                let v = p - a;
                let w = v - e * clamp(dot(v, e) / max(dot(e, e), 1e-12), 0.0, 1.0);
                if dot(w, w) < least { least = dot(w, w); out = w; }
            }
            let far = sqrt(least);
            let one = along(m, select(vec2(1.0, 0.0), out / max(far, 1e-9), far > 1e-9));
            if more.x < one { return color * (min(clamp(0.5 - (far - more.x * 0.5) / one, 0.0, 1.0), more.x / one) * keep); }
            if more.y > 0.0 && more.z > 0.5 { return color * (clamp(0.5 - (far - more.x * 0.5) / one, 0.0, 1.0) * keep); }
            if more.y > 0.0 {
                var here = lined(m, t.xy, px, at, count, more.x * 0.5 / sqrt(abs(m.x * m.w - m.y * m.z)), more.y);
                // (Over a straight one: what both cover of a pixel is told sample by sample.)
                if extra.y > 0.5 { here += by_four(m, p, d[at + count], d[at + count + 1u]) * (1.0 - here * color.a); }
                return color * (dot(here, vec4(0.25)) * keep);
            }
            return color * (ringed(m, p - box_.xy - box_.zw * 0.5, box_.z * 0.5, more.x, one, more.z > 0.5) * keep);
        }
        // A box in one colour with a border in another (`d[extra.x]`), `more.x` wide. Its edge is that of both together:
        // Chrome cuts them out as one, or the box would show through the smoothed edge of its border.
        case 6u: {
            let w = more.x;
            let hole = vec4(box_.xy + w, max(box_.zw - 2.0 * w, vec2(0.0)));
            let line = d[u32(extra.x)] * (1.0 - covered(m, p, hole, max(round - w, vec4(0.0))));
            return (line + color * (1.0 - line.a)) * (covered(m, p, box_, round) * extra.y * keep);
        }
        // A group, already drawn: `round` is where its picture lies (device px) and how large it is, more: opacity,
        // brightness, saturation.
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
            return c * (more.x * keep);
        }
    }
}
