// t0: outgoing picture, t1: incoming picture, both as large as the canvas. u.t.y runs from 0 to 1.
fn G() -> f32 { return u.t.y; }
fn over(d: vec4f, s: vec4f) -> vec4f { return s + d * (1.0 - s.a); }
@fragment fn tr_dissolve(v: V) -> @location(0) vec4f { return mix(A(v.uv), B(v.uv), G()); }
@fragment fn tr_through_color(v: V) -> @location(0) vec4f {
  let c = select(B(v.uv), A(v.uv), G() < 0.5); let k = 1.0 - abs(G() * 2.0 - 1.0); return mix(c, vec4f(vec3f(P(0u)), 1.0), smoothstep(0.0, 1.0, k));
}
@fragment fn tr_slide(v: V) -> @location(0) vec4f { let uv = v.uv + dir(P(0u)) * (1.0 - G()); return over(A(v.uv), B(uv) * inside(uv)); }
@fragment fn tr_push(v: V) -> @location(0) vec4f {
  let d = dir(P(0u)); let a = v.uv - d * G(); let b = v.uv + d * (1.0 - G()); return over(A(a) * inside(a), B(b) * inside(b));
}
fn edge(s: f32, soft: f32) -> f32 { let w = max(soft, 0.001); return smoothstep(0.0, w, G() * (1.0 + w) - s); }
@fragment fn tr_wipe(v: V) -> @location(0) vec4f { let d = dir(P(0u)); let s = dot(v.uv - 0.5, d) / (abs(d.x) + abs(d.y)) + 0.5; return mix(A(v.uv), B(v.uv), edge(s, P(1u))); }
@fragment fn tr_radial(v: V) -> @location(0) vec4f {
  let q = (v.uv - 0.5) * vec2f(u.t.z, 1.0); let a = fract((atan2(q.x, -q.y) - radians(P(0u))) / (2.0 * PI) + 1.0); return mix(A(v.uv), B(v.uv), edge(a, P(1u)));
}
@fragment fn tr_circle(v: V) -> @location(0) vec4f {
  let asp = vec2f(u.t.z, 1.0); let c = vec2f(P(1u), P(2u)); let far = length(max(c, 1.0 - c) * asp); return mix(A(v.uv), B(v.uv), edge(length((v.uv - c) * asp) / far, P(0u)));
}
@fragment fn tr_zoom(v: V) -> @location(0) vec4f {
  let k = P(0u); let g = G(); let sa = 1.0 + k * g * g; let sb = 1.0 / (1.0 + k) + (1.0 - 1.0 / (1.0 + k)) * (1.0 - (1.0 - g) * (1.0 - g));
  let a = (v.uv - 0.5) / sa + 0.5; let b = (v.uv - 0.5) / sb + 0.5; return mix(A(a) * inside(a), B(b) * inside(b), smoothstep(0.3, 0.7, g));
}
@fragment fn tr_spin(v: V) -> @location(0) vec4f {
  let asp = vec2f(u.t.z, 1.0); let g = G(); let e = g * g * (3.0 - 2.0 * g); let speed = 4.0 * g * (1.0 - g) * P(1u) * 0.35; var c = vec4f(0.0);
  for (var i = 0; i < 16; i++) {
    let j = (f32(i) / 15.0 - 0.5) * speed; let zoom = 1.0 - 0.35 * sin(g * PI);
    let qa = turn((v.uv - 0.5) * asp * zoom, -(e + j) * P(0u) * 2.0 * PI) / asp + 0.5; let qb = turn((v.uv - 0.5) * asp * zoom, (1.0 - e - j) * P(0u) * 2.0 * PI) / asp + 0.5;
    c += mix(A(mirrored(qa)), B(mirrored(qb)), smoothstep(0.42, 0.58, g));
  }
  return c / 16.0;
}
fn soft(uv: vec2f, r: vec2f, second: bool) -> vec4f {
  var c = vec4f(0.0); var w = 0.0;
  for (var i = 0; i < 48; i++) {
    let d = sqrt((f32(i) + 0.5) / 48.0); let a = f32(i) * 2.39996; let o = vec2f(cos(a), sin(a)) * d * r; let k = exp(-2.0 * d * d);
    c += select(A(mirrored(uv + o)), B(mirrored(uv + o)), second) * k; w += k;
  }
  return c / w;
}
@fragment fn tr_blur(v: V) -> @location(0) vec4f {
  let r = sin(G() * PI) * P(0u) * u.size.z * 1.5 / u.size.xy; return mix(soft(v.uv, r, false), soft(v.uv, r, true), smoothstep(0.25, 0.75, G()));
}
@fragment fn tr_pixel(v: V) -> @location(0) vec4f {
  let s = max(P(0u) * u.size.z, 1.0); return mix(A(v.uv), B(v.uv), step(hash(vec3f(floor(v.uv * u.size.xy / s), 4.0)), G() * 1.0001 - 0.00005));
}
@fragment fn tr_glitch(v: V) -> @location(0) vec4f {
  let g = G(); let k = floor(g * 14.0); let e = sin(g * PI) * P(0u); let band = floor(v.uv.y * 22.0); let r = hash(vec3f(band, k, 9.0));
  let o = (hash(vec3f(band, k, 3.0)) - 0.5) * 0.5 * e * step(0.45, r); let s = 0.03 * e; let second = hash(vec3f(floor(v.uv.x * 6.0), band, k)) < smoothstep(0.2, 0.8, g);
  let q = vec2f(v.uv.x + o, v.uv.y); var c: array<vec4f, 3>;
  for (var i = 0; i < 3; i++) { let w = mirrored(q + vec2f(s * f32(i - 1), 0.0)); c[i] = select(A(w), B(w), second); }
  return vec4f(c[0].r, c[1].g, c[2].b, max(c[0].a, max(c[1].a, c[2].a)));
}
@fragment fn tr_rgb(v: V) -> @location(0) vec4f {
  let g = G(); let d = dir(P(1u)) * P(0u) * sin(g * PI); let m = smoothstep(0.3, 0.7, g); var c: array<vec4f, 3>;
  for (var i = 0; i < 3; i++) { let q = mirrored(v.uv + d * f32(i - 1)); c[i] = mix(A(q), B(q), m); }
  return vec4f(c[0].r, c[1].g, c[2].b, max(c[0].a, max(c[1].a, c[2].a)));
}
@fragment fn tr_leak(v: V) -> @location(0) vec4f {
  let g = G(); let c = mix(A(v.uv), B(v.uv), smoothstep(0.35, 0.65, g)); let q = v.uv * vec2f(u.t.z, 1.0); let n = fbm(q * 1.3 + vec2f(g * 1.5, 0.0), 2.0);
  let x = v.uv.x + (n - 0.5) * 0.8 - (g * 2.2 - 0.6); let e = exp(-x * x * 5.0) * sin(g * PI) * P(0u); let l = clamp(hue(P(1u)) * e * 1.4 + vec3f(e * e * 0.9), vec3f(0.0), vec3f(1.0));
  let a = max(c.a, max(l.r, max(l.g, l.b))); return vec4f(1.0 - (1.0 - c.rgb) * (1.0 - l), a);
}
@fragment fn tr_burn(v: V) -> @location(0) vec4f {
  let g = G(); let n = fbm(v.uv * vec2f(u.t.z, 1.0) * P(0u), 6.0) * 0.75 + length(v.uv - 0.5) * 0.35; let d = n - g * 1.35 + 0.12; let c = mix(B(v.uv), A(v.uv), smoothstep(-0.01, 0.01, d));
  let fire = exp(-abs(d) * 22.0) * smoothstep(0.0, 0.08, g) * smoothstep(1.0, 0.92, g); let k = clamp(vec3f(1.6, 0.75, 0.2) * fire, vec3f(0.0), vec3f(1.0));
  let dark = 1.0 - 0.75 * exp(-max(d, 0.0) * 14.0) * step(0.0, d) * smoothstep(0.0, 0.08, g); return vec4f(1.0 - (1.0 - c.rgb * dark) * (1.0 - k), max(c.a, k.r));
}
@fragment fn tr_flip(v: V) -> @location(0) vec4f {
  let g = G(); let second = g >= 0.5; let a = select(g, g - 1.0, second) * PI; var q = v.uv - 0.5; if (P(0u) > 0.5) { q = q.yx; }
  let x = q.x / max(cos(a), 1e-3); let k = P(1u) * sin(a); let z = 1.0 / (1.0 - k * x); var w = vec2f(x * z, q.y * z * (1.0 + abs(k) * 0.15)); let ok = z > 0.0;
  if (P(0u) > 0.5) { w = w.yx; } let uv = w + 0.5; return select(A(uv), B(uv), second) * inside(uv) * select(0.0, 1.0, ok);
}
@fragment fn tr_whip(v: V) -> @location(0) vec4f {
  let g = G(); let e = select(1.0 - pow(-2.0 * g + 2.0, 4.0) * 0.5, 8.0 * g * g * g * g, g < 0.5); let speed = pow(sin(g * PI), 2.0) * P(1u) * 0.7; let d = dir(P(0u)); var c = vec4f(0.0);
  for (var i = 0; i < 24; i++) { let s = e * 2.0 + (f32(i) / 23.0 - 0.5) * speed; let q = v.uv - d * s; c += select(A(mirrored(q)), B(mirrored(q)), s > 1.0 || g >= 0.5); }
  return c / 24.0;
}
@fragment fn tr_blinds(v: V) -> @location(0) vec4f {
  let d = dir(P(1u)); let s = dot((v.uv - 0.5) * vec2f(u.t.z, 1.0), d) * P(0u) / 1.3 + 100.0; let i = (floor(s) - 100.0) / P(0u) + 0.5; let k = clamp(G() * 1.6 - clamp(i, 0.0, 1.0) * 0.6, 0.0, 1.0);
  let w = 0.02; return mix(A(v.uv), B(v.uv), smoothstep(-w, w, k * (1.0 + 2.0 * w) - w - fract(s)));
}
@fragment fn tr_dirblur(v: V) -> @location(0) vec4f {
  let g = G(); let span = dir(P(1u)) * P(0u) * sin(g * PI); let m = smoothstep(0.3, 0.7, g); var c = vec4f(0.0);
  for (var i = 0; i < 24; i++) { let q = mirrored(v.uv + span * ((f32(i) + 0.5) / 24.0 - 0.5)); c += mix(A(q), B(q), m); }
  return c / 24.0;
}
