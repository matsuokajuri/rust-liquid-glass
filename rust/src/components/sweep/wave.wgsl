// The wave that crosses the screen: a port of the four programs of glass-wave-renderer.ts, which is taken
// whole from Distortion Waves 0.1.0 by Jakub Antalik (libraries.dev/waves),
// github.com/Jakubantalik/Libraries.dev, packages/distortion-waves/src/renderer.ts.
//
// MIT License. Copyright (c) 2026 Jakub Antalik.
// Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
// associated documentation files (the "Software"), to deal in the Software without restriction,
// including without limitation the rights to use, copy, modify, merge, publish, distribute,
// sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions: The above copyright notice and this
// permission notice shall be included in all copies or substantial portions of the Software.
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
// NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
// NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
// DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

@group(0) @binding(1) var smoothly: sampler;

struct Quad {
  @builtin(position) at: vec4f,
  @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Quad {
  let p = vec2f(f32(i & 1u), f32(i >> 1u));
  return Quad(vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p);
}

// Plain copy, for the downsample (bilinear from a mipmapped source).
struct Copied {
  // What part of the source is read, from its top left: turned over where a side is negative.
  uPart: vec4f,
  uLod: f32,
}
@group(0) @binding(0) var<uniform> uCopy: Copied;
@group(0) @binding(2) var uTex: texture_2d<f32>;

@fragment
fn copy(q: Quad) -> @location(0) vec4f {
  return textureSampleLevel(uTex, smoothly, uCopy.uPart.xy + q.uv * uCopy.uPart.zw, uCopy.uLod);
}

// Separable gaussian, one axis per pass; the input is already downsampled.
struct Blurred {
  uStep: vec2f,
  uSigma: f32,
}
@group(0) @binding(0) var<uniform> uBlurred: Blurred;

@fragment
fn blur(q: Quad) -> @location(0) vec4f {
  let sigma = uBlurred.uSigma;
  let r = min(ceil(sigma * 3.0), 48.0);
  var acc = vec4f(0.0);
  var wsum = 0.0;
  for (var i = -r; i <= r; i += 1.0) {
    let w = exp(-0.5 * i * i / (sigma * sigma));
    acc += textureSampleLevel(uTex, smoothly, q.uv + uBlurred.uStep * i, 0.0) * w;
    wsum += w;
  }
  return acc / wsum;
}

struct Wave {
  // The front: its place, spine, radius, squash, time, energy, swell, the area's size, gravity, glow,
  // the radius the edges are cleared within, the rim, its tilt, whether it is a ring, what it holds
  // clear, whether it has been launched, and the radius the hairline is cleared within.
  uF: array<vec4f, 5>,
  uPal: array<vec4f, 9>,
  uLumps: array<vec4f, 7>,
  uAhead: vec4f,
  uBehind: vec4f,
  uSize: vec2f,
  uPx: vec2f,
  uContent: f32,
  uRevealed: f32,
  uLens: f32,
  uSame: f32,
  uRound: f32,
  uFloor: f32,
  uRelease: f32,
  uAmplitude: f32,
  uLensWidth: f32,
  uAberration: f32,
  uBlur: f32,
  uBlurAhead: f32,
  uBlurBehind: f32,
  uNear: f32,
  uPalCount: f32,
  uLead: f32,
  uTail: f32,
  uStrength: f32,
  uRimWidth: f32,
  uRimSoftness: f32,
  uCorner: f32,
  uUneven: f32,
  uPulse: f32,
  uHairW: f32,
  uHairO: f32,
  uHairWhite: f32,
  uLight: f32,
  uPad: f32,
}
@group(0) @binding(0) var<uniform> u: Wave;
// The screen ahead of the front and the one behind it: sharp, and its near and far blurred copies.
@group(0) @binding(2) var uC0: texture_2d<f32>;
@group(0) @binding(3) var uC1: texture_2d<f32>;
@group(0) @binding(4) var uC2: texture_2d<f32>;
@group(0) @binding(5) var uR0: texture_2d<f32>;
@group(0) @binding(6) var uR1: texture_2d<f32>;
@group(0) @binding(7) var uR2: texture_2d<f32>;

const coverZone = 60.0;
const PI = 3.14159265;

fn front(i: u32) -> f32 {
  return u.uF[i >> 2u][i & 3u];
}

struct Field {
  d: f32,
  n: vec2f,
  q: vec2f,
  raw: vec2f,
  g: f32,
}

fn heldAt(p: vec2f) -> f32 {
  if (front(16u) <= 0.0) { return 1.0; }
  return smoothstep(front(16u) * 0.9, front(16u) * 1.8, length(p - vec2f(front(0u), front(1u))));
}

fn fieldAt(p: vec2f) -> Field {
  let raw = p - vec2f(front(0u), front(1u));
  let cs = cos(front(14u));
  let sn = sin(front(14u));
  let q = vec2f(cs * raw.x + sn * raw.y, -sn * raw.x + cs * raw.y);
  let spine = front(2u);
  let radius = front(3u);
  let squash = front(4u);
  let time = front(5u);
  let swell = front(7u);
  let mx = q.x * squash;
  let v = vec2f(max(abs(mx) - spine, 0.0), q.y);
  let l = max(length(v), 1e-3);
  let grad = vec2f(v.x * sign(q.x) * squash, v.y) / l;
  let g = max(length(grad), 1e-3);
  var bend: f32;
  if (front(15u) > 0.5) {
    let a = atan2(q.y, q.x);
    bend = 0.62 * sin(2.0 * a + time * 1.1) + 0.38 * sin(3.0 * a - time * 1.5 + 1.7);
  } else {
    let s = mx * 0.0058;
    bend = 0.62 * sin(s + time * 1.1) + 0.38 * sin(s * 2.1 - time * 1.5 + 1.7);
  }
  let n = grad / g;
  return Field((l - radius) / g + swell * bend, vec2f(cs * n.x - sn * n.y, sn * n.x + cs * n.y), q, raw, g);
}

// The progressive blur, as the stacked blurred copies: near over sharp, far over that, each taking
// over where the last ends.
fn stacked(a: texture_2d<f32>, b: texture_2d<f32>, c: texture_2d<f32>, s: vec2f, tn: f32, tf: f32) -> vec3f {
  let uv = clamp(s, vec2f(0.5), u.uSize - 0.5) / u.uSize;
  var col = textureSampleLevel(a, smoothly, uv, 0.0).rgb;
  if (tn > 0.0) { col = mix(col, textureSampleLevel(b, smoothly, uv, 0.0).rgb, tn); }
  if (tf > 0.0) { col = mix(col, textureSampleLevel(c, smoothly, uv, 0.0).rgb, tf); }
  return col;
}

fn side(behind: bool, s: vec2f, tn: f32, tf: f32) -> vec3f {
  if (behind) { return stacked(uR0, uR1, uR2, s, tn, tf); }
  return stacked(uC0, uC1, uC2, s, tn, tf);
}

fn lensed(behind: bool, s: vec2f, split: vec2f, tn: f32, tf: f32) -> vec3f {
  if (dot(split, split) < 0.0625) { return side(behind, s, tn, tf); }
  var spectrum = array<vec3f, 5>(
    vec3f(0.571, 0.0, 0.0), vec3f(0.343, 0.206, 0.0), vec3f(0.086, 0.588, 0.086), vec3f(0.0, 0.206, 0.343), vec3f(0.0, 0.0, 0.571)
  );
  var o = vec3f(0.0);
  for (var i = 0; i < 5; i++) {
    let along = f32(i) / 4.0 * 2.0 - 1.0;
    o += side(behind, s + split * along, tn, tf) * spectrum[i];
  }
  return o;
}

fn continuousRectSDF(p: vec2f, halfSize: vec2f, radius: f32) -> f32 {
  let a = min(radius * 1.528665, min(halfSize.x, halfSize.y));
  let q = abs(p) - (halfSize - a);
  if (q.x <= 0.0 || q.y <= 0.0) { return max(abs(p.x) - halfSize.x, abs(p.y) - halfSize.y); }
  const n = 3.26;
  let v = q / a;
  let norm = pow(pow(v.x, n) + pow(v.y, n), 1.0 / n);
  let gg = pow(v / max(norm, 1e-4), vec2f(n - 1.0));
  return (norm - 1.0) * a / max(length(gg), 1e-3);
}

// The area's edge: the continuous corners of an iOS screen, or the circular ones CSS draws.
fn edgeSDF(p: vec2f, halfSize: vec2f, radius: f32) -> f32 {
  if (u.uRound < 0.5) { return continuousRectSDF(p, halfSize, radius); }
  let r = min(radius, min(halfSize.x, halfSize.y));
  let q = abs(p) - (halfSize - r);
  return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn perimeterAt(p: vec2f, halfSize: vec2f, r: f32) -> vec2f {
  let ex = max(halfSize.x - r, 0.0);
  let ey = max(halfSize.y - r, 0.0);
  let arc = 0.5 * PI * r;
  let P = 4.0 * (ex + ey + arc);
  let ax = abs(p.x);
  let ay = abs(p.y);
  if (ax > ex && ay > ey) {
    let v = p - vec2f(sign(p.x) * ex, sign(p.y) * ey);
    var a: f32;
    var base: f32;
    if (p.x >= 0.0 && p.y < 0.0) { a = atan2(v.x, -v.y); base = ex; }
    else if (p.x >= 0.0) { a = atan2(v.y, v.x); base = ex + arc + 2.0 * ey; }
    else if (p.y >= 0.0) { a = atan2(-v.x, v.y); base = 3.0 * ex + 2.0 * arc + 2.0 * ey; }
    else { a = atan2(-v.y, -v.x); base = 3.0 * ex + 3.0 * arc + 4.0 * ey; }
    return vec2f(base + r * clamp(a, 0.0, 0.5 * PI), P);
  }
  var sideHit = (halfSize.x - ax) < (halfSize.y - ay);
  if (ax > ex) { sideHit = true; } else if (ay > ey) { sideHit = false; }
  if (sideHit) {
    return vec2f(select(3.0 * ex + 3.0 * arc + 2.0 * ey + (ey - p.y), ex + arc + (p.y + ey), p.x >= 0.0), P);
  }
  return vec2f(select(ex + 2.0 * arc + 2.0 * ey + (ex - p.x), select(P + p.x, p.x, p.x >= 0.0), p.y < 0.0), P);
}

fn rimThickness(s: f32, P: f32) -> f32 {
  var t = 0.08;
  for (var i = 0; i < 7; i++) {
    let lump = u.uLumps[i];
    var ds = s - lump.x;
    ds -= P * floor(ds / P + 0.5);
    let k = ds / lump.y;
    t += lump.z * exp(-k * k);
  }
  return t / 1.0498;
}

fn dither(p: vec2f) -> f32 {
  return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))) - 0.5;
}

