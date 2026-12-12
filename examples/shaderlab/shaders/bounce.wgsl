// Jelly bounce: squash, overshoot, settle. Use "On click", and a Button / Card target (they have padding around them).
// @param 0 Strength 0.02 0.3 0.12
// @param 1 Speed 0.3 3 1
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let strength = select(u.params.x, 0.12, u.params.x <= 0.0);
    let speed = select(u.params.y, 1.0, u.params.y <= 0.0);
    let c = u.region.xy + u.region.zw * 0.5;
    let hsize = u.region.zw * 0.5;
    // a timed effect plays once; run continuously it repeats every 1.5 s so there is something to see
    let looping = u.progress <= 0.0 && u.t >= 1.5;
    let t = select(u.t, u.time - 1.5 * floor(u.time / 1.5), looping) * speed;
    // a damped spring: starts squashed (sin leads with a negative lobe), overshoots, settles
    let k = exp(-5.0 * t) * sin(t * 24.0 + 3.14159);
    // volume is kept: wider means shorter
    let s = vec2<f32>(1.0 + strength * k, 1.0 - strength * k);
    var p = (px - c) / s;
    // the skin ripples a little more at the edges than in the middle
    let q = (px - c) / hsize;
    let edge = clamp(length(q), 0.0, 1.5);
    let wob = exp(-6.0 * t) * sin(t * 30.0 + q.x * 4.0 + q.y * 3.0) * strength * 0.35;
    p = p + q * hsize * wob * edge;
    let src = c + p;
    let inside = step(vec2<f32>(0.0), src) * step(src, u.resolution);
    let base = scene(px / u.resolution);
    let moved = scene(src / u.resolution);
    return select(base, moved, inside.x * inside.y > 0.5);
}
