// A ripple around the pointer that bends what is underneath,
// with chromatic aberration.
//
// @param 0 Strength 0 10.5 0.6
// @param 1 Wavelength 10 200 60
// @param 2 Chromatic Aberration 0 10 2.0
// @param 3 Distance 10.0 200.0 50.0

fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32> {
    let strength = select(u.params.x, 0.6, u.params.x == 0.0);
    let len = select(u.params.y, 60.0, u.params.y == 0.0);
    let aberration = u.params.z;

    let center = u.resolution / 2.0;
    let delta = px - center;
    let d = length(delta);

    // Smooth radial direction
    let dir = delta / max(d, 0.001);

    // Suppress distortion near center
    let center_fade = smoothstep(0.0, 400.0, d);

    let wave = sin(d / len * 0.1 - u.time * u.params.w)
        * exp(-d / (len * 20.0));

    let distortion = dir
        * wave
        * strength
        * 5.0
        * center_fade
        / u.resolution;

    let distorted_uv = uv + distortion;

    // Chromatic aberration separation
    let chroma = dir * aberration * 0.5 / u.resolution;

    let red = scene(distorted_uv + chroma).r;
    let green = scene(distorted_uv).g;
    let blue = scene(distorted_uv - chroma).b;

    let original = scene(distorted_uv);

    return vec4<f32>(red, green, blue, original.a);
}
