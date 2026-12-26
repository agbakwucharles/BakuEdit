// Every pass uses this layout. Colors are premultiplied, in the encoding of the source (gamma space).
struct U {
  p: array<vec4f, 64>,
  // Output size in pixels, pixels per thousandth of the canvas height, pass number
  size: vec4f,
  // Seconds, progress, aspect ratio, free
  t: vec4f,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var t0: texture_2d<f32>;
@group(0) @binding(3) var t1: texture_2d<f32>;
@group(0) @binding(4) var t2: texture_2d<f32>;
@group(0) @binding(5) var t3: texture_3d<f32>;

struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f };

@vertex
fn vs(@builtin(vertex_index) i: u32) -> V {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return V(vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p);
}

const PI = 3.14159265358979;
fn P(i: u32) -> f32 { return u.p[i / 4u][i % 4u]; }
fn A(uv: vec2f) -> vec4f { return textureSampleLevel(t0, smp, uv, 0.0); }
fn B(uv: vec2f) -> vec4f { return textureSampleLevel(t1, smp, uv, 0.0); }
fn inside(uv: vec2f) -> f32 { return select(0.0, 1.0, all(uv >= vec2f(0.0)) && all(uv <= vec2f(1.0))); }
fn mirrored(uv: vec2f) -> vec2f { return 1.0 - abs(1.0 - (uv - 2.0 * floor(uv * 0.5))); }
fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
fn straight(c: vec4f) -> vec3f { return select(vec3f(0.0), c.rgb / max(c.a, 1e-5), c.a > 0.0); }
fn turn(v: vec2f, a: f32) -> vec2f { let c = cos(a); let s = sin(a); return vec2f(c * v.x - s * v.y, s * v.x + c * v.y); }
fn dir(deg: f32) -> vec2f { let a = radians(deg); return vec2f(cos(a), sin(a)); }
// Integer hash: the same on every GPU, unlike the usual sine trick.
fn hash(q: vec3f) -> f32 {
  var x = bitcast<vec3u>(vec3i(floor(q)));
  x = x * 1664525u + 1013904223u;
  x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
  x ^= x >> vec3u(16u);
  x.x += x.y * x.z; x.y += x.z * x.x; x.z += x.x * x.y;
  return f32(x.x >> 8u) / 16777216.0;
}
fn vnoise(q: vec2f, z: f32) -> f32 {
  let i = floor(q); let f = fract(q); let s = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(vec3f(i, z)), hash(vec3f(i + vec2f(1.0, 0.0), z)), s.x),
             mix(hash(vec3f(i + vec2f(0.0, 1.0), z)), hash(vec3f(i + 1.0, z)), s.x), s.y);
}
fn fbm(q: vec2f, z: f32) -> f32 { return vnoise(q, z) * 0.5 + vnoise(q * 2.03, z + 7.0) * 0.3 + vnoise(q * 4.1, z + 13.0) * 0.2; }
fn hue(deg: f32) -> vec3f { return clamp(abs(fract(deg / 360.0 + vec3f(0.0, 2.0, 1.0) / 3.0) * 6.0 - 3.0) - 1.0, vec3f(0.0), vec3f(1.0)); }

fn gauss(uv: vec2f, step_px: vec2f, sigma: f32) -> vec4f {
  if (sigma < 0.05) { return A(uv); }
  let taps = i32(clamp(ceil(sigma * 2.5), 1.0, 28.0));
  let gap = sigma * 2.8 / f32(taps);
  var sum = A(uv); var total = 1.0;
  for (var i = 1; i <= taps; i++) {
    let d = f32(i) * gap; let w = exp(-0.5 * d * d / (sigma * sigma));
    let o = step_px * d / u.size.xy;
    sum += (A(uv + o) + A(uv - o)) * w; total += 2.0 * w;
  }
  return sum / total;
}
// Passes 0 to 3 of a blur: two rounds of horizontal and vertical
fn blur_pass(uv: vec2f, amount: f32, pass_no: f32) -> vec4f {
  let sigma = amount * u.size.z * 0.5 * 0.7071;
  return gauss(uv, select(vec2f(1.0, 0.0), vec2f(0.0, 1.0), pass_no % 2.0 > 0.5), sigma);
}
fn streak(uv: vec2f, span: vec2f, seed: f32) -> vec4f {
  var sum = vec4f(0.0);
  for (var i = 0; i < 24; i++) { sum += A(uv + span * ((f32(i) + 0.5) / 24.0 - 0.5)); }
  return sum / 24.0;
}