fn paletteAt(at: f32) -> vec3f {
  let count = i32(u.uPalCount);
  // (A hair under nothing, fract() may come to a whole 1, which would be the start of the last colour and not its end.)
  let x = min(fract(at), 0.99999994) * u.uPalCount;
  let i = min(i32(x), count - 1);
  let j = select(i + 1, 0, i + 1 == count);
  var m = fract(x);
  m = m * m * (3.0 - 2.0 * m);
  return mix(u.uPal[i].xyz, u.uPal[j].xyz, m);
}

fn oklabToSRGB(c: vec3f) -> vec3f {
  var l = c.x + 0.3963377774 * c.y + 0.2158037573 * c.z;
  var m = c.x - 0.1055613458 * c.y - 0.0638541728 * c.z;
  var s = c.x - 0.0894841775 * c.y - 1.2914855480 * c.z;
  l = l * l * l;
  m = m * m * m;
  s = s * s * s;
  let lin = clamp(vec3f(
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s
  ), vec3f(0.0), vec3f(1.0));
  return mix(12.92 * lin, 1.055 * pow(lin, vec3f(1.0 / 2.4)) - 0.055, step(vec3f(0.0031308), lin));
}

@fragment
fn wave(quad: Quad) -> @location(0) vec4f {
  // (The dither is counted from the bottom, as WebGL counts its rows.)
  let speck = dither(vec2f(quad.at.x, u.uPx.y - quad.at.y));
  let p = quad.at.xy * (u.uSize.x / u.uPx.x);

  let w = fieldAt(p);
  let energy = front(6u);
  let gravity = front(10u);
  let held = heldAt(p);

  // ─── The two screens, through the swell ───
  var s = p;
  var split = vec2f(0.0);
  if (u.uLens > 0.5) {
    let v = w.d / (u.uLensWidth * select(1.5, 0.85, w.d > 0.0));
    let lift = exp(-v * v);
    let r = max(length(w.raw), 1.0);
    let swollen = w.n * energy * u.uAmplitude * lift * held;
    let inward = w.raw / r;
    s = p - swollen + inward * gravity * exp(-r / 900.0) * held;
    split = (swollen - inward * gravity * exp(-r / 240.0) * held) * u.uAberration;
  }
  // The progressive blur, read where the pixel is.
  let bu = w.d / select(u.uBlurBehind, u.uBlurAhead, w.d > 0.0);
  let radius = energy * u.uBlur * exp(-bu * bu) * held;
  var tn = clamp(radius / max(u.uNear, 1e-3), 0.0, 1.0);
  tn = tn * tn * (3.0 - 2.0 * tn);
  var tf = clamp((radius - u.uNear) / max(u.uBlur - u.uNear, 1e-3), 0.0, 1.0);
  tf = tf * tf * (3.0 - 2.0 * tf);

  let content = u.uContent > 0.5;
  let same = u.uSame > 0.5;
  var cover = 1.0;
  if (content && front(17u) > 0.5) { cover = smoothstep(-coverZone, coverZone, w.d); }
  if (!content) { cover = 0.0; }

  // How much of this pixel the canvas owns. All of it when opaque; over a page, only what the wave
  // changes: where the lens moves, splits or blurs the screen, and where the revealed screen has taken
  // over from the content the page is still showing. Each reaches 1 well before its effect can be
  // seen, so the hand-over to the page has no seam.
  var own = u.uFloor;
  if (own < 1.0) {
    let moved = max(smoothstep(0.03, 0.4, length(s - p)), smoothstep(0.03, 0.4, length(split)));
    own = max(own, max(moved, smoothstep(0.0, 0.6, radius)));
    // (Of glass-sweep.ts, for a whole page: behind the front the page itself is the revealed screen
    // already, so the canvas lets go of it uRelease points behind the front. 0: it keeps all of it.)
    var kept = 1.0;
    if (u.uRelease > 0.0) { kept = smoothstep(-u.uRelease - 40.0, -u.uRelease, w.d); }
    if (!same && content) { own = max(own, (1.0 - smoothstep(0.9, 1.0, cover)) * kept); }
  }

  var col = vec3f(0.0);
  if (own > 0.0) {
    if (same) {
      col = lensed(false, s, split, tn, tf);
    } else {
      let showRevealed = u.uRevealed > 0.5 && w.d <= coverZone + 6.0 && cover < 1.0;
      if (showRevealed) { col = lensed(true, s, split, tn, tf); }
      if (cover > 0.0) { col = mix(col, lensed(false, s, split, tn, tf), cover); }
    }
  }

  // ─── The colour ───
  let d = w.d;
  let time = front(5u);
  let glow = front(11u);
  let rim = front(13u);
  // (`p - u.uSize * 0.5` in one rounding, as the compiler a browser on Windows uses makes of it: which side a pixel on the
  // diagonal of a corner belongs to hangs on the last bit.)
  let c = fma(quad.at.xy, vec2f(u.uSize.x / u.uPx.x), u.uSize * -0.5);
  let inset = max(-edgeSDF(c, u.uSize * 0.5, u.uCorner), 0.0);
  let nearEdge = rim > 0.0 && inset < max(u.uRimWidth * 2.2 * (1.0 + 1.9 * u.uUneven), u.uHairW * 0.5 + 0.75);
  if (glow <= 0.0 && !nearEdge) {
    return vec4f((col + speck / 255.0) * own, own);
  }
  let ring = front(15u) > 0.5;
  let turn = atan2(w.q.y, w.q.x);
  let along = w.q.x * 0.0068;
  var lobes: f32;
  if (ring) {
    lobes = 0.5 + 0.5 * sin(2.0 * turn + time * 1.4) * cos(turn - time * 0.7 + 1.2);
  } else {
    lobes = 0.5 + 0.5 * sin(along * 1.3 + time * 1.4) * cos(along * 0.6 - time * 0.7 + 1.2);
  }
  var bandA = 0.0;
  if (glow > 0.0 && d < u.uLead) {
    if (d >= 0.0) {
      let k = 1.0 - d / u.uLead;
      bandA = k * k * k * (k * (k * 6.0 - 15.0) + 10.0);
    } else {
      bandA = pow(1.0 - clamp(-d / (u.uTail * mix(0.6, 1.3, lobes)), 0.0, 1.0), 2.3);
    }
    bandA *= glow * u.uStrength * mix(0.6, 1.0, exp(-inset / 140.0)) * held;
  }
  let aroundA = atan2(c.y / u.uSize.y, c.x / u.uSize.x);
  var rimA = 0.0;
  var hairA = 0.0;
  var shimmer = 0.5;
  if (nearEdge) {
    let edge = perimeterAt(c, u.uSize * 0.5, u.uCorner);
    var thickness = 1.0;
    if (u.uUneven > 0.0) { thickness = max(1.0 + (rimThickness(edge.x, edge.y) - 1.0) * u.uUneven, 0.04); }
    let hk = inset / (u.uRimWidth * thickness);
    let hug = exp(-hk * hk);
    let reached = 1.0 - smoothstep(-u.uLead * 0.7, u.uLead * 0.5, d);
    let kept = smoothstep(-u.uRimSoftness, u.uRimSoftness, d + (front(3u) - front(12u)) / w.g);
    shimmer = 0.5 + 0.5 * sin(time * 3.4 - edge.x / edge.y * 4.0 * PI);
    rimA = hug * reached * kept * rim * mix(1.0, 0.7 + 0.3 * shimmer, u.uPulse);
    if (u.uHairW > 0.0) {
      let line = 1.0 - smoothstep(u.uHairW * 0.5, u.uHairW * 0.5 + 0.75, inset);
      let hairKept = smoothstep(-u.uRimSoftness, u.uRimSoftness, d + (front(3u) - front(18u)) / w.g);
      hairA = line * reached * hairKept * rim * u.uHairO
        * mix(0.5, 1.0, smoothstep(0.1, 1.5, thickness))
        * mix(1.0, 0.55 + 0.45 * shimmer, u.uPulse);
    }
  }
  let a = 1.0 - (1.0 - bandA) * (1.0 - rimA);
  let total = 1.0 - (1.0 - a) * (1.0 - hairA);
  if (total <= 0.0005) {
    return vec4f((col + speck / 255.0) * own, own);
  }
  var flow = 0.62 + time * 0.13 + d * 0.0015;
  if (ring) {
    flow = 0.62 + turn / (2.0 * PI) + time * 0.13 + d * 0.0015;
  } else {
    flow = 0.62 + along * 0.2 + time * 0.13 + d * 0.0015 + 0.05 * sin(w.q.y * 0.009 + time);
  }
  var lab = paletteAt(flow);
  let e1 = abs((d - 30.0) / 50.0);
  let e2 = abs((d + 84.0) / 72.0);
  let e3 = abs((d + 8.0) / 26.0);
  lab = mix(lab, u.uAhead.xyz, 0.5 * exp(-pow(e1, 2.0)));
  lab = mix(lab, u.uBehind.xyz, 0.5 * exp(-pow(e2, 2.0)));
  lab = vec3f(lab.x, lab.yz * 1.22);
  // The near-white core just behind the front: a glow on a dark screen, a milky ring on a light one.
  lab = mix(lab, vec3f(0.99, 0.0, 0.0), 0.7 * (1.0 - u.uLight) * exp(-pow(e3, 2.0)));
  var rimLab = paletteAt(aroundA / (2.0 * PI) + time * (0.12 + 0.25 * u.uPulse) + inset * 0.0012);
  rimLab = vec3f(rimLab.x, rimLab.yz * 1.1);
  lab = mix(lab, rimLab, rimA / (rimA + bandA + 1e-4));
  var rgb = oklabToSRGB(lab);
  if (hairA > 0.0) {
    // The edge line leans to white on a dark surface, to near-black on a light one.
    let hair = mix(oklabToSRGB(rimLab), mix(vec3f(1.0), vec3f(0.05), u.uLight), u.uHairWhite * (0.5 + 0.5 * shimmer));
    rgb = (rgb * a * (1.0 - hairA) + hair * hairA) / total;
  }
  let noise = speck * 2.0 / 255.0;
  // The colour over the screens, premultiplied, so it lies as well over the page where the canvas is clear.
  let over = clamp(total + noise, 0.0, 1.0);
  return vec4f(col * own * (1.0 - over) + clamp(rgb + noise, vec3f(0.0), vec3f(1.0)) * over, 1.0 - (1.0 - own) * (1.0 - over));
}

