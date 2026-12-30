"""The crystal on Linux: OpenGL in a Gtk.GLArea, with PyOpenGL."""

# PyGObject and PyOpenGL have no types of their own.
# pyright: reportAttributeAccessIssue=false
from __future__ import annotations

import os
from collections.abc import Callable

from nativane.gtk import Gtk

# GTK makes its context with EGL, and PyOpenGL would look for one of GLX on X11.
os.environ.setdefault("PYOPENGL_PLATFORM", "egl")
from gi.repository import Gdk, GLib
from OpenGL import GL

# The crystal has no file: the graphics card computes its 36 corners, three for each
# side.
VERTEX = """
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
    return vec3(point.x, 0.94 * point.y - 0.34 * point.z,
        0.34 * point.y + 0.94 * point.z);
}

void main() {
    int side = gl_VertexID / 3;
    int upper = side < 6 ? 1 : 0;
    // Against the clock, seen from outside.
    vec3 points[3] = vec3[3](vec3(0.0, upper == 1 ? 1.1 : -1.1, 0.0),
        corner(side + upper), corner(side + 1 - upper));
    normal = cross(points[1] - points[0], points[2] - points[0]);
    normal = turned(normalize(normal));
    place = turned(points[gl_VertexID % 3]) - vec3(0.0, 0.0, 4.0);
    gl_Position = vec4(fit * 3.0 * place.xy, -0.5 * place.z, -place.z);
}"""

FRAGMENT = """
uniform vec3 color;
flat in vec3 normal;
in vec3 place;
out vec4 pixel;

void main() {
    vec3 light = normalize(vec3(-0.5, 0.7, 0.8));
    float shade = 0.4 + 0.6 * max(dot(normal, light), 0.0);
    float shine = pow(max(dot(reflect(-light, normal), normalize(-place)), 0.0), 12.0);
    pixel = vec4(min(color * shade + 0.35 * shine, 1.0), 1.0);
}"""

_STYLE = Gtk.CssProvider()
_STYLE.load_from_string(
    """.crystal:focus-visible { outline: 2px solid alpha(currentColor, 0.5);
    outline-offset: 3px; }"""
)


