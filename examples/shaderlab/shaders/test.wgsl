// A ripple around the pointer that bends what is underneath.
// @param 0 Strength 0 1.5 0.6
// @param 1 Wavelength 10 200 60
// @param 3 Distance 10.0 200.0 50.0
fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let strength = select(u.params.x, 0.6, u.params.x == 0.0);
    let len = select(u.params.y, 60.0, u.params.y == 0.0);
    let d = distance(px,  u.resolution  );
    let wave = sin(d / len * 0.1 - u.time * u.params.w) * exp(-d / (len * 20.0));
    let dir = normalize(px - u.resolution/2. + vec2<f32>(0.001, 0.0));
    return scene(uv + dir * wave * strength * 4.0 / u.resolution);
}
