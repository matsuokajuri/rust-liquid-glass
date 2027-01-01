// The glass of the slider, the switch and the checkbox: FRAGMENT of controls/glass/runtime.ts, put from
// GLSL into WGSL statement for statement.
// https://github.com/bilalgursen/liquid-glass, MIT, Copyright (c) 2026 Bilal Abdullah Gürşen.
//
// The numbers and the shape of the sums are the original's. What differs: the picture is not upside down
// (y = 0 is the top row of every texture), and the glass may be drawn straight onto the page (uAt, uGrow)
// instead of onto a canvas that the page then shows.

struct Lens {
    uFrostCenter: vec3<f32>, uFrost: f32,
    uFrostEdge: vec3<f32>, uInner: f32,
    uSurface: vec3<f32>, uTopRefl: f32,
    uLight: vec4<f32>, uPage: vec4<f32>,
    // As in lens.wgsl: how much larger it is drawn each way, its opacity, the height to turn it over in.
    uGrow: vec4<f32>,
    uSize: vec2<f32>, uCenter: vec2<f32>,
    uStretch: vec2<f32>, uHalf: vec2<f32>,
    uShift: vec2<f32>, uLightDir: vec2<f32>,
    uAt: vec2<f32>, uUnit: f32, uDevicePx: f32,
    uRadius: f32, uBevel: f32, uRefract: f32, uMag: f32,
    uDisp: f32, uBlurC: f32, uBlurE: f32, uBlurShift: f32,
    uLightMix: f32, uRim: f32, uCaustic: f32, uLensOn: f32,
    uShSoft: f32, uShOff: f32, uShOp: f32, uFgHide: f32,
}

@group(0) @binding(0) var<uniform> g: Lens;
@group(0) @binding(1) var smooth_: sampler;
@group(0) @binding(2) var uBack: texture_2d<f32>;
@group(0) @binding(3) var uFront: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let a = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(a[i], 0.0, 1.0);
}

// smoothstep() of GLSL, also with its ends the wrong way round, which WGSL leaves undefined.
fn ease(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
fn box(q: vec2<f32>) -> f32 { return (length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0)) - g.uRadius; }
fn corner(at: vec2<f32>) -> vec2<f32> { return (abs(at) - g.uHalf) + vec2(g.uRadius); }
fn rise(d: f32) -> f32 {
    return sqrt(1.0 - pow(1.0 - pow(clamp(-d / g.uBevel, 0.0, 1.0), 0.7142857142857143), 2.0));
}
fn dim(k: f32) -> f32 { return pow(clamp(k, 0.0, 1.0), 0.45454545454545453); }
fn look(at: vec2<f32>, lod: f32) -> vec3<f32> {
    let uv = clamp(vec2(at.x / g.uSize.x, at.y / g.uSize.y), vec2(0.0005), vec2(0.9995));
    let c = textureSampleLevel(uBack, smooth_, g.uPage.xy + uv * g.uPage.zw, lod);
    return c.rgb + (1.0 - c.a) * g.uSurface;
}

@fragment
fn fs(@builtin(position) place: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2(place.x, select(place.y, g.uGrow.w - place.y, g.uGrow.w > 0.0));
    return drawn((at - g.uAt) / g.uGrow.xy) * g.uGrow.z;
}

