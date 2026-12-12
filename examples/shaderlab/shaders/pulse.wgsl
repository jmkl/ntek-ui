// A one-shot ring from the pointer; use the "On click" trigger. The ring takes u.color (the hue slider).
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let r = u.progress * 160.0 * u.scale;
    let d = abs(distance(px, u.mouse) - r);
    let ring = smoothstep(10.0 * u.scale, 0.0, d) * (1.0 - u.progress);
    let base = scene(uv);
    return vec4<f32>(mix(base.rgb, u.color.rgb, ring * u.color.a), base.a);
}
