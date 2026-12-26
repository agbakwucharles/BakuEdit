// First pass of a layer: chroma key, subject mask and color grading.
// p0: key color, similarity. p1: smoothness, spill, use key, use mask. p2..p7: grade. p8: LUT amount, size, use curves, mask grow
@fragment fn fs_base(v: V) -> @location(0) vec4f {
  var src = A(v.uv);
  if (u.p[7].w != 0.0) {
    let px = 1.0 / u.size.xy * max(u.size.z, 0.5);
    let soft = (A(v.uv + vec2f(px.x, 0.0)) + A(v.uv - vec2f(px.x, 0.0)) + A(v.uv + vec2f(0.0, px.y)) + A(v.uv - vec2f(0.0, px.y))) * 0.25;
    src = clamp(src + (src - soft) * select(u.p[7].w, u.p[7].w * 2.5, u.p[7].w > 0.0), vec4f(0.0), vec4f(1.0));
    src = vec4f(min(src.rgb, vec3f(src.a)), src.a);
  }
  var c = straight(src); var a = src.a;
  if (u.p[1].z > 0.5) {
    let k = u.p[0].rgb;
    let kc = vec2f(k.b - luma(k), k.r - luma(k)); let cc = vec2f(c.b - luma(c), c.r - luma(c));
    let d = distance(kc, cc);
    let m = smoothstep(u.p[0].w, u.p[0].w + max(u.p[1].x, 0.001), d);
    a *= m;
    // Spill: limit the key's strongest channel to the average of the others
    if (k.g >= k.r && k.g >= k.b) { c.g = mix(c.g, min(c.g, (c.r + c.b) * 0.5), u.p[1].y); }
    else if (k.b >= k.r) { c.b = mix(c.b, min(c.b, (c.r + c.g) * 0.5), u.p[1].y); }
    else { c.r = mix(c.r, min(c.r, (c.g + c.b) * 0.5), u.p[1].y); }
  }
  if (u.p[1].w > 0.5) {
    let m = textureSampleLevel(t2, smp, v.uv, 0.0).r;
    let f = max(u.p[8].w, 0.02);
    a *= smoothstep(0.5 - u.p[9].x * 0.5 - f, 0.5 - u.p[9].x * 0.5 + f, m);
  }
  if (u.p[9].y > 0.5) { c = grade(c, v.uv); }
  return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)) * a, a);
}

// p2: brightness contrast exposure saturation. p3: vibrance temperature tint highlights
// p4: shadows gamma fade sepia. p5: red green blue vignette. p6: hue
fn grade(c0: vec3f, uv: vec2f) -> vec3f {
  var c = c0 * exp2(u.p[2].z * 2.0);
  c *= vec3f(1.0 + u.p[3].y * 0.3 + u.p[3].z * 0.1, 1.0 - u.p[3].z * 0.2, 1.0 - u.p[3].y * 0.3 + u.p[3].z * 0.1);
  c *= 1.0 + u.p[5].rgb * 0.5;
  c += u.p[2].x * 0.35;
  let l0 = clamp(luma(c), 0.0, 1.0);
  c += u.p[4].x * 0.45 * (1.0 - smoothstep(0.0, 0.55, l0)) * (0.25 + l0);
  c += u.p[3].w * 0.4 * smoothstep(0.45, 1.0, l0);
  let k = u.p[2].y;
  c = (c - 0.5) * select(1.0 + k * 0.85, 1.0 + k * 1.2, k > 0.0) + 0.5;
  c = pow(max(c, vec3f(0.0)), vec3f(exp2(-u.p[4].y)));
  if (u.p[6].x != 0.0) {
    let a = radians(u.p[6].x * 180.0); let y = luma(c); let d = c - y; let ax = vec3f(0.57735);
    c = y + d * cos(a) + cross(ax, d) * sin(a) + ax * dot(ax, d) * (1.0 - cos(a));
  }
  var y = luma(c);
  c = mix(vec3f(y), c, 1.0 + u.p[2].w);
  let sat = max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b));
  c = mix(vec3f(y), c, 1.0 + u.p[3].x * (1.0 - clamp(sat, 0.0, 1.0)));
  if (u.p[4].w > 0.0) { y = luma(c); c = mix(c, vec3f(y * 1.08 + 0.05, y * 0.92 + 0.02, y * 0.7), u.p[4].w); }
  c = clamp(c, vec3f(0.0), vec3f(1.0));
  c = mix(c, c * 0.8 + 0.12, u.p[4].z);
  if (u.p[8].z > 0.5) {
    let n = 1023.0; let q = c * n / 1024.0 + 0.5 / 1024.0;
    c = vec3f(textureSampleLevel(t1, smp, vec2f(q.r, 0.5), 0.0).r, textureSampleLevel(t1, smp, vec2f(q.g, 0.5), 0.0).g, textureSampleLevel(t1, smp, vec2f(q.b, 0.5), 0.0).b);
  }
  if (u.p[8].x > 0.0) {
    let n = u.p[8].y;
    c = mix(c, textureSampleLevel(t3, smp, c * (n - 1.0) / n + 0.5 / n, 0.0).rgb, u.p[8].x);
  }
  if (u.p[5].w != 0.0) {
    let d = length((uv - 0.5) * vec2f(1.0, 1.0)) * 1.414;
    c *= 1.0 - u.p[5].w * smoothstep(0.35, 1.05, d);
  }
  return c;
}

