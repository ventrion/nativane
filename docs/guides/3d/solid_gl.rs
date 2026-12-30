//! The crystal in OpenGL, for the context of GTK and for that of a browser. To call OpenGL
//! is `unsafe`.
#![allow(unsafe_code)]

use glow::{Context, HasContext as _};

// The crystal has no file: the graphics card computes its 36 corners, three for each side.
const VERTEX: &str = "
uniform vec2 fit;
uniform float angle;
flat out vec3 normal;
out vec3 place;

vec3 corner(int side) {
    float at = radians(60.0 * float(side));
    return vec3(0.75 * cos(at), 0.0, 0.75 * sin(at));
}

vec3 turned(vec3 point) {
    vec2 a = vec2(cos(radians(angle)), sin(radians(angle)));
    point.xz = vec2(a.x * point.x + a.y * point.z, a.x * point.z - a.y * point.x);
    // It leans to us, so that one sees it from above.
    return vec3(point.x, 0.94 * point.y - 0.34 * point.z, 0.34 * point.y + 0.94 * point.z);
}

void main() {
    int side = gl_VertexID / 3;
    int upper = side < 6 ? 1 : 0;
    // Against the clock, seen from outside.
    vec3 points[3] = vec3[3](vec3(0.0, upper == 1 ? 1.1 : -1.1, 0.0), corner(side + upper),
        corner(side + 1 - upper));
    normal = turned(normalize(cross(points[1] - points[0], points[2] - points[0])));
    place = turned(points[gl_VertexID % 3]) - vec3(0.0, 0.0, 4.0);
    gl_Position = vec4(fit * 3.0 * place.xy, -0.5 * place.z, -place.z);
}";

const FRAGMENT: &str = "
uniform vec3 color;
flat in vec3 normal;
in vec3 place;
out vec4 pixel;

void main() {
    vec3 light = normalize(vec3(-0.5, 0.7, 0.8));
    float shade = 0.4 + 0.6 * max(dot(normal, light), 0.0);
    float shine = pow(max(dot(reflect(-light, normal), normalize(-place)), 0.0), 12.0);
    pixel = vec4(min(color * shade + 0.35 * shine, 1.0), 1.0);
}";

// snippet: drawing
/// What the crystal needs on the graphics card, in one context.
pub struct Painter {
    pub gl: Context,
    program: glow::Program,
    // Without one, OpenGL draws nothing, even if there is nothing in it.
    vertices: glow::VertexArray,
}

impl Painter {
    /// An error is a text for the developer, such as that of the compiler for shaders.
    pub fn new(gl: Context) -> Result<Painter, String> {
        // The same language has two names.
        let header = if gl.version().is_embedded {
            "#version 300 es\nprecision highp float;"
        } else {
            "#version 150 core"
        };
        // SAFETY: the context is current, and each call gets what this one has made.
        unsafe {
            let program = gl.create_program()?;
            let parts = [
                (glow::VERTEX_SHADER, VERTEX),
                (glow::FRAGMENT_SHADER, FRAGMENT),
            ];
            for (kind, code) in parts {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, &format!("{header}{code}"));
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            let vertices = gl.create_vertex_array()?;
            Ok(Painter {
                gl,
                program,
                vertices,
            })
        }
    }

    /// `width` and `height` in pixels of the screen, `angle` in degrees.
    pub fn draw(&self, [width, height]: [i32; 2], angle: f64, [red, green, blue]: [f32; 3]) {
        let gl = &self.gl;
        let place = |name| {
            // SAFETY: as below.
            unsafe { gl.get_uniform_location(self.program, name) }
        };
        let smaller = width.min(height) as f32;
        // SAFETY: the context is current, and the program is its own.
        unsafe {
            gl.viewport(0, 0, width, height);
            // Nothing: the window is seen around the crystal, light or dark.
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            // A body without dents needs no more to hide its back. Others need the depth.
            gl.enable(glow::CULL_FACE);
            gl.use_program(Some(self.program));
            let fit = (smaller / width as f32, smaller / height as f32);
            gl.uniform_2_f32(place("fit").as_ref(), fit.0, fit.1);
            gl.uniform_1_f32(place("angle").as_ref(), angle as f32);
            gl.uniform_3_f32(place("color").as_ref(), red, green, blue);
            gl.bind_vertex_array(Some(self.vertices));
            gl.draw_arrays(glow::TRIANGLES, 0, 36);
            gl.bind_vertex_array(None);
        }
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        // SAFETY: whoever drops it has made the context current.
        unsafe {
            self.gl.delete_program(self.program);
            self.gl.delete_vertex_array(self.vertices);
        }
    }
}
// end: drawing
