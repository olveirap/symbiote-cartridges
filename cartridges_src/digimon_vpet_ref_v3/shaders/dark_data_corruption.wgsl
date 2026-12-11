// Auto-scaffolded WGSL Shader (shaders/dark_data_corruption.wgsl)
// Purpose: Hardware rollback / Dark corruption scanline distortion

struct SymbioteUniforms {
    time_secs: f32,
    glitch_intensity: f32,
    fatigue_desaturation: f32,
    _pad: f32,
    domain_tint: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: SymbioteUniforms;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let scan = sin(uv.y * 120.0 + u.time_secs * 18.0) * 0.5 + 0.5;
    let glitch_shift = scan * u.glitch_intensity * 0.15;
    let base = u.domain_tint;
    let luma = dot(base.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let desat = mix(base.rgb, vec3<f32>(luma), clamp(u.fatigue_desaturation, 0.0, 1.0));
    return vec4<f32>(desat + vec3<f32>(glitch_shift), base.a);
}