// p[i*3]: center and size, p[i*3+1]: rotation feather kind invert, p[i*3+2]: point count, first point. Points from p[12]
@fragment fn fs_mask(v: V) -> @location(0) vec4f {
  var cover = 0.0; var any_add = false; var cut = 1.0;
  let q = vec2f(v.uv.x * u.t.z, v.uv.y);
  for (var i = 0u; i < u32(u.t.w); i++) {
    let r = u.p[i * 3u]; let o = u.p[i * 3u + 1u]; let n = u.p[i * 3u + 2u];
    let l = turn(q - vec2f(r.x * u.t.z, r.y), -radians(o.x));
    let h = max(vec2f(r.z * u.t.z, r.w) * 0.5, vec2f(1e-4));
    var d = 0.0;
    if (o.z < 0.5) { let e = abs(l) - h; d = length(max(e, vec2f(0.0))) + min(max(e.x, e.y), 0.0); }
    else if (o.z < 1.5) { let e = length(l / h); d = (e - 1.0) * e / max(length(l / (h * h)), 1e-4); }
    else {
      let c = u32(n.x); let first = u32(n.y); var s = 1.0; d = 1e9;
      for (var j = 0u; j < c; j++) {
        let a = pt(first + j) * vec2f(u.t.z, 1.0); let b = pt(first + (j + c - 1u) % c) * vec2f(u.t.z, 1.0);
        let e = b - a; let w = q - a; let f = w - e * clamp(dot(w, e) / max(dot(e, e), 1e-9), 0.0, 1.0);
        d = min(d, dot(f, f));
        let k = vec3<bool>((q.y >= a.y), (q.y < b.y), (e.x * w.y > e.y * w.x));
        if (all(k) || !any(k)) { s = -s; }
      }
      d = s * sqrt(d);
    }
    let f = max(o.y * 0.5, 0.75 / u.size.y);
    let m = 1.0 - smoothstep(-f, f, d);
    if (o.w > 0.5) { cut *= 1.0 - m; } else { cover = max(cover, m); any_add = true; }
  }
  return A(v.uv) * select(1.0, cover, any_add) * cut;
}
fn pt(i: u32) -> vec2f { let q = u.p[12u + i / 2u]; return select(q.zw, q.xy, i % 2u == 0u); }

