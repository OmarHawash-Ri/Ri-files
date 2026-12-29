// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Liquid glass for the panels and dialogs, drawn inside egui's OpenGL pass.
//!
//! The optics (squircle bevel, Snell refraction, per-channel dispersion, lit rim) are ported to GLSL from
//! `liquid-rust` by al1h3n — https://github.com/al1h3n/liquid-rust — MIT OR Apache-2.0, see THIRD-PARTY.md.
//! That crate draws with wgpu; Ri Files draws with glow, so only the maths is reused: each pane copies what is
//! already on screen behind it, blurs it through mipmaps and bends it at the edges.
use crate::theme::Pal;
use eframe::egui::{self, Color32, Rect};
use eframe::glow::{self, HasContext};
use std::sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Mutex};

static FAILED: AtomicBool = AtomicBool::new(false);
static GL: Mutex<Option<Res>> = Mutex::new(None);

#[derive(Clone, Copy)]
struct Res { prog: glow::Program, vao: glow::VertexArray, tex: glow::Texture }

/// The shape for one pane: liquid glass when it is on (and the shader works), else a flat rounded fill.
pub fn shape(rect: Rect, radius: f32, pal: &Pal, tint: Color32) -> egui::Shape {
    if !pal.glass || FAILED.load(Relaxed) { return egui::Shape::rect_filled(rect, radius, tint); }
    let (frost, refract, light) = (pal.frost, pal.refract, pal.light);
    let cb = eframe::egui_glow::CallbackFn::new(move |info, painter| {
        if draw(painter.gl(), &info, radius, tint, frost, refract, light).is_none() { FAILED.store(true, Relaxed); }
    });
    egui::Shape::Callback(egui::PaintCallback { rect, callback: Arc::new(cb) })
}

pub fn panel(p: &egui::Painter, rect: Rect, radius: f32, pal: &Pal, tint: Color32) { p.add(shape(rect, radius, pal, tint)); }

const VERT: &str = "
out vec2 v_uv;
void main() {
    vec2 q = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = q;
    gl_Position = vec4(q * 2.0 - 1.0, 0.0, 1.0);
}";

const FRAG: &str = "
in vec2 v_uv;
out vec4 color;
uniform sampler2D u_back;
uniform vec2 u_size;      // pane size, px
uniform vec2 u_origin;    // pane origin inside the copied texture, px
uniform vec2 u_tex;       // copied texture size, px
uniform vec4 u_tint;      // premultiplied
uniform float u_radius, u_lod, u_refract, u_light, u_px, u_frost;

float grain(vec2 p) { return fract(sin(dot(floor(p), vec2(12.9898, 78.233))) * 43758.5453); }

float sd(vec2 p, vec2 h, float r) {
    vec2 q = abs(p) - h + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
// squircle bevel h(t) = (1 - (1 - t)^4)^(1/4)
float bevel_slope(float t) {
    float u = 1.0 - t;
    float u3 = u * u * u;
    return u3 * pow(max(1.0 - u3 * u, 1e-5), -0.75);
}
// sideways travel of a vertical ray refracted by a surface tilted by atan(slope)
float refract_offset(float slope, float eta) {
    float th = atan(slope);
    return tan(th - asin(clamp(sin(th) / eta, -1.0, 1.0)));
}
vec4 frost(vec2 px) {
    float s = exp2(u_lod) * 0.6;
    vec4 c = textureLod(u_back, px / u_tex, u_lod) * 2.0;
    c += textureLod(u_back, (px + vec2( s,  s)) / u_tex, u_lod);
    c += textureLod(u_back, (px + vec2(-s,  s)) / u_tex, u_lod);
    c += textureLod(u_back, (px + vec2( s, -s)) / u_tex, u_lod);
    c += textureLod(u_back, (px + vec2(-s, -s)) / u_tex, u_lod);
    return c / 6.0;
}
void main() {
    vec2 local = v_uv * u_size;
    vec2 p = local - u_size * 0.5;
    vec2 h = u_size * 0.5;
    float r = min(u_radius, min(h.x, h.y));
    float d = sd(p, h, r);
    vec2 here = u_origin + local;
    vec4 under = textureLod(u_back, here / u_tex, 0.0);
    float cov = clamp(0.5 - d, 0.0, 1.0);
    if (cov <= 0.0) { color = under; return; }
    // a thicker slab bends over a wider edge
    float depth = min((10.0 + 34.0 * u_refract) * u_px, min(h.x, h.y));
    // frosted glass scatters: each pixel looks through a slightly different spot
    here += (vec2(grain(local), grain(local + 17.0)) - 0.5) * 7.0 * u_frost * u_px;
    float t = clamp(-d / depth, 0.0, 1.0);
    vec2 n = normalize(vec2(sd(p + vec2(1.0, 0.0), h, r) - sd(p - vec2(1.0, 0.0), h, r),
                            sd(p + vec2(0.0, 1.0), h, r) - sd(p - vec2(0.0, 1.0), h, r)) + 1e-6);
    vec4 g;
    if (t < 1.0 && u_refract > 0.0) {
        float slope = bevel_slope(t);
        float reach = u_refract * depth * 2.0;
        float disp = 0.09;
        g = frost(here - n * reach * refract_offset(slope, 1.5));
        g.r = frost(here - n * reach * refract_offset(slope, 1.5 - disp)).r;
        g.b = frost(here - n * reach * refract_offset(slope, 1.5 + disp)).b;
    } else {
        g = frost(here);
    }
    // blurring a smooth background alone shows nothing, so frost also turns the pane milky and grainy
    vec3 milk = mix(vec3(0.62, 0.64, 0.68), vec3(1.0), u_light);
    g.rgb = mix(g.rgb, milk * g.a, u_frost * 0.16);
    g.rgb += (grain(local + 41.0) - 0.5) * 0.07 * u_frost * g.a;
    g = vec4(g.rgb * (1.0 - u_tint.a) + u_tint.rgb, g.a * (1.0 - u_tint.a) + u_tint.a);
    // lit rim: bright where the edge faces the light (top left) and, fainter, opposite to it
    float facing = dot(n, normalize(vec2(-0.55, 0.83)));
    float line = 1.0 - smoothstep(0.0, 1.6 * u_px, -d);
    float glow = 1.0 - smoothstep(0.0, depth, -d);
    float lit = line * (0.10 + 0.42 * max(facing, 0.0) + 0.20 * max(-facing, 0.0)) + glow * glow * 0.05;
    lit *= mix(1.0, 1.6, u_light);
    g.rgb += lit * (vec3(0.6) + 0.4 * g.rgb) * g.a;
    // the curve of the edge catches light on one side and falls into shade on the other
    float curve = pow(1.0 - t, 2.0) * u_refract;
    g.rgb += curve * (max(facing, 0.0) * 0.22 + 0.05) * g.a;
    g.rgb *= 1.0 - curve * max(-facing, 0.0) * 0.35;
    color = mix(under, g, cov);
}";

fn build(gl: &glow::Context) -> Option<Res> {
    // SAFETY: plain GL object creation on the context egui is painting with.
    unsafe {
        let version = gl.get_parameter_string(glow::VERSION);
        let head = if version.contains("OpenGL ES") { "#version 300 es\nprecision highp float;\n" } else { "#version 330 core\n" };
        let prog = gl.create_program().ok()?;
        for (kind, src) in [(glow::VERTEX_SHADER, VERT), (glow::FRAGMENT_SHADER, FRAG)] {
            let s = gl.create_shader(kind).ok()?;
            gl.shader_source(s, &format!("{head}{src}"));
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) { eprintln!("ri-files: liquid glass shader: {}", gl.get_shader_info_log(s)); return None; }
            gl.attach_shader(prog, s);
            gl.delete_shader(s);
        }
        gl.link_program(prog);
        if !gl.get_program_link_status(prog) { eprintln!("ri-files: liquid glass program: {}", gl.get_program_info_log(prog)); return None; }
        let (vao, tex) = (gl.create_vertex_array().ok()?, gl.create_texture().ok()?);
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        Some(Res { prog, vao, tex })
    }
}

