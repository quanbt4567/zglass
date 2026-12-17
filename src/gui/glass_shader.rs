use eframe::egui;
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::sync::{Arc, Mutex, OnceLock};

struct GlassGlResources {
    program: glow::NativeProgram,
    vao: glow::NativeVertexArray,
    backdrop_tex: glow::NativeTexture,
    tex_w: i32,
    tex_h: i32,
    u_backdrop: Option<glow::NativeUniformLocation>,
    u_fb_size: Option<glow::NativeUniformLocation>,
    u_rect: Option<glow::NativeUniformLocation>,
    u_copy_bounds: Option<glow::NativeUniformLocation>,
    u_radius: Option<glow::NativeUniformLocation>,
    u_tint: Option<glow::NativeUniformLocation>,
    u_is_dark: Option<glow::NativeUniformLocation>,
}

/// Unsafe `Send` wrapper: OpenGL resources are accessed strictly inside `egui_glow` paint callbacks on the GL thread.
struct GlResSlot(Option<GlassGlResources>);
unsafe impl Send for GlResSlot {}

static GLASS_GL: OnceLock<Mutex<GlResSlot>> = OnceLock::new();
static GLASS_GL_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const VERT_SRC: &str = r#"#version 150
out vec2 v_uv;
void main() {
    vec2 pos = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
    v_uv = pos * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.0, 1.0);
}
"#;

const FRAG_SRC: &str = r#"#version 150
uniform sampler2D u_backdrop;
uniform vec2 u_fb_size;
uniform vec4 u_rect;
uniform vec4 u_copy_bounds;
uniform float u_radius;
uniform vec4 u_tint;
uniform float u_is_dark;

out vec4 o_color;