// Places a layer on the canvas. t0: canvas, t1: layer.
// p0..p2: canvas pixel to layer position. p3: opacity, blend, wipe, iris. p4: crop. p5: wipe angle, layer pixels per canvas pixel
@fragment fn fs_place(v: V) -> @location(0) vec4f {
  let dst = A(v.uv);
  let q = vec3f(v.pos.xy, 1.0);
  let w = dot(u.p[2].xyz, q);
  if (w <= 1e-6) { return dst; }
  let uv = vec2f(dot(u.p[0].xyz, q), dot(u.p[1].xyz, q)) / w;
  let g = fwidth_uv(q, w, uv);
  if (any(uv < u.p[4].xy - g) || any(uv > u.p[4].zw + g)) { return dst; }
  var src = vec4f(0.0);
  let n = i32(clamp(ceil(max(g.x * u.p[5].z, g.y * u.p[5].w) - 0.25), 1.0, 6.0));
  for (var i = 0; i < n; i++) { for (var j = 0; j < n; j++) {
    src += B(uv + g * ((vec2f(f32(i), f32(j)) + 0.5) / f32(n) - 0.5));
  } }
  src /= f32(n * n);
  let lo = clamp((uv - u.p[4].xy) / g + 0.5, vec2f(0.0), vec2f(1.0)); let hi = clamp((u.p[4].zw - uv) / g + 0.5, vec2f(0.0), vec2f(1.0));
  src *= lo.x * lo.y * hi.x * hi.y * u.p[3].x;
  if (u.p[3].z < 1.0) {
    let d = dir(u.p[5].x); let reach = abs(d.x) + abs(d.y);
    let s = (dot(uv - 0.5, d) / reach + 0.5) * 0.96 + 0.02;
    src *= smoothstep(-0.02, 0.02, u.p[3].z - s);
  }
  if (u.p[3].w < 1.0) {
    let a = u.p[5].z / max(u.p[5].w, 1.0); let d = length((uv - 0.5) * vec2f(a, 1.0)) / length(vec2f(a, 1.0) * 0.5);
    src *= smoothstep(-0.015, 0.015, u.p[3].w * 1.03 - d - 0.015);
  }
  return blend(dst, src, i32(u.p[3].y));
}
fn fwidth_uv(q: vec3f, w: f32, uv: vec2f) -> vec2f {
  let dx = (u.p[0].x - uv.x * u.p[2].x) / w; let dy = (u.p[0].y - uv.x * u.p[2].y) / w;
  let ex = (u.p[1].x - uv.y * u.p[2].x) / w; let ey = (u.p[1].y - uv.y * u.p[2].y) / w;
  return max(vec2f(length(vec2f(dx, dy)), length(vec2f(ex, ey))), vec2f(1e-7));
}
fn blend(d: vec4f, s: vec4f, mode: i32) -> vec4f {
  if (mode == 0) { return s + d * (1.0 - s.a); }
  let a = straight(d); let b = straight(s); var r = b;
  switch mode {
    case 1: { r = a * b; }
    case 2: { r = a + b - a * b; }
    case 3: { r = select(1.0 - 2.0 * (1.0 - a) * (1.0 - b), 2.0 * a * b, a < vec3f(0.5)); }
    case 4: { r = min(a, b); }
    case 5: { r = max(a, b); }
    case 6: { r = min(a / max(1.0 - b, vec3f(1e-4)), vec3f(1.0)); }
    case 7: { r = 1.0 - min((1.0 - a) / max(b, vec3f(1e-4)), vec3f(1.0)); }
    case 8: { r = select(1.0 - 2.0 * (1.0 - a) * (1.0 - b), 2.0 * a * b, b < vec3f(0.5)); }
    case 9: { r = (1.0 - 2.0 * b) * a * a + 2.0 * b * a; }
    case 10: { r = abs(a - b); }
    case 11: { r = a + b - 2.0 * a * b; }
    case 12: { r = min(a + b, vec3f(1.0)); }
    case 13: { r = max(a - b, vec3f(0.0)); }
    default: {}
  }
  return vec4f(s.rgb * (1.0 - d.a) + d.rgb * (1.0 - s.a) + r * s.a * d.a, s.a + d.a * (1.0 - s.a));
}
@fragment fn fs_copy(v: V) -> @location(0) vec4f { return A(v.uv); }
@fragment fn fs_fill(v: V) -> @location(0) vec4f { return u.p[0]; }
// Mixes the untouched canvas (t0) with an adjusted copy (t1).
@fragment fn fs_adjust(v: V) -> @location(0) vec4f { return mix(A(v.uv), B(v.uv), u.p[0].x); }
