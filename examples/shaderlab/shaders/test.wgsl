
fn mainImage(
    fragColor: ptr<function, vec4<f32>>,
    fragCoord: vec2<f32>
) {
    // Resolution and UV coordinates
    let uv = fragCoord / iResolution.xy;

    let ratio = vec2<f32>(
        iResolution.x / iResolution.y,
        1.0
    );

    // Get the texture from iChannel0
    let texColor = textureSampleLevel(
        iChannel0,
        iChannel0_sampler,
        uv,
        0.0
    );

        // Cursor position in pixels
        let cursor = u.mouse;

        // Calculate cursor center and normalize to UV coordinates
        let cursorCenter = cursor / iResolution.xy;

        // The pointer (when it is over the window) takes over the spotlight;
        // `iMouse.xy` is negative while the pointer is outside, and then the
        // terminal cursor is the center again.
        let mouseCenter = iMouse.xy / iResolution.xy;
        let mousePresent = iMouse.x >= 0.0 && iMouse.y >= 0.0;
        let center = select(cursorCenter, mouseCenter, mousePresent);

        // Apply aspect ratio correction
        let spotlightCenter = center * ratio;

        // Distance from spotlight center
        let distanceToCenter = distance(
            uv * ratio,
            spotlightCenter
        );

    // Spotlight intensity based on distance
    let spotlightRadius = 0.45;
    let softness = 10.0;

    let spotlightIntensity = smoothstep(
        spotlightRadius,
        spotlightRadius - (1.0 / softness),
        distanceToCenter
    );

    // Ambient light level
    let ambientLight = 0.7;

    // Combine spotlight effect with texture
    let spotlightEffect = texColor.rgb * mix(
        vec3<f32>(ambientLight),
        vec3<f32>(1.0),
        spotlightIntensity
    );

    // Final color output
    *fragColor = vec4<f32>(
        spotlightEffect,
        texColor.a
    );
}
