// Shadertoy style (mainImage, iResolution, iTime, iMouse, iChannel0): color fringes around the pointer.
// @param 0 Amount 0 0.08 0.02
fn mainImage(fragColor: ptr<function, vec4<f32>>, fragCoord: vec2<f32>) {
    let uv = fragCoord / iResolution.xy;
    let m = iMouse.xy / iResolution.xy;
    let off = (uv - m) * u.params.x * sin(iTime * 3.0);
    let r = textureSampleLevel(iChannel0, iChannel0_sampler, uv + off, 0.0).r;
    let g = textureSampleLevel(iChannel0, iChannel0_sampler, uv, 0.0).g;
    let b = textureSampleLevel(iChannel0, iChannel0_sampler, uv - off, 0.0).b;
    let scan = 0.96 + 0.04 * sin(fragCoord.y * 1.5);
    *fragColor = vec4<f32>(vec3<f32>(r, g, b) * scan, 1.0);
}