fn draw(gl: &glow::Context, info: &egui::PaintCallbackInfo, radius: f32, tint: Color32, frost: f32, refract: f32, light: bool) -> Option<()> {
    let vp = info.viewport_in_pixels();
    if vp.width_px <= 0 || vp.height_px <= 0 { return Some(()); }
    let res = { let mut g = GL.lock().ok()?; if g.is_none() { *g = build(gl); } (*g)? };
    let ppp = info.pixels_per_point;
    let [sw, sh] = info.screen_size_px.map(|v| v as i32);
    // copy the pane plus a margin, so the bent edge can look a little outside itself
    let m = (96.0 * ppp) as i32;
    let (x0, y0) = ((vp.left_px - m).max(0), (vp.from_bottom_px - m).max(0));
    let (x1, y1) = ((vp.left_px + vp.width_px + m).min(sw), (vp.from_bottom_px + vp.height_px + m).min(sh));
    if x1 <= x0 || y1 <= y0 { return Some(()); }
    let [r, g, b, a] = tint.to_array().map(|c| c as f32 / 255.0);
    // SAFETY: GL calls on egui's own context; egui restores its state after every callback.
    unsafe {
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(res.tex));
        gl.copy_tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8, x0, y0, x1 - x0, y1 - y0, 0);
        gl.generate_mipmap(glow::TEXTURE_2D);
        gl.use_program(Some(res.prog));
        gl.bind_vertex_array(Some(res.vao));
        gl.disable(glow::BLEND);
        let loc = |n: &str| gl.get_uniform_location(res.prog, n);
        gl.uniform_1_i32(loc("u_back").as_ref(), 0);
        gl.uniform_2_f32(loc("u_size").as_ref(), vp.width_px as f32, vp.height_px as f32);
        gl.uniform_2_f32(loc("u_origin").as_ref(), (vp.left_px - x0) as f32, (vp.from_bottom_px - y0) as f32);
        gl.uniform_2_f32(loc("u_tex").as_ref(), (x1 - x0) as f32, (y1 - y0) as f32);
        gl.uniform_4_f32(loc("u_tint").as_ref(), r, g, b, a);
        gl.uniform_1_f32(loc("u_radius").as_ref(), radius * ppp);
        gl.uniform_1_f32(loc("u_lod").as_ref(), frost.clamp(0.0, 1.0) * 4.5);
        gl.uniform_1_f32(loc("u_refract").as_ref(), refract.clamp(0.0, 1.0));
        gl.uniform_1_f32(loc("u_light").as_ref(), if light { 1.0 } else { 0.0 });
        gl.uniform_1_f32(loc("u_px").as_ref(), ppp);
        gl.uniform_1_f32(loc("u_frost").as_ref(), frost.clamp(0.0, 1.0));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.enable(glow::BLEND);
    }
    Some(())
}