class Solid:
    """``on_turn`` is called when it has been turned, by the user or by itself."""

    def __init__(self, name: str, on_turn: Callable[[float], None]) -> None:
        self.widget = Gtk.GLArea(focusable=True, accessible_role=Gtk.AccessibleRole.IMG)
        self.widget.update_property([Gtk.AccessibleProperty.LABEL], [name])
        self._on_turn = on_turn
        # In degrees.
        self._angle = 0.0
        self._color = (0.0, 0.0, 0.0)
        self._turns = self._is_ticking = False
        self._last_picture = 0
        self._dragged = 0.0
        self._size = (0, 0)
        self.widget.connect("realize", self._realize)
        self.widget.connect("unrealize", self._unrealize)
        self.widget.connect("render", self._render)
        self.widget.connect("map", lambda _: self._go_on())
        self._take_input()
        # GTK draws the line around it, as the guide on controls of one's own explains.
        self.widget.add_css_class("crystal")
        Gtk.StyleContext.add_provider_for_display(
            self.widget.get_display(), _STYLE, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )

    def show(self, angle: float) -> None:
        self._angle = angle
        self.widget.queue_render()

    def paint(self, red: float, green: float, blue: float) -> None:
        self._color = (red, green, blue)
        self.widget.queue_render()

    def turn(self, on: bool) -> None:
        self._turns = on
        self._go_on()

    # snippet: device
    def _realize(self, area: Gtk.GLArea) -> None:
        """GTK makes the context once the widget has a window, and takes it away when it
        leaves that. It may get another one, so everything is made here."""
        area.make_current()
        # Without a context GTK shows the reason in the place of the picture.
        if area.get_error():
            return
        # The same language has two names.
        header = "#version 150 core"
        if area.get_api() == Gdk.GLAPI.GLES:
            header = "#version 300 es\nprecision highp float;"
        self._program = GL.glCreateProgram()
        for kind, code in (
            (GL.GL_VERTEX_SHADER, VERTEX),
            (GL.GL_FRAGMENT_SHADER, FRAGMENT),
        ):
            shader = GL.glCreateShader(kind)
            GL.glShaderSource(shader, header + code)
            GL.glCompileShader(shader)
            GL.glAttachShader(self._program, shader)
            GL.glDeleteShader(shader)
        GL.glLinkProgram(self._program)
        if not GL.glGetProgramiv(self._program, GL.GL_LINK_STATUS):
            raise RuntimeError(GL.glGetProgramInfoLog(self._program))
        # Without one, OpenGL draws nothing, even if there is nothing in it.
        self._vertices = GL.glGenVertexArrays(1)
        self._frame = GL.glGenFramebuffers(1)
        self._samples = GL.glGenRenderbuffers(1)
        self._size = (0, 0)

    def _unrealize(self, area: Gtk.GLArea) -> None:
        area.make_current()
        if area.get_error():
            return
        GL.glDeleteProgram(self._program)
        GL.glDeleteVertexArrays(1, [self._vertices])
        GL.glDeleteFramebuffers(1, [self._frame])
        GL.glDeleteRenderbuffers(1, [self._samples])

    # end: device

    # snippet: drawing
    def _render(self, area: Gtk.GLArea, _context: Gdk.GLContext) -> bool:
        """GTK asks for a picture also when the size or the scale of the screen is
        another one."""
        # The size of the widget is in logical pixels.
        scale = area.get_scale_factor()
        size = (area.get_width() * scale, area.get_height() * scale)
        # The picture of GTK has one sample for each pixel. For smooth edges this goes
        # into another one first, which has four.
        target = GL.glGetIntegerv(GL.GL_DRAW_FRAMEBUFFER_BINDING)
        GL.glBindFramebuffer(GL.GL_FRAMEBUFFER, self._frame)
        if self._size != size:
            kind = GL.GL_RENDERBUFFER
            GL.glBindRenderbuffer(kind, self._samples)
            GL.glRenderbufferStorageMultisample(kind, 4, GL.GL_RGBA8, *size)
            GL.glFramebufferRenderbuffer(
                GL.GL_FRAMEBUFFER, GL.GL_COLOR_ATTACHMENT0, kind, self._samples
            )
            self._size = size
        self._draw(*size)
        GL.glBindFramebuffer(GL.GL_DRAW_FRAMEBUFFER, target)
        GL.glBlitFramebuffer(
            0, 0, *size, 0, 0, *size, GL.GL_COLOR_BUFFER_BIT, GL.GL_NEAREST
        )
        GL.glBindFramebuffer(GL.GL_FRAMEBUFFER, target)
        return True

    # end: drawing

    # snippet: drawing
    def _draw(self, width: int, height: int) -> None:
        smaller = min(width, height)
        GL.glViewport(0, 0, width, height)
        # Nothing: the window is seen around the crystal, light or dark.
        GL.glClearColor(0, 0, 0, 0)
        GL.glClear(GL.GL_COLOR_BUFFER_BIT)
        # A body without dents needs no more to hide its back. Others need the depth.
        GL.glEnable(GL.GL_CULL_FACE)
        GL.glUseProgram(self._program)
        place = GL.glGetUniformLocation(self._program, "fit")
        GL.glUniform2f(place, smaller / width, smaller / height)
        GL.glUniform1f(GL.glGetUniformLocation(self._program, "angle"), self._angle)
        GL.glUniform3f(GL.glGetUniformLocation(self._program, "color"), *self._color)
        GL.glBindVertexArray(self._vertices)
        GL.glDrawArrays(GL.GL_TRIANGLES, 0, 36)
        GL.glBindVertexArray(0)

    # end: drawing

    # snippet: frames
    def _go_on(self) -> None:
        """Asks GTK for its clock while the crystal turns and is seen."""
        if self._turns and self.widget.get_mapped() and not self._is_ticking:
            self._is_ticking = True
            self._last_picture = 0
            self.widget.add_tick_callback(self._tick)

    def _tick(self, area: Gtk.GLArea, clock: Gdk.FrameClock) -> bool:
        # "map" starts it again.
        self._is_ticking = self._turns and area.get_mapped()
        if not self._is_ticking:
            return GLib.SOURCE_REMOVE
        now = clock.get_frame_time()
        seconds = (now - (self._last_picture or now)) / 1e6
        self._last_picture = now
        self._turn_by(30 * seconds)
        return GLib.SOURCE_CONTINUE

    def _turn_by(self, degrees: float) -> None:
        """Shows it, and then tells the application, whose state follows."""
        self.show((self._angle + degrees) % 360)
        self._on_turn(self._angle)

    # end: frames

    def _take_input(self) -> None:
        drag = Gtk.GestureDrag()
        drag.connect("drag-begin", self._begin_drag)
        drag.connect("drag-update", self._update_drag)
        self.widget.add_controller(drag)
        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", self._press_key)
        self.widget.add_controller(keys)

    def _begin_drag(self, *_: object) -> None:
        self._dragged = 0.0
        self.widget.grab_focus()

    def _update_drag(self, _drag: Gtk.GestureDrag, x: float, _y: float) -> None:
        moved, self._dragged = x - self._dragged, x
        self._turn_by(moved / 2)

    def _press_key(
        self, _keys: object, key: int, _code: int, held: Gdk.ModifierType
    ) -> bool:
        if held & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK):
            return False
        if key not in (Gdk.KEY_Left, Gdk.KEY_Right):
            return False
        self._turn_by(-5 if key == Gdk.KEY_Left else 5)
        return True