// The particles: a square for each, as large as the largest needs.
struct Dots {
  uSize: vec2f,
  uPx: vec2f,
  uScale: f32,
  uPoint: f32,
  uLight: f32,
}
@group(0) @binding(0) var<uniform> uDots: Dots;

struct Dot {
  @builtin(position) at: vec4f,
  @location(0) coord: vec2f,
  // Opacity (fraction) and size in points (whole part / 10).
  @location(1) @interpolate(flat) a: f32,
}

@vertex
fn dots(@builtin(vertex_index) i: u32, @location(0) dot: vec3f) -> Dot {
  let coord = vec2f(f32(i & 1u), f32(i >> 1u));
  let clip = vec2f(dot.x / uDots.uSize.x * 2.0 - 1.0, 1.0 - dot.y / uDots.uSize.y * 2.0);
  let off = (coord - 0.5) * uDots.uPoint * 2.0 / uDots.uPx;
  return Dot(vec4f(clip.x + off.x, clip.y - off.y, 0.0, 1.0), coord, dot.z);
}

@fragment
fn speck(d: Dot) -> @location(0) vec4f {
  let a = fract(d.a);
  let size = floor(d.a) / 10.0;
  let r = length(d.coord - 0.5) * uDots.uPoint;
  let edge = size * uDots.uScale * 0.5;
  let cov = clamp(edge - r + 0.5, 0.0, 1.0);
  // White particles on a dark surface, near-black on a light one.
  return vec4f(mix(vec3f(1.0), vec3f(0.05), uDots.uLight) * a * cov, a * cov);
}
