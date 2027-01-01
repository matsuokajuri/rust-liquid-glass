// Small steps on whole pictures: halving, mixing two, blurring, and handing the page over.

struct Told { a: vec4<f32>, b: vec4<f32> }
@group(0) @binding(0) var<uniform> g: Told;
@group(0) @binding(1) var smooth_: sampler;
@group(0) @binding(2) var from_: texture_2d<f32>;
@group(0) @binding(3) var with_: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let a = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(a[i], 0.0, 1.0);
}

// The next mip level, as WebGL's generateMipmap makes it: half the size, rounded down, read in proportion.
// a.xy: how large this one is.
@fragment
fn halved(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return textureSampleLevel(from_, smooth_, at.xy / g.a.xy, 0.0);
}

// Two pictures of the surroundings mixed into the one the glass reads (MIX in engine.ts). a: where the old picture
// lies from the new one, in its own widths and heights, and how much of the new one.
@fragment
fn mixed(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let st = at.xy / vec2<f32>(textureDimensions(with_)) + g.a.xy;
    return mix(textureSampleLevel(from_, smooth_, st, 0.0), textureLoad(with_, vec2<i32>(at.xy), 0), g.a.z);
}

// A part of a picture with room around it. a: where the part begins and its size, b.x: how much room,
// b.y: what is in it: 0 nothing, 1 the edge's own pixels on and on, 2 the picture mirrored.
@fragment
fn padded(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    var p = vec2<i32>(at.xy) - vec2(i32(g.b.x));
    let size = vec2<i32>(g.a.zw);
    if g.b.y < 0.5 {
        if any(p < vec2(0)) || any(p >= size) { return vec4(0.0); }
    } else if g.b.y < 1.5 {
        p = clamp(p, vec2(0), size - 1);
    } else {
        let two = 2 * size;
        p = ((p % two) + two) % two;
        p = select(p, two - 1 - p, p >= size);
    }
    return textureLoad(from_, p + vec2<i32>(g.a.xy), 0);
}

// Smaller, up to half the size. a.xy: how many of its pixels one of these is, a.zw: where the first of these begins in it.
@fragment
fn lessened(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return textureSampleLevel(from_, smooth_, (at.xy * g.a.xy + g.a.zw) / vec2<f32>(textureDimensions(from_)), 0.0);
}

// A Gaussian one way. a.xy: that way, a.z: its deviation.
@fragment
fn softened(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(at.xy);
    let way = vec2<i32>(g.a.xy);
    let size = vec2<i32>(textureDimensions(from_));
    let most = i32(ceil(3.0 * g.a.z));
    var sum = vec4(0.0);
    var total = 0.0;
    for (var i = -most; i <= most; i++) {
        let w = exp(-0.5 * f32(i * i) / (g.a.z * g.a.z));
        let q = p + i * way;
        total += w;
        if all(q >= vec2(0)) && all(q < size) { sum += w * textureLoad(from_, q, 0); }
    }
    return sum / total;
}

// As it is. a.x: 1 where what it is drawn into encodes its colours by itself (an sRGB format).
@fragment
fn handed(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(from_, vec2<i32>(at.xy), 0);
    if g.a.x < 0.5 { return c; }
    return vec4(select(pow((c.rgb + 0.055) / 1.055, vec3(2.4)), c.rgb / 12.92, c.rgb <= vec3(0.04045)), c.a);
}
