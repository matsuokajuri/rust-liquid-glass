// The glass on the two ends of a carousel (glass-carousel.tsx, BEND_FRAGMENT and SOFT_FRAGMENT).
// Liquid Glass, MIT, (c) Bilal Abdullah Gursen. The law of the bend is that of HorizonX's Glass Edge Slider.
//
// A point of the glass shows the page at another point: pushed towards the window's middle by an
// amount that falls off exponentially from the edge (so much at the edge itself that the picture
// turns over there), and nearer the middle line, so what is under the edge looks taller. Both are
// brought to exactly nothing at the glass's inner end (uDepth). Then: which slide is at that
// point, and its picture's colour there. In a vertical carousel (uTurn) the edges are the top and
// the bottom: the same sums with the two axes changed over, and changed back to look a slide up.

const BENT: i32 = 16;

struct Bend {
    uOrigin: vec2<f32>,
    uWindow: vec2<f32>,
    uAtlas: vec2<f32>,
    uCell: vec2<f32>,
    uRatio: f32,
    uCanvas: f32,
    uDepth: f32,
    uHand: f32,
    uMeet: f32,
    uPush: f32,
    uReach: f32,
    uSwell: f32,
    uSwellReach: f32,
    uBow: f32,
    uCols: f32,
    uSplit: f32,
    uTurn: f32,
    uGutter: f32,
    uSpread: f32,
    uBlur: f32,
    uEdge: f32,
    uCount: f32,
    // (Ours: the canvas's top left on what is drawn to, in its px, and how many of those one px of the canvas is.)
    uAt: vec2<f32>,
    uGrain: vec2<f32>,
    uSpare: vec2<f32>,
    uBox: array<vec4<f32>, 16>,
    // (Opacity and number.)
    uLook: array<vec4<f32>, 16>,
}

@group(0) @binding(0) var<uniform> u: Bend;
@group(0) @binding(1) var pictures: texture_2d<f32>;
@group(0) @binding(2) var smoothly: sampler;

@vertex
fn corner(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i / 2u) * 4.0 - 1.0, f32(i % 2u) * 4.0 - 1.0, 0.0, 1.0);
}

fn fall(d: f32, l: f32) -> f32 {
    let e = exp(-u.uDepth / l);
    return max(0.0, (exp(-d / l) - e) / (1.0 - e));
}

fn turn(a: vec2<f32>) -> vec2<f32> {
    return select(a, a.yx, u.uTurn > 0.5);
}

// A point of the canvas (its own px, from the top left): the place along the slides' way and across it.
fn place(px: vec2<f32>) -> vec2<f32> {
    return turn(u.uOrigin + px / u.uRatio);
}

fn pushed(at: vec2<f32>) -> f32 {
    let mid = u.uWindow.y * 0.5;
    let yn = clamp((at.y - mid) / (mid * 1.3), -1.0, 1.0);
    return u.uPush * (1.0 + u.uBow * (1.0 - yn * yn)) * (fall(at.x, u.uReach) - fall(u.uWindow.x - at.x, u.uReach));
}

fn bent(at: vec2<f32>) -> vec2<f32> {
    let mid = u.uWindow.y * 0.5;
    let swell = 1.0 + u.uSwell * (fall(at.x, u.uSwellReach) + fall(u.uWindow.x - at.x, u.uSwellReach));
    return turn(vec2<f32>(at.x + pushed(at), mid + (at.y - mid) / swell));
}

// What dFdx and dFdy give in WebGL: the difference between the two px of a pair, the pairs counted from
// the canvas's own corner (its bottom left). Worked out here, as the glass stands anywhere on the page.
struct Slope {
    x: vec2<f32>,
    y: vec2<f32>,
}

fn slope(px: vec2<f32>) -> Slope {
    let c = floor(px);
    let x = floor(c.x / 2.0) * 2.0 + 0.5;
    let up = floor((u.uCanvas - 1.0 - c.y) / 2.0) * 2.0;
    let y = u.uCanvas - 0.5 - up;
    return Slope(
        bent(place(vec2<f32>(x + 1.0, c.y + 0.5))) - bent(place(vec2<f32>(x, c.y + 0.5))),
        bent(place(vec2<f32>(c.x + 0.5, y - 1.0))) - bent(place(vec2<f32>(c.x + 0.5, y))),
    );
}

