// One entry point per effect. t0: result of the previous pass, t1: what the effect received.
@fragment fn fx_blur(v: V) -> @location(0) vec4f { return blur_pass(v.uv, P(0u), u.size.w); }
@fragment fn fx_motion(v: V) -> @location(0) vec4f {
  let span = dir(P(1u)) * P(0u) * u.size.z / u.size.xy;
  return streak(v.uv, span * select(1.0, 1.0 / 24.0, u.size.w > 0.5), 0.0);
}
@fragment fn fx_zoomblur(v: V) -> @location(0) vec4f {
  let c = vec2f(P(1u), P(2u)); let k = P(0u) * select(1.0, 1.0 / 24.0, u.size.w > 0.5);
  var sum = vec4f(0.0);
  for (var i = 0; i < 24; i++) { sum += A(c + (v.uv - c) * (1.0 - k * (f32(i) + 0.5) / 24.0)); }
  return sum / 24.0;
}
@fragment fn fx_tilt(v: V) -> @location(0) vec4f {
  return blur_pass(v.uv, P(0u) * smoothstep(P(2u) * 0.5, P(2u) * 0.5 + 0.3, abs(v.uv.y - P(1u))), u.size.w);
}
@fragment fn fx_glitch(v: V) -> @location(0) vec4f {
  let k = floor(u.t.x * P(1u)); let band = floor(v.uv.y * P(2u)); let r = hash(vec3f(band, k, 1.0));
  let on = step(1.0 - P(0u) * 0.6, r); let off = (hash(vec3f(band, k, 2.0)) - 0.5) * 0.25 * P(0u) * on;
  let s = P(0u) * 0.018 * (0.4 + on);
  let a = A(mirrored(v.uv + vec2f(off + s, 0.0))); let b = A(mirrored(v.uv + vec2f(off, 0.0))); let c = A(mirrored(v.uv + vec2f(off - s, 0.0)));
  return vec4f(a.r, b.g, c.b, max(a.a, max(b.a, c.a)));
}
@fragment fn fx_vhs(v: V) -> @location(0) vec4f {
  let time = u.t.x; let line = floor(v.uv.y * 240.0); var uv = v.uv;
  let roll = fract(v.uv.y * 0.7 - time * 0.13); let band = smoothstep(0.94, 1.0, roll) * P(2u);
  uv.x += (vnoise(vec2f(line * 0.35, time * 9.0), 3.0) - 0.5) * 0.006 * (0.4 + P(2u)) + (hash(vec3f(line, floor(time * 24.0), 5.0)) - 0.5) * 0.08 * band;
  let m = A(mirrored(uv)); var chroma = vec3f(0.0); let y0 = luma(m.rgb);
  for (var i = 0; i < 9; i++) { let c = A(mirrored(uv - vec2f(f32(i) * 0.0035 * P(0u) - 0.002, 0.0))).rgb; chroma += c - luma(c); }
  var c = y0 + chroma / 9.0 * (1.0 + 0.15 * P(0u));
  c = mix(c, c * vec3f(1.03, 0.99, 1.05) * 0.93 + 0.03 * m.a, P(0u));
  let n = hash(vec3f(floor(v.uv * vec2f(420.0, 240.0)), floor(time * 24.0))) - 0.5;
  c += (n * 0.22 * P(1u) + band * 0.25 * hash(vec3f(floor(v.uv.x * 90.0), line, floor(time * 24.0)))) * m.a;
  return vec4f(clamp(c, vec3f(0.0), vec3f(m.a)), m.a);
}
@fragment fn fx_grain(v: V) -> @location(0) vec4f {
  let c = A(v.uv); let q = v.uv * u.size.xy / (u.size.z * max(P(1u), 0.5)); let f = floor(u.t.x * 24.0);
  let n = (vnoise(q, f) + hash(vec3f(floor(q * 1.7), f + 0.5))) - 1.0; let y = luma(straight(c));
  return vec4f(clamp(c.rgb + n * P(0u) * 0.35 * (1.0 - 0.7 * y) * c.a, vec3f(0.0), vec3f(c.a)), c.a);
}
@fragment fn fx_aberration(v: V) -> @location(0) vec4f {
  let r = (v.uv - 0.5) * 2.0; let d = mix(dir(P(2u)), r * dot(r, r), P(1u)) * P(0u) * u.size.z / u.size.xy;
  let a = A(v.uv + d); let b = A(v.uv); let c = A(v.uv - d);
  return vec4f(a.r, b.g, c.b, max(a.a, max(b.a, c.a)));
}
@fragment fn fx_vignette(v: V) -> @location(0) vec4f {
  let c = A(v.uv); let d = length(v.uv - 0.5) * 1.4142; let m = smoothstep(P(1u), P(1u) + P(2u), d);
  return select(vec4f(mix(c.rgb, vec3f(c.a), -P(0u) * m), c.a), vec4f(c.rgb * (1.0 - P(0u) * m), c.a), P(0u) >= 0.0);
}
@fragment fn fx_bloom(v: V) -> @location(0) vec4f {
  if (u.size.w > 3.5) { let o = B(v.uv); let g = A(v.uv); return clamp(vec4f(1.0 - (1.0 - o.rgb) * (1.0 - clamp(g.rgb * P(0u), vec3f(0.0), vec3f(1.0))), max(o.a, clamp(luma(g.rgb) * P(0u), 0.0, 1.0))), vec4f(0.0), vec4f(1.0)); }
  if (u.size.w < 0.5) { let c = gauss(v.uv, vec2f(1.0, 0.0), P(1u) * u.size.z * 0.35); let y = luma(c.rgb); return c * smoothstep(P(2u) - 0.1, P(2u) + 0.15, y); }
  return blur_pass(v.uv, P(1u), u.size.w);
}
@fragment fn fx_glow(v: V) -> @location(0) vec4f {
  if (u.size.w > 3.5) { let o = B(v.uv); let g = A(v.uv) * P(0u); let a = clamp(o.a + g.a * (1.0 - o.a), 0.0, 1.0); return vec4f(min(1.0 - (1.0 - o.rgb) * (1.0 - clamp(g.rgb, vec3f(0.0), vec3f(1.0))), vec3f(a)), a); }
  return blur_pass(v.uv, P(1u), u.size.w);
}
@fragment fn fx_pixelate(v: V) -> @location(0) vec4f {
  let s = max(P(0u) * u.size.z, 1.0) / u.size.xy; let o = (floor((v.uv - 0.5) / s) + 0.5) * s + 0.5; var c = vec4f(0.0);
  for (var i = 0; i < 4; i++) { for (var j = 0; j < 4; j++) { c += A(o + (vec2f(f32(i), f32(j)) - 1.5) * 0.25 * s); } }
  return c / 16.0;
}
fn cross4(uv: vec2f, px: vec2f) -> vec4f { return A(uv + vec2f(px.x, 0.0)) + A(uv - vec2f(px.x, 0.0)) + A(uv + vec2f(0.0, px.y)) + A(uv - vec2f(0.0, px.y)); }
@fragment fn fx_sharpen(v: V) -> @location(0) vec4f {
  let c = A(v.uv); let s = c.rgb + (c.rgb - cross4(v.uv, P(1u) * u.size.z / u.size.xy).rgb * 0.25) * P(0u) * 1.5;
  return vec4f(clamp(s, vec3f(0.0), vec3f(c.a)), c.a);
}
@fragment fn fx_edges(v: V) -> @location(0) vec4f {
  let px = u.size.z / u.size.xy; var gx = vec3f(0.0); var gy = vec3f(0.0);
  for (var i = -1; i <= 1; i++) { for (var j = -1; j <= 1; j++) {
    let c = A(v.uv + vec2f(f32(i), f32(j)) * px).rgb;
    gx += c * f32(i) * select(1.0, 2.0, j == 0); gy += c * f32(j) * select(1.0, 2.0, i == 0);
  } }
  let c = A(v.uv); let e = sqrt(gx * gx + gy * gy) * P(0u) * 0.35;
  return vec4f(clamp(c.rgb * P(1u) + e * c.a, vec3f(0.0), vec3f(c.a)), c.a);
}
@fragment fn fx_invert(v: V) -> @location(0) vec4f { let c = A(v.uv); return vec4f(mix(c.rgb, c.a - c.rgb, P(0u)), c.a); }
@fragment fn fx_scanlines(v: V) -> @location(0) vec4f {
  let q = v.uv * 2.0 - 1.0; let uv = (q * (1.0 + P(3u) * 0.12 * (q.yx * q.yx) )) * 0.5 + 0.5; let c = A(uv) * inside(uv);
  let l = 0.5 + 0.5 * cos((uv.y * P(1u) + u.t.x * P(2u) * 4.0) * 2.0 * PI);
  let k = clamp(u.size.y / P(1u) * 0.5 - 0.4, 0.0, 1.0);
  return vec4f(c.rgb * (1.0 - P(0u) * mix(0.5, l, k)) * (1.0 + P(0u) * 0.35), c.a);
}
@fragment fn fx_shake(v: V) -> @location(0) vec4f {
  let t = u.t.x * P(1u); let n = vec3f(vnoise(vec2f(t, 1.5), 1.0), vnoise(vec2f(t, 5.5), 2.0), vnoise(vec2f(t, 9.5), 3.0)) - 0.5;
  let asp = vec2f(u.t.z, 1.0); let zoom = 1.0 - P(0u) * 0.002 - radians(P(2u)) * 0.6;
  let q = turn((v.uv - 0.5) * asp * zoom, radians(P(2u)) * n.z * 2.0) / asp + 0.5 + n.xy * P(0u) * 0.002 / asp;
  return A(mirrored(q));
}
@fragment fn fx_leaks(v: V) -> @location(0) vec4f {
  let c = A(v.uv); let t = u.t.x * P(1u); let q = v.uv * vec2f(u.t.z, 1.0);
  let e = pow(fbm(q * 0.9 + vec2f(t * 0.5, -t * 0.2), 3.0), 2.0) * smoothstep(0.75, 0.0, min(v.uv.x + 0.25 * sin(t), 1.0 - v.uv.x + 0.3 * cos(t * 0.7)));
  let l = clamp((hue(P(2u)) * 1.2 + hue(P(2u) + 25.0) * e) * e * 2.2 * P(0u), vec3f(0.0), vec3f(1.0));
  return vec4f(min(1.0 - (1.0 - c.rgb) * (1.0 - l), vec3f(c.a)), c.a);
}
@fragment fn fx_scratches(v: V) -> @location(0) vec4f {
  let c = A(v.uv); let f = floor(u.t.x * 12.0); var add = 0.0;
  for (var i = 0; i < i32(P(1u)); i++) {
    let r = hash(vec3f(f32(i), f, 1.0)); if (r > 0.45) { continue; }
    let x = hash(vec3f(f32(i), floor(u.t.x * 3.0), 2.0)) + (vnoise(vec2f(v.uv.y * 3.0, f), f32(i)) - 0.5) * 0.01;
    let w = (0.4 + hash(vec3f(f32(i), f, 3.0))) * u.size.z / u.size.x * 1.2;
    add += (1.0 - smoothstep(w * 0.5, w * 1.5, abs(v.uv.x - x))) * (r - 0.15) * 2.5 * step(0.3, vnoise(vec2f(v.uv.y * 6.0, f), f32(i) + 50.0));
  }
  let q = v.uv * vec2f(u.t.z, 1.0) * 26.0; let cell = floor(q); let h = hash(vec3f(cell, f));
  let d = length(fract(q) - 0.5 - (vec2f(hash(vec3f(cell, f + 0.3e3)), hash(vec3f(cell, f + 0.7e3))) - 0.5) * 0.6);
  add -= step(1.0 - P(1u) * 0.0012, h) * (1.0 - smoothstep(0.03, 0.12, d)) * 1.2;
  return vec4f(clamp(c.rgb + add * P(0u) * c.a, vec3f(0.0), vec3f(c.a)), c.a);
}
@fragment fn fx_lens(v: V) -> @location(0) vec4f {
  let q = (v.uv - 0.5) * vec2f(u.t.z, 1.0); let r = dot(q, q);
  let uv = q * (1.0 + P(0u) * r * 1.6) / (P(1u) * (1.0 + max(P(0u), 0.0) * 0.4)) / vec2f(u.t.z, 1.0) + 0.5;
  return A(uv) * inside(uv);
}
@fragment fn fx_posterize(v: V) -> @location(0) vec4f { let c = A(v.uv); let n = max(floor(P(0u)), 2.0) - 1.0; return vec4f(floor(straight(c) * n + 0.5) / n * c.a, c.a); }
@fragment fn fx_noise(v: V) -> @location(0) vec4f {
  let c = A(v.uv); let q = floor(v.uv * u.size.xy / max(u.size.z, 1.0)); let f = floor(u.t.x * 30.0);
  let g = hash(vec3f(q, f * 3.0)); let n = mix(vec3f(g), vec3f(g, hash(vec3f(q, f * 3.0 + 1.0)), hash(vec3f(q, f * 3.0 + 2.0))), P(1u));
  return vec4f(mix(c.rgb, n * c.a, P(0u)), c.a);
}
@fragment fn fx_mirror(v: V) -> @location(0) vec4f {
  var uv = v.uv; let p = P(1u);
  switch i32(P(0u) + 0.5) { case 0: { if (uv.x > p) { uv.x = 2.0 * p - uv.x; } } case 1: { if (uv.x < p) { uv.x = 2.0 * p - uv.x; } } case 2: { if (uv.y > p) { uv.y = 2.0 * p - uv.y; } } default: { if (uv.y < p) { uv.y = 2.0 * p - uv.y; } } }
  return A(mirrored(uv));
}
@fragment fn fx_kaleido(v: V) -> @location(0) vec4f {
  let q = (v.uv - 0.5) * vec2f(u.t.z, 1.0) / P(3u); let n = max(floor(P(0u)), 2.0); let w = 2.0 * PI / n; let spin = radians(P(1u) + P(2u) * u.t.x);
  var a = atan2(q.y, q.x) + spin; a = abs(a - w * floor(a / w) - w * 0.5);
  return A(mirrored(dir(degrees(a - spin * 0.5)) * length(q) / vec2f(u.t.z, 1.0) + 0.5));
}
@fragment fn fx_ripple(v: V) -> @location(0) vec4f {
  let q = (v.uv - 0.5) * vec2f(u.t.z, 1.0); let r = length(q);
  let o = q / max(r, 1e-4) * sin(r * P(1u) * 2.0 * PI - u.t.x * P(2u) * 2.0 * PI) * P(0u) * 0.001;
  return A(mirrored(v.uv + o / vec2f(u.t.z, 1.0)));
}
@fragment fn fx_halftone(v: V) -> @location(0) vec4f {
  let s = max(P(0u) * u.size.z, 2.0); let a = radians(P(1u)); let q = turn(v.uv * u.size.xy, a) / s; let c = A(turn((floor(q) + 0.5) * s, -a) / u.size.xy);
  let r = sqrt(1.0 - luma(straight(c))) * 0.72; let ink = 1.0 - smoothstep(r - 0.8 / s, r + 0.8 / s, length(fract(q) - 0.5)); let here = A(v.uv);
  return vec4f(mix(vec3f(0.97), straight(c) * P(2u), ink) * here.a, here.a);
}
@fragment fn fx_duotone(v: V) -> @location(0) vec4f {
  let c = A(v.uv); let y = luma(straight(c)); let d = mix(hue(P(0u)) * 0.28, mix(hue(P(1u)), vec3f(1.0), 0.45), y);
  return vec4f(mix(c.rgb, d * c.a, P(2u)), c.a);
}
