// The band that crosses the screen in place of the wave (glass-sweep.ts, `FRAGMENT`), ported there from
// glimm (glimm.dev, MIT, Noman Ijaz): premultiplied, over the page.

struct Band {
  // What a ring comes out from under: its centre and half size, in pixels (no size: nothing).
  uUnder: vec4f,
  uC0: vec4f,
  uC1: vec4f,
  uC2: vec4f,
  uC3: vec4f,
  uPalA: vec4f,
  uPalB: vec4f,
  uPalC: vec4f,
  uPalD: vec4f,
  uRes: vec2f,
  // Where the crest starts and ends, in screens from the side it leaves.
  uTravel: vec2f,
  // Where the ring opens, in pixels from the top left corner.
  uOrigin: vec2f,
  uTime: f32,
  // 0..1 along the travel.
  uProgress: f32,
  uAlpha: f32,
  uTight: f32,
  // 0 top, 1 bottom, 2 left, 3 right, 4 a ring from uOrigin.
  uFrom: f32,
  // How far in from the edges its colour is left, in pixels (0: none).
  uEdge: f32,
  // How long the wake behind the front is, in pixels (0: a crest).
  uWake: f32,
  // How thick the pale line at the front is, in pixels.
  uLine: f32,
  // How many specks of light the wake carries, 0..1.
  uDots: f32,
  uDpr: f32,
  // How far past an edge the front is when its colour has gone, in screens.
  uLinger: f32,
  // The corner radius of what a ring comes out from under, in pixels, and how much of it is still kept clear, 0..1.
  uUnderR: f32,
  uUnderA: f32,
  // How much the page away from uOrigin darkens (while it leans in), 0..1.
  uDusk: f32,
  // How far the colours run across the band and along it.
  uTones: f32,
  // 1: four colours of its own, 0: the palette.
  uStops: f32,
  uHue: f32,
  uBrightness: f32,
  uSwell: f32,
  // How far the ends trail the middle, in screen heights.
  uCurve: f32,
  // Where the curve centres, 0..1 across.
  uCenter: f32,
  uPad: f32,
}
@group(0) @binding(0) var<uniform> u: Band;

const PI = 3.14159265359;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(f32(i & 1u) * 2.0 - 1.0, 1.0 - f32(i >> 1u) * 2.0, 0.0, 1.0);
}

// GLSL's `mod`.
fn modulo(a: f32, b: f32) -> f32 {
  return a - b * floor(a / b);
}

fn pal(t: f32) -> vec3f {
  if (u.uStops < 0.5) { return u.uPalA.xyz + u.uPalB.xyz * cos(2.0 * PI * (u.uPalC.xyz * t + u.uPalD.xyz)); }
  // Four colours in a ring, each run into the next.
  // (A hair under nothing, fract() may come to a whole 1, which would be the start of the last colour and not its end.)
  let f = min(fract(t), 0.99999994) * 4.0;
  let k = smoothstep(0.0, 1.0, fract(f));
  if (f < 1.0) { return mix(u.uC0.xyz, u.uC1.xyz, k); }
  if (f < 2.0) { return mix(u.uC1.xyz, u.uC2.xyz, k); }
  if (f < 3.0) { return mix(u.uC2.xyz, u.uC3.xyz, k); }
  return mix(u.uC3.xyz, u.uC0.xyz, k);
}

// The page under the band darkens a little while it leans in, least at the point it leans towards.
fn dusked(c: vec4f, at: vec2f) -> vec4f {
  if (u.uDusk <= 0.0) { return c; }
  let near = exp(-distance(at, u.uOrigin) / (0.45 * min(u.uRes.x, u.uRes.y)));
  return vec4f(c.rgb, c.a + (1.0 - c.a) * u.uDusk * (1.0 - near));
}