fn drawn(px: vec2<f32>) -> vec4<f32> {
    let p = px / g.uUnit;
    let base = textureSampleLevel(uBack, smooth_, g.uPage.xy + px / g.uSize * g.uPage.zw, 0.0);

    // The lens: this pixel from its centre, and how far outside its edge (negative inside)
    let local = (p - g.uCenter) / g.uStretch;
    let dist = box(corner(local));
    // (At the canvas's own edge the pixel beside this one is not drawn, and some software renderers make up what it
    // would be: no edge is 8 px soft.)
    let wide = min(fwidth(dist), 8.0 * g.uDevicePx);

    // Surface normal from the bevel height field (0 at the rim, 1 across the flat middle)
    let h = rise(dist);
    let normal = normalize(vec3(-((vec2(rise(box(corner(local + vec2(1.25, 0.0)))) - h, rise(box(corner(local + vec2(0.0, 1.25)))) - h) / 1.25) * 42.0), 1.0));
    let depth = clamp(1.0 - h, 0.0, 1.0);
    let edge = ease(g.uBevel * 0.35, 0.0, -dist);
    // On the diagonal of a box's flat middle a step to either side leaves the distance as it was:
    // the slope is ( 0, 0 ), and normalize() of that is not a number.
    let slope = vec2(box(corner(local + vec2(1.25, 0.0))) - dist, box(corner(local + vec2(0.0, 1.25))) - dist);
    var dir = vec2(0.0);
    if dot(slope, slope) > 0.0 { dir = normalize(slope); }

    // Refraction with chromatic dispersion; the layers are read where nothing was drawn as the
    // surface the control sits on
    let refr = -((dir * g.uRefract) * pow(edge, 1.6));
    let origin = g.uCenter + g.uShift;
    let magnified = local * (1.0 / ((g.uMag * h) + 1.0));
    let disp = g.uDisp * 0.35;
    let lod = max(mix(g.uBlurC, g.uBlurE, pow(edge, 1.3)) + g.uBlurShift, 0.0);
    var glass = vec3(
        look(((origin + magnified) + (refr * (disp + 1.0))) * g.uUnit, lod).r,
        look(((origin + magnified) + refr) * g.uUnit, lod).g,
        look(((origin + magnified) + (refr * (1.0 - disp))) * g.uUnit, lod).b);

    // Top reflection
    let nx = local.x / g.uHalf.x;
    glass *= pow(clamp(vec3(1.0) - (vec3(1.0, 1.0, 0.72) * ((((ease(0.75, -0.05, local.y / g.uHalf.y) * ((nx * -0.12) + 1.0)) * g.uTopRefl) * 0.6) + 0.02)), vec3(0.0), vec3(1.0)), vec3(0.45454545454545453));

    // Frosted resting state
    glass = mix(glass, mix(g.uFrostCenter, g.uFrostEdge, pow(depth, 1.6)), g.uFrost);

    // Inner shading
    let up = clamp(-dir.y, 0.0, 1.0);
    let left = clamp(-dir.x, 0.0, 1.0);
    let right = clamp(dir.x, 0.0, 1.0);
    let down = clamp(dir.y, 0.0, 1.0);
    glass *= dim(1.0 - (((ease(g.uBevel * -0.19, g.uBevel * -0.024, dist) * (((up + (left * 0.6)) + (right * 0.3)) + (down * 0.15))) * g.uInner) * 2.2));
    glass *= dim(1.0 - (((ease(g.uBevel * -0.73, g.uBevel * -0.13, dist) * left) * g.uInner) * 2.0));
    glass *= dim(1.0 - (((exp(-pow(abs((dist + (g.uBevel * 0.45)) / (g.uBevel * 0.26)), 2.0)) * ((((right * 0.9) + (up * 0.5)) + (left * 0.4)) + (down * 0.3))) * g.uInner) * 1.5));

    // Rim light + fresnel. With a pointer on the page the rim faces the cursor instead: a bright
    // lit side and a faint cool bounce on the far side, so the highlight drifts a little as the
    // cursor moves. Only lean the fixed studio lighting toward the cursor (0.4): a full swing
    // reads as fake.
    let lightCos = dot(dir, g.uLightDir);
    let facing = clamp(lightCos, 0.0, 1.0);
    var rimCol = mix(vec3(1.0, 1.0, 1.0), mix(vec3(0.82, 0.9, 1.08), vec3(1.2, 0.95, 0.78), ease(0.1, -0.5, nx)), down * 0.6);
    let away = clamp(-lightCos, 0.0, 1.0);
    let lean = g.uLightMix * 0.4;
    rimCol = mix(rimCol, vec3(0.12, 0.6, 1.2), mix(left, away, lean) * 0.85);
    let rimW = max(g.uDevicePx * 1.1, 1.0);
    glass += rimCol * (((ease(rimW * 1.6, 0.0, abs(dist + (rimW * 1.8))) * mix((((pow(right, 2.0) * exp(-pow(abs(local.y / 30.0), 2.0))) * 0.9) + (pow(down, 2.0) * 0.2)) + (pow(left, 2.0) * 0.55), (pow(facing, 2.0) * 0.9) + (pow(away, 2.0) * 0.55), lean)) * g.uRim) + ((pow(clamp(1.0 - normal.z, 0.0, 1.0), 6.0) * mix(right, facing, lean)) * 0.02));

    // Caustic
    glass += vec3(1.0, 0.92, 0.86) * ((ease(0.72, 0.98, depth) * down) * g.uCaustic);

    // Pointer light (LIGHT in engine.ts): white laid over the glass, strongest under the
    // pointer and falling off evenly to nothing at its radius.
    glass = mix(glass, vec3(1.0), g.uLight.w * max(1.0 - (length((p - g.uCenter) - g.uLight.xy) / max(g.uLight.z, 0.001)), 0.0));

    // The edge of the lens, one pixel soft
    let aa = max(wide, 0.0001);
    let mask = ease(aa, -aa, dist) * g.uLensOn;

    // Foreground layer on top (optionally hidden inside the clear lens)
    let fg = textureSampleLevel(uFront, smooth_, px / g.uSize, 0.0) * (1.0 - ((mask * (1.0 - g.uFrost)) * g.uFgHide));

    // Glass drop shadow (tight + ambient), kept close to the glass and faded at the canvas border
    let near = box(corner(local - vec2(0.0, g.uShOff)));
    let far = box(corner(local - vec2(0.0, g.uShOff * 1.6)));
    let keep = dim(1.0 - ((clamp(((((1.0 - ease(-6.0, g.uShSoft, near)) * g.uShOp) + ((1.0 - ease(-10.0, g.uShSoft * 1.5, far)) * g.uShOp)) * ((ease(-0.1, 0.9, local.y / g.uHalf.y) * 0.92) + 0.08)) * ease(-4.0, 14.0, dist), 0.0, 0.85) * ease(0.0, 14.0, min(min(px.x, px.y), min(g.uSize.x - px.x, g.uSize.y - px.y)))) * g.uLensOn));

    // Outside the lens the backdrop under its shadow, inside it the glass, and the foreground over both
    let lens = vec4(clamp(glass, vec3(0.0), vec3(1.0)), 1.0);
    let col = fg + (mix(vec4(base.rgb * keep, base.w + ((1.0 - base.w) * (1.0 - keep))), lens, mask) * (1.0 - fg.w));
    return max(col, vec4(0.0));
}