float sdRoundedBox(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + vec2(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

vec3 sampleClamped(vec2 px) {
    vec2 clamped = clamp(px, u_copy_bounds.xy + vec2(0.5), u_copy_bounds.zw - vec2(0.5));
    return texture(u_backdrop, clamped / u_fb_size).rgb;
}

vec3 adjustVibrancy(vec3 col, float sat) {
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    return clamp(mix(vec3(luma), col, sat), 0.0, 1.0);
}

void main() {
    vec2 px = gl_FragCoord.xy;
    vec2 half_sz = u_rect.zw * 0.5;
    vec2 center = u_rect.xy + half_sz;
    vec2 p = px - center;
    float r = min(u_radius, min(half_sz.x, half_sz.y));
    float d = sdRoundedBox(p, half_sz, r);

    float aa = 1.0 - smoothstep(-0.75, 0.75, d);
    if (aa <= 0.001) {
        discard;
    }

    float eps = 1.0;
    vec2 grad = vec2(
        sdRoundedBox(p + vec2(eps, 0.0), half_sz, r) - sdRoundedBox(p - vec2(eps, 0.0), half_sz, r),
        sdRoundedBox(p + vec2(0.0, eps), half_sz, r) - sdRoundedBox(p - vec2(0.0, eps), half_sz, r)
    );
    float glen = length(grad);
    vec2 n = (glen > 0.0001) ? (grad / glen) : vec2(0.0, 1.0);

    float bevel_w = max(12.0, r * 0.85);
    float edge_t = smoothstep(-bevel_w, 0.0, d);
    float refract_strength = edge_t * edge_t * 11.0;
    vec2 base_px = px - n * refract_strength;

    float blur_r = mix(11.0, 5.5, edge_t);
    vec3 acc = vec3(0.0);
    float w_sum = 0.0;

    float disp = edge_t * 2.2;
    vec2 r_off = -n * disp;
    vec2 b_off = n * disp;

    acc += vec3(
        sampleClamped(base_px + r_off).r,
        sampleClamped(base_px).g,
        sampleClamped(base_px + b_off).b
    ) * 1.4;
    w_sum += 1.4;

    for (int i = 0; i < 12; i++) {
        float fi = float(i);
        float angle = fi * 2.3999632 + 0.35;
        float dist = sqrt((fi + 0.5) / 12.0) * blur_r;
        vec2 off = vec2(cos(angle), sin(angle)) * dist;
        float w = 1.0 - 0.35 * (dist / max(blur_r, 1.0));
        vec2 sp = base_px + off;
        acc += vec3(
            sampleClamped(sp + r_off).r,
            sampleClamped(sp).g,
            sampleClamped(sp + b_off).b
        ) * w;
        w_sum += w;
    }

    vec3 blurred = adjustVibrancy(acc / w_sum, mix(1.28, 1.42, u_is_dark));
    vec3 glass = mix(blurred, u_tint.rgb, u_tint.a);

    float top_sheen = smoothstep(half_sz.y * 0.25, half_sz.y, p.y) * mix(0.18, 0.075, u_is_dark);
    glass += vec3(top_sheen);

    vec2 light_dir = normalize(vec2(-0.42, 0.91));
    float spec_dir = clamp(dot(n, light_dir), 0.0, 1.0);
    float rim_band = smoothstep(-3.0, -0.35, d) * (1.0 - smoothstep(-0.35, 0.85, d));
    float rim_glow = smoothstep(-8.0, -0.8, d) * pow(spec_dir, 2.2) * mix(0.28, 0.18, u_is_dark);
    float rim_edge = rim_band * (mix(0.24, 0.14, u_is_dark) + pow(spec_dir, 1.6) * mix(0.62, 0.44, u_is_dark));
    glass += vec3(rim_edge + rim_glow);

    float bottom_shade = smoothstep(-2.6, 0.0, d) * clamp(-n.y, 0.0, 1.0) * mix(0.10, 0.18, u_is_dark);
    glass -= vec3(bottom_shade);

    o_color = vec4(clamp(glass, 0.0, 1.0), aa);
}
"#;

unsafe fn compile_shader(gl: &glow::Context, kind: u32, src: &str) -> Result<glow::NativeShader, String> {
    let shader = gl.create_shader(kind)?;
    gl.shader_source(shader, src);
    gl.compile_shader(shader);
    if !gl.get_shader_compile_status(shader) {
        let log = gl.get_shader_info_log(shader);
        gl.delete_shader(shader);
        return Err(log);
    }
    Ok(shader)
}

unsafe fn init_gl_resources(gl: &glow::Context) -> Result<GlassGlResources, String> {
    let vs = compile_shader(gl, glow::VERTEX_SHADER, VERT_SRC)?;
    let fs = match compile_shader(gl, glow::FRAGMENT_SHADER, FRAG_SRC) {
        Ok(s) => s,
        Err(e) => {
            gl.delete_shader(vs);
            return Err(e);
        }
    };
    let program = gl.create_program()?;
    gl.attach_shader(program, vs);
    gl.attach_shader(program, fs);
    gl.link_program(program);
    gl.detach_shader(program, vs);
    gl.detach_shader(program, fs);
    gl.delete_shader(vs);
    gl.delete_shader(fs);
    if !gl.get_program_link_status(program) {
        let log = gl.get_program_info_log(program);
        gl.delete_program(program);
        return Err(log);
    }
    let vao = gl.create_vertex_array()?;
    let backdrop_tex = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(backdrop_tex));
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
    gl.bind_texture(glow::TEXTURE_2D, None);

    let u_backdrop = gl.get_uniform_location(program, "u_backdrop");
    let u_fb_size = gl.get_uniform_location(program, "u_fb_size");
    let u_rect = gl.get_uniform_location(program, "u_rect");
    let u_copy_bounds = gl.get_uniform_location(program, "u_copy_bounds");
    let u_radius = gl.get_uniform_location(program, "u_radius");
    let u_tint = gl.get_uniform_location(program, "u_tint");
    let u_is_dark = gl.get_uniform_location(program, "u_is_dark");

    Ok(GlassGlResources {
        program,
        vao,
        backdrop_tex,
        tex_w: 0,
        tex_h: 0,
        u_backdrop,
        u_fb_size,
        u_rect,
        u_copy_bounds,
        u_radius,
        u_tint,
        u_is_dark,
    })
}

/// Build an `egui::Shape::Callback` running our real-time OpenGL Liquid Glass blur + refraction + Fresnel rim shader.
pub(super) fn make_gpu_liquid_glass_shape(
    rect: egui::Rect,
    rounding: f32,
    tint: egui::Color32,
    is_dark: bool,
) -> egui::Shape {
    if GLASS_GL_FAILED.load(std::sync::atomic::Ordering::Relaxed)
        || rect.width() < 8.0
        || rect.height() < 8.0
    {
        return egui::Shape::rect_filled(rect, egui::Rounding::same(rounding), tint);
    }
    let tint_rgba = [
        tint.r() as f32 / 255.0,
        tint.g() as f32 / 255.0,
        tint.b() as f32 / 255.0,
        tint.a() as f32 / 255.0,
    ];
    let is_dark_f = if is_dark { 1.0_f32 } else { 0.0_f32 };
    let cb = egui_glow::CallbackFn::new(move |info, gl_painter| {
        let gl = gl_painter.gl();
        let vp = info.viewport_in_pixels();
        let fb_w = info.screen_size_px[0] as i32;
        let fb_h = info.screen_size_px[1] as i32;
        if vp.width_px <= 0 || vp.height_px <= 0 || fb_w <= 0 || fb_h <= 0 {
            return;
        }
        let slot_lock = GLASS_GL.get_or_init(|| Mutex::new(GlResSlot(None)));
        let Ok(mut slot) = slot_lock.lock() else {
            return;
        };
        if slot.0.is_none() {
            match unsafe { init_gl_resources(gl) } {
                Ok(res) => slot.0 = Some(res),
                Err(_) => {
                    GLASS_GL_FAILED.store(true, std::sync::atomic::Ordering::Relaxed);
                    return;
                }
            }
        }
        let Some(res) = slot.0.as_mut() else {
            return;
        };
        unsafe {
            if res.tex_w < fb_w || res.tex_h < fb_h {
                res.tex_w = fb_w.max(res.tex_w);
                res.tex_h = fb_h.max(res.tex_h);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(res.backdrop_tex));
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    res.tex_w,
                    res.tex_h,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    None,
                );
            }
            let pad = (22.0 * info.pixels_per_point).ceil() as i32;
            let copy_x0 = (vp.left_px - pad).max(0).min(fb_w.saturating_sub(1));
            let copy_y0 = (vp.from_bottom_px - pad).max(0).min(fb_h.saturating_sub(1));
            let copy_x1 = (vp.left_px + vp.width_px + pad).min(fb_w).max(copy_x0 + 1);
            let copy_y1 = (vp.from_bottom_px + vp.height_px + pad).min(fb_h).max(copy_y0 + 1);
            let copy_w = (copy_x1 - copy_x0).max(1);
            let copy_h = (copy_y1 - copy_y0).max(1);

            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(res.backdrop_tex));
            gl.copy_tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                copy_x0,
                copy_y0,
                copy_x0,
                copy_y0,
                copy_w,
                copy_h,
            );

            gl.use_program(Some(res.program));
            gl.bind_vertex_array(Some(res.vao));
            gl.enable(glow::BLEND);
            gl.blend_func_separate(
                glow::SRC_ALPHA,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
            );

            if let Some(loc) = res.u_backdrop.as_ref() {
                gl.uniform_1_i32(Some(loc), 0);
            }
            if let Some(loc) = res.u_fb_size.as_ref() {
                gl.uniform_2_f32(Some(loc), res.tex_w as f32, res.tex_h as f32);
            }
            if let Some(loc) = res.u_rect.as_ref() {
                gl.uniform_4_f32(
                    Some(loc),
                    vp.left_px as f32,
                    vp.from_bottom_px as f32,
                    vp.width_px as f32,
                    vp.height_px as f32,
                );
            }
            if let Some(loc) = res.u_copy_bounds.as_ref() {
                gl.uniform_4_f32(
                    Some(loc),
                    copy_x0 as f32,
                    copy_y0 as f32,
                    copy_x1 as f32,
                    copy_y1 as f32,
                );
            }
            if let Some(loc) = res.u_radius.as_ref() {
                gl.uniform_1_f32(Some(loc), (rounding * info.pixels_per_point).max(1.0));
            }
            if let Some(loc) = res.u_tint.as_ref() {
                gl.uniform_4_f32(
                    Some(loc),
                    tint_rgba[0],
                    tint_rgba[1],
                    tint_rgba[2],
                    tint_rgba[3],
                );
            }
            if let Some(loc) = res.u_is_dark.as_ref() {
                gl.uniform_1_f32(Some(loc), is_dark_f);
            }

            gl.draw_arrays(glow::TRIANGLES, 0, 3);

            gl.bind_vertex_array(None);
            gl.use_program(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    });
    egui::Shape::Callback(egui::PaintCallback {
        rect,
        callback: Arc::new(cb),
    })
}

/// Fill a previously reserved `ShapeIdx` behind a glass panel's widgets with the real-time GPU Liquid Glass surface.
pub(super) fn fill_gpu_liquid_glass_slot(
    painter: &egui::Painter,
    slot: egui::layers::ShapeIdx,
    rect: egui::Rect,
    rounding: f32,
    tint: egui::Color32,
    is_dark: bool,
) {
    painter.set(slot, make_gpu_liquid_glass_shape(rect, rounding, tint, is_dark));
}