@fragment
fn band(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  // From the top left corner; `uv` from the bottom left.
  let s = pos.xy / u.uRes;
  let uv = vec2f(s.x, 1.0 - s.y);
  // What a ring comes out from under is left clear: the band is drawn around it, not over it.
  var clear = 1.0;
  if (u.uUnder.z > 0.0) {
    let q = abs(s * u.uRes - u.uUnder.xy) - u.uUnder.zw + u.uUnderR;
    let edge = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - u.uUnderR;
    clear = mix(1.0, smoothstep(-0.5 * u.uDpr, 0.5 * u.uDpr, edge), u.uUnderA);
  }
  let pos_ = u.uTravel.x + u.uProgress * (u.uTravel.y - u.uTravel.x);
  var cross = s.x;
  // What d is measured in, in pixels.
  var unit = u.uRes.y;
  var d: f32;
  if (u.uFrom > 3.5) {
    // A ring: how far out from where it opened, in screen heights.
    d = distance(s * u.uRes, u.uOrigin) / u.uRes.y - pos_;
  } else {
    // A band: away from the side it leaves, down the screen from the top.
    let sideways = u.uFrom > 1.5;
    var axis = select(s.y, s.x, sideways);
    if (sideways) { cross = s.y; }
    if (modulo(u.uFrom, 2.0) > 0.5) { axis = 1.0 - axis; }
    let shape = select(u.uRes.y / u.uRes.x, u.uRes.x / u.uRes.y, sideways);
    if (sideways) { unit = u.uRes.x; }

    // The ends trail the middle on a parabola.
    let c = (cross - u.uCenter) / 0.5;
    let cc = clamp(c, -1.0, 1.0);
    d = axis - pos_ + u.uCurve * cc * cc;
    // Measured square to the band, not along its travel: its slanted ends would come out thinner.
    // Past the end of the curve (a band centred on something near a side of the screen runs straight
    // from there on) the measure is let go over a quarter of the screen, not at once: the band would
    // change its width along a line.
    let bend = 2.0 * u.uCurve * cc / 0.5 * (1.0 - smoothstep(1.0, 1.5, abs(c))) * shape;
    d /= sqrt(1.0 + bend * bend);
  }
  let at = s * u.uRes;
  if (u.uWake > 0.5 && u.uStops > 0.5) {
    // A front with a wake. From the front back: a pale line, the light colour, the vivid one, then the
    // deep one thinning out; ahead of it, a faint dark haze.
    let far = d * unit;
    var turn = cross;
    if (u.uFrom > 3.5) { turn = atan2(at.y - u.uOrigin.y, at.x - u.uOrigin.x) / (2.0 * PI); }
    let uneven = 1.0 + u.uTones * (sin(turn * 2.0 * PI * 3.0 + u.uTime * 0.6) * 0.18 + sin(turn * 2.0 * PI * 7.0 - u.uTime * 0.4) * 0.08);
    let b = max(-far, 0.0) / (u.uWake * uneven);
    let a = max(far, 0.0) / (u.uWake * 0.3);
    var wakeCol = mix(u.uC1.xyz, u.uC0.xyz, clamp((b - 0.22) / 0.4, 0.0, 1.0));
    if (b < 0.07) { wakeCol = mix(u.uC3.xyz, u.uC2.xyz, b / 0.07); }
    else if (b < 0.22) { wakeCol = mix(u.uC2.xyz, u.uC1.xyz, (b - 0.07) / 0.15); }
    let wakeA = step(far, 0.0) * min(0.9 * exp(-b * 4.5) + 0.35 * (1.0 - smoothstep(0.35, 1.0, b)), 1.0);
    let hazeA = step(0.0, far) * 0.45 * exp(-a * a * 1.6);
    var rgb = u.uC0.xyz * 0.45 * hazeA + wakeCol * wakeA;
    var alpha = hazeA + wakeA;

    // Specks of light in the wake, each in a cell of its own, coming and going.
    let cell = floor(at / (16.0 * u.uDpr));
    let h = fract(sin(dot(cell, vec2f(127.1, 311.7))) * 43758.5453);
    let spot = (cell + 0.2 + 0.6 * vec2f(fract(h * 17.0), fract(h * 71.0))) * 16.0 * u.uDpr;
    var speck = step(1.0 - u.uDots * 0.35, h) * (1.0 - smoothstep(0.5 * u.uDpr, 1.5 * u.uDpr, distance(at, spot)));
    speck *= (0.5 + 0.5 * sin(u.uTime * 3.0 + h * 40.0)) * step(far, 0.0) * (1.0 - smoothstep(0.1, 1.0, b));
    rgb = rgb * (1.0 - speck) + vec3f(speck);
    alpha = alpha * (1.0 - speck) + speck;

    // The colour it leaves on the edges of the screen: pale as it arrives, then vivid, then deep, then gone.
    let behindIt = max(-d, 0.0);
    let inset = min(min(at.x, u.uRes.x - at.x), min(at.y, u.uRes.y - at.y)) / max(u.uEdge, 1.0);
    let age = clamp(behindIt / u.uLinger, 0.0, 1.0);
    var rimCol = mix(u.uC1.xyz, u.uC0.xyz, (age - 0.4) / 0.6);
    if (age < 0.12) { rimCol = mix(u.uC3.xyz, u.uC2.xyz, age / 0.12); }
    else if (age < 0.4) { rimCol = mix(u.uC2.xyz, u.uC1.xyz, (age - 0.12) / 0.28); }
    rimCol = mix(rimCol, u.uC0.xyz, clamp(inset * 0.6, 0.0, 1.0));
    let rimA = exp(-inset * inset) * smoothstep(0.0, 0.04, behindIt) * (1.0 - smoothstep(0.55, 1.0, age)) * step(0.5, u.uEdge);
    rgb = rgb * (1.0 - rimA) + rimCol * rimA;
    alpha = alpha * (1.0 - rimA) + rimA;

    // The line at the front, over all of it.
    let line = 0.85 * exp(-far * far / (u.uLine * u.uLine));
    rgb = rgb * (1.0 - line) + mix(u.uC3.xyz, vec3f(1.0), 0.6) * line;
    alpha = alpha * (1.0 - line) + line;

    let k = min(u.uAlpha, 1.0);
    return dusked(vec4f(rgb * u.uBrightness * k, alpha * k) * clear, at);
  }

  let band = exp(-d * d * u.uTight);

  // The slope of the crest, as if it stood up from the page: the colours turn with it.
  let slope = -2.0 * d * u.uTight * band;
  let N = normalize(vec3f(0.0, -slope * 0.18, 1.0));

  // A short, faint wake behind the crest, and a halo while it is mid-screen.
  let behind = max(-d, 0.0);
  let trail = smoothstep(0.0, 0.08, behind) * (1.0 - smoothstep(0.12, 0.65, behind)) * 0.10;
  let halo = exp(-d * d * 2.5) * 0.05 * 4.0 * u.uProgress * (1.0 - u.uProgress);
  // The colour it leaves on the edges of the screen, where it has passed.
  let inset = min(min(at.x, u.uRes.x - at.x), min(at.y, u.uRes.y - at.y)) / max(u.uEdge, 1.0);
  let rim = exp(-inset * inset) * smoothstep(0.0, 0.12, behind) * step(0.5, u.uEdge);
  let intensity = clamp(max(band, trail) + halo * (1.0 - band) + rim, 0.0, 1.0);

  let ripple = sin(cross * 12.0 + uv.y * 3.0 + u.uTime * 0.40) * 0.015;
  var t = N.y * 0.08 + uv.y * 0.90 + cross * 0.16 + ripple + u.uHue + u.uTime * 0.04;
  // Several tones at once: the colours run across the band, front to back, and drift along it.
  var along = cross;
  if (u.uFrom > 3.5) { along = atan2(at.y - u.uOrigin.y, at.x - u.uOrigin.x) / (2.0 * PI); }
  t += u.uTones * (d * 2.4 + sin(along * 2.0 * PI * 2.0 + u.uTime * 0.30) * 0.14 + sin(along * 2.0 * PI * 5.0 - u.uTime * 0.22) * 0.06);
  // Neighbouring hues run into one another instead of standing in lanes (less so with tones on: they would run into one).
  let near = mix(0.18, 0.05, clamp(u.uTones, 0.0, 1.0));
  let col = (pal(t) * 0.50 + pal(t - near) * 0.25 + pal(t + near) * 0.25) * u.uBrightness;

  let H = normalize(normalize(vec3f(0.35, 0.55, 0.9)) + vec3f(0.0, 0.0, 1.0));
  let fresnel = pow(1.0 - clamp(N.z, 0.0, 1.0), 3.0);
  let spec = pow(clamp(dot(N, H), 0.0, 1.0), 80.0);

  // Weaker as it comes on and as it leaves the screen.
  let entry = mix(0.2, 1.0, 4.0 * u.uProgress * (1.0 - u.uProgress));
  let bodyA = intensity * u.uAlpha * entry;
  let high = band * u.uAlpha * entry * u.uSwell;
  let emit = (col * fresnel * 0.55 + vec3f(spec) * 1.1) * high;
  return dusked(vec4f(col * bodyA + emit, min(bodyA + (fresnel * 0.4 + spec * 0.9) * high, 1.0)) * clear, at);
}
