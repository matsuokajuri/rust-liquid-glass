// What a sweep lays over the page besides the wave itself: a picture of one of the two pages, cut along
// the front, as the browser cuts the old page's picture of a view transition (`clip-path`, or a mask
// where the one runs into the other); and the canvas the wave is drawn in.

struct Laid {
  // From device px to a place of the picture (0 to 1): its top left, and how much a px is.
  uFrom: vec4f,
  // The veil: its corner and its size, in device px.
  uVeil: vec4f,
  // The corners of the cut, two to a vector, in device px.
  uCut: array<vec4f, 32>,
  // How many they are (0: the picture is whole), and whether the veil counts in their place.
  uCount: f32,
  uSoft: f32,
  uPad: vec2f,
}
@group(0) @binding(0) var<uniform> u: Laid;
@group(0) @binding(1) var smoothly: sampler;
@group(0) @binding(2) var picture: texture_2d<f32>;
@group(0) @binding(3) var veil: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(f32(i & 1u) * 4.0 - 1.0, 1.0 - f32(i >> 1u) * 4.0, 0.0, 1.0);
}

fn corner(i: u32) -> vec2f {
  let two = u.uCut[i >> 1u];
  return select(two.zw, two.xy, (i & 1u) == 0u);
}

// How much of the pixel is inside the polygon (even-odd).
fn inside(p: vec2f) -> f32 {
  let n = u32(u.uCount);
  var near = 1e9;
  var within = false;
  var a = corner(n - 1u);
  for (var i = 0u; i < n; i++) {
    let b = corner(i);
    let ab = b - a;
    let ap = p - a;
    let long = dot(ab, ab);
    if (long > 0.0) {
      let to = ap - ab * clamp(dot(ap, ab) / long, 0.0, 1.0);
      near = min(near, dot(to, to));
      if ((a.y > p.y) != (b.y > p.y) && ap.x * abs(ab.y) < ab.x * ap.y * sign(ab.y)) { within = !within; }
    }
    a = b;
  }
  return clamp(0.5 + select(-1.0, 1.0, within) * sqrt(near), 0.0, 1.0);
}

@fragment
fn laid(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  var shown = 1.0;
  if (u.uSoft > 0.5) {
    let at = (pos.xy - u.uVeil.xy) / u.uVeil.zw;
    shown = 0.0;
    if (all(at >= vec2f(0.0)) && all(at <= vec2f(1.0))) { shown = textureSampleLevel(veil, smoothly, at, 0.0).r; }
  } else if (u.uCount > 0.5) {
    shown = inside(pos.xy);
  }
  if (shown <= 0.0) { discard; }
  return textureSampleLevel(picture, smoothly, u.uFrom.xy + pos.xy * u.uFrom.zw, 0.0) * shown;
}
