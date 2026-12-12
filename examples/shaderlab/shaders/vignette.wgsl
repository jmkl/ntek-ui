// Darkens the corners.
// @param 0 Strength 0 1 0.35
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let k = select(u.params.x, 0.35, u.params.x == 0.0);
    let c = scene(uv);
    let d = distance(uv, vec2<f32>(0.5, 0.5)) * 1.414;
    let v = 1.0 - k * d * d;
    return vec4<f32>(c.rgb * v, c.a);
}
