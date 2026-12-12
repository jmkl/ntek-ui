// A ripple around the pointer that bends what is underneath.
// @param 0 Strength 0 1.5 0.6
// @param 1 Wavelength 10 200 60
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let strength = select(u.params.x, 0.6, u.params.x == 0.0);
    let len = select(u.params.y, 60.0, u.params.y == 0.0);
    let d = distance(px, u.mouse);
    let wave = sin(d / len * 6.2831 - u.time * 5.0) * exp(-d / (len * 4.0));
    let dir = normalize(px - u.mouse + vec2<f32>(0.001, 0.0));
    return scene(uv + dir * wave * strength * 4.0 / u.resolution);
}
