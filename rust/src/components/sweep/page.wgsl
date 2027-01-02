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

// How much of a px is inside the polygon (even-odd), as a browser that has the GPU draw its paths sees it: it looks at four places
// of the px, the ones Direct3D and Vulkan name (here in 1/16 px from its middle). What is gone over twice, there and back, as the
// way from an outline to its hole, undoes itself.
fn inside(p: vec2f) -> f32 {
  let n = u32(u.uCount);
  var places = array<vec2f, 4>(vec2f(-2.0, -6.0), vec2f(6.0, -2.0), vec2f(-6.0, 2.0), vec2f(2.0, 6.0));
  var odd = vec4<bool>();
  var a = corner(n - 1u) - p;
  for (var i = 0u; i < n; i++) {
    let b = corner(i) - p;
    if (min(a.y, b.y) < 0.5 && max(a.y, b.y) > -0.5) {
      // (From its upper end, whichever way it goes: there and back are the same line to the last digit.)
      let from_a = a.y <= b.y;
      let top = select(b, a, from_a);
      let low = select(a, b, from_a);
      let slope = (low.x - top.x) / (low.y - top.y);
      for (var k = 0u; k < 4u; k++) {
        let at = places[k] / 16.0;
        if (top.y <= at.y && low.y > at.y && top.x + (at.y - top.y) * slope > at.x) { odd = odd != (vec4u(0u, 1u, 2u, 3u) == vec4u(k)); }
      }
    }
    a = b;
  }
  return dot(vec4f(odd), vec4f(0.25));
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
