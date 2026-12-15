// Slot machine: the target is cut into reels that spin downward with motion blur and stop one after another.
// Use "On click" (plays once, then lands exactly where it started); "Always" loops every 3 s with a rest at the end.
// Works on a Button, Card, Canvas or the Window (the reels are cut inside the target's box).
// @param 0 Reels 1 12 5
// @param 1 Spins 1 8 3
// @param 2 Stagger 0.05 0.6 0.35
// @param 3 Blur 0.05 1 0.6
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let n = clamp(floor(select(u.params.x, 5.0, u.params.x <= 0.0) + 0.5), 1.0, 12.0);
    let spins = select(u.params.y, 3.0, u.params.y <= 0.0);
    let stagger = select(u.params.z, 0.35, u.params.z <= 0.0);
    let blur = select(u.params.w, 0.6, u.params.w <= 0.0);

    // 0..1 inside the target's box
    let q = (px - u.region.xy) / u.region.zw;

    // a timed effect plays once; run continuously it loops, with a rest at the end
    let timed = u.progress > 0.0 || u.t < 0.05;
    let p = select(clamp(fract(u.time / 3.0) * 1.25, 0.0, 1.0), u.progress, timed);

    // which reel this pixel is on, and when that reel stops (the first one earliest)
    let col = clamp(floor(q.x * n), 0.0, n - 1.0);
    let k = col / max(n - 1.0, 1.0);
    let stop_at = (1.0 - stagger) + stagger * k;
    let pc = clamp(p / stop_at, 0.0, 1.0);

    // fast at first, slowing down to nothing: the distance left (in reel heights) and the speed
    let inv = 1.0 - pc;
    let reel_spins = spins * (0.8 + 0.4 * k);
    let off = reel_spins * inv * inv * inv;
    let vel = reel_spins * 3.0 * inv * inv;
    let spin = clamp(vel / 2.0, 0.0, 1.0);

    // the reel is a cylinder: content near the top and bottom rushes past faster
    let v = q.y;
    let curved = 0.5 + asin(clamp((v - 0.5) * 2.0, -0.999, 0.999)) / 3.14159265;
    let y0 = mix(v, curved, 0.6 * spin) + off;

    // motion blur: eight taps along the direction of travel, wrapping around the reel
    let blur_len = clamp(blur * vel * 0.03, 0.0, 0.3);
    var acc = vec4<f32>(0.0);
    for (var j = 0; j < 8; j = j + 1) {
        let t = f32(j) / 7.0 - 0.5;
        let y = fract(y0 + t * blur_len);
        let src = u.region.xy + vec2<f32>(q.x, y) * u.region.zw;
        acc = acc + scene(src / u.resolution);
    }
    let c = acc / 8.0;

    // shading: the reel darkens towards its top and bottom, and the gaps between reels show while spinning
    let cyl = abs(v * 2.0 - 1.0);
    let edge_x = abs(fract(q.x * n) * 2.0 - 1.0);
    let seam = smoothstep(0.93, 1.0, edge_x) * spin * 0.5;
    let shade = (1.0 - 0.45 * spin * pow(cyl, 3.0)) * (1.0 - seam);
    return vec4<f32>(c.rgb * shade, c.a);
}