fn slide(s: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> vec4<f32> {
    for (var i = 0; i < BENT; i++) {
        if f32(i) >= u.uCount {
            break;
        }
        let b = u.uBox[i];
        let l = (s - b.xy) / b.zw;
        if abs(l.x) < 1.0 && abs(l.y) < 1.0 {
            let n = u.uLook[i].y;
            let cell = vec2<f32>(n - u.uCols * floor(n / u.uCols), floor(n / u.uCols)) * (u.uCell + 16.0) + 8.0;
            let k = u.uCell / (2.0 * b.zw) / u.uAtlas;
            return textureSampleGrad(pictures, smoothly, (cell + (l * 0.5 + 0.5) * u.uCell) / u.uAtlas, gx * k, gy * k) * u.uLook[i].x;
        }
    }
    return vec4<f32>(0.0);
}

// Each colour from its own place: red pushed further, blue less. Only where there is a slide
// at the point itself, and as solid as it is there: a colour that finds no slide at its own
// place keeps the point's, so no patch of one colour lies on the page beside a slide.
fn split(c: vec4<f32>, r: vec4<f32>, b: vec4<f32>) -> vec4<f32> {
    if c.a <= 0.0 {
        return c;
    }
    var out = c;
    if r.a > 0.0 {
        out.r = r.r / r.a * c.a;
    }
    if b.a > 0.0 {
        out.b = b.b / b.a * c.a;
    }
    return out;
}

// Past where the bend ends the glass hands over to the page: the slides come in under it (a mask,
// m) and the glass goes out by as much as keeps the two together exactly as solid as a slide is.
fn hand_over(c: vec4<f32>, at: vec2<f32>, from_: f32) -> vec4<f32> {
    let m = clamp((min(at.x, u.uWindow.x - at.x) - from_) / max(u.uMeet - from_, 1.0), 0.0, 1.0);
    return c * ((1.0 - m) / max(1.0 - c.a * m, 1e-4));
}

@fragment
fn bend(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let px = (pos.xy - u.uAt) / u.uGrain;
    let at = place(px);
    let s = bent(at);
    let g = slope(px);
    var c = slide(s, g.x, g.y);
    if u.uSplit > 0.0 {
        let far = turn(vec2<f32>(pushed(at) * u.uSplit, 0.0));
        c = split(c, slide(s + far, g.x, g.y), slide(s - far, g.x, g.y));
    }
    return hand_over(c, at, u.uDepth);
}

// The same glass where it also blurs (a phone). The blur is the weighted mean of points around a point, on a
// sunflower's spiral, each read from the mip that is as coarse as the points are apart.
const TAPS: array<vec3<f32>, 16> = array<vec3<f32>, 16>(
    vec3<f32>(0.35355, 0.00000, 0.135894),
    vec3<f32>(-0.45154, 0.41365, 0.119926),
    vec3<f32>(0.06912, -0.78754, 0.105835),
    vec3<f32>(0.56914, 0.74235, 0.093399),
    vec3<f32>(-1.04445, -0.18475, 0.082424),
    vec3<f32>(0.98939, -0.62937, 0.072739),
    vec3<f32>(-0.33093, 1.23105, 0.064192),
    vec3<f32>(-0.63112, -1.21519, 0.056649),
    vec3<f32>(1.36928, 0.50006, 0.049993),
    vec3<f32>(-1.42451, 0.58802, 0.044118),
    vec3<f32>(0.68671, -1.46746, 0.038934),
    vec3<f32>(0.50746, 1.61786, 0.034359),
    vec3<f32>(-1.52949, -0.88637, 0.030322),
    vec3<f32>(1.79427, -0.39446, 0.026759),
    vec3<f32>(-1.09501, 1.55754, 0.023615),
    vec3<f32>(-0.25297, -1.95218, 0.020840),
);

// Under a blur a slide is read a little past its own edge too, into the clear room around its
// picture (uSpread), where a coarse mip of it goes softly to nothing: two slides may then be at
// one point, and both count. With no blur the first slide found is the only one.
fn slides(s: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> vec4<f32> {
    var c = vec4<f32>(0.0);
    let e = 1.0 + u.uSpread * 2.0 / u.uCell;
    for (var i = 0; i < BENT; i++) {
        if f32(i) >= u.uCount {
            break;
        }
        let b = u.uBox[i];
        let l = (s - b.xy) / b.zw;
        if abs(l.x) < e.x && abs(l.y) < e.y {
            let n = u.uLook[i].y;
            let cell = vec2<f32>(n - u.uCols * floor(n / u.uCols), floor(n / u.uCols)) * (u.uCell + u.uGutter * 2.0) + u.uGutter;
            let k = u.uCell / (2.0 * b.zw) / u.uAtlas;
            c += textureSampleGrad(pictures, smoothly, (cell + (l * 0.5 + 0.5) * u.uCell) / u.uAtlas, gx * k, gy * k) * u.uLook[i].x;
            if u.uSpread == 0.0 {
                break;
            }
        }
    }
    return c;
}

// The slides at a point, out of focus by a radius of g (px; under a quarter of a device pixel: as they are).
fn look(s: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>, g: f32) -> vec4<f32> {
    if g * u.uRatio <= 0.25 {
        return slides(s, gx, gy);
    }
    let far = max(1.0, 0.8862 * g * u.uRatio);
    var c = vec4<f32>(0.0);
    for (var k = 0; k < 16; k++) {
        let t = TAPS[k];
        c += t.z * slides(s + g * t.xy, gx * far, gy * far);
    }
    return c;
}

@fragment
fn soft(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let px = (pos.xy - u.uAt) / u.uGrain;
    let at = place(px);
    let s = bent(at);
    let d = slope(px);
    // The blur at this point: that of the layers of backdrop-filter that would lie over it, each
    // twice the one inside it and coming in over its own band of the end (uEdge), as one radius.
    var g = 0.0;
    if u.uBlur > 0.0 {
        let t = clamp(1.0 - min(at.x, u.uWindow.x - at.x) / u.uEdge, 0.0, 1.0);
        var v = 0.0;
        for (var i = 0; i < 4; i++) {
            let r = u.uBlur / exp2(f32(3 - i));
            v += r * r * clamp(t * 4.0 - f32(i), 0.0, 1.0);
        }
        g = sqrt(v) * 1.100;
    }
    var c = look(s, d.x, d.y, g);
    if u.uSplit > 0.0 {
        let far = turn(vec2<f32>(pushed(at) * u.uSplit, 0.0));
        c = split(c, look(s + far, d.x, d.y, g), look(s - far, d.x, d.y, g));
    }
    return hand_over(c, at, u.uHand);
}
