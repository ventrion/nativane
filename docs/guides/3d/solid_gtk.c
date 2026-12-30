//go:build linux

// The crystal on Linux: OpenGL in a GtkGLArea.

#include <epoxy/gl.h>
#include <gtk/gtk.h>
#include <math.h>

#include "solid.h"

// The crystal has no file: the graphics card computes its 36 corners, three for each side.
static const char vertex_code[] =
    "uniform vec2 fit;\n"
    "uniform float angle;\n"
    "flat out vec3 normal;\n"
    "out vec3 place;\n"
    "vec3 corner(int side) {\n"
    "    float at = radians(60.0 * float(side));\n"
    "    return vec3(0.75 * cos(at), 0.0, 0.75 * sin(at));\n"
    "}\n"
    "vec3 turned(vec3 point) {\n"
    "    vec2 a = vec2(cos(radians(angle)), sin(radians(angle)));\n"
    "    point.xz = vec2(a.x * point.x + a.y * point.z, a.x * point.z - a.y * point.x);\n"
    // It leans to us, so that one sees it from above.
    "    return vec3(point.x, 0.94 * point.y - 0.34 * point.z,\n"
    "        0.34 * point.y + 0.94 * point.z);\n"
    "}\n"
    "void main() {\n"
    "    int side = gl_VertexID / 3;\n"
    "    int upper = side < 6 ? 1 : 0;\n"
    // Against the clock, seen from outside.
    "    vec3 points[3] = vec3[3](vec3(0.0, upper == 1 ? 1.1 : -1.1, 0.0),\n"
    "        corner(side + upper), corner(side + 1 - upper));\n"
    "    normal = turned(normalize(cross(points[1] - points[0], points[2] - points[0])));\n"
    "    place = turned(points[gl_VertexID % 3]) - vec3(0.0, 0.0, 4.0);\n"
    "    gl_Position = vec4(fit * 3.0 * place.xy, -0.5 * place.z, -place.z);\n"
    "}\n";

static const char fragment_code[] =
    "uniform vec3 color;\n"
    "flat in vec3 normal;\n"
    "in vec3 place;\n"
    "out vec4 pixel;\n"
    "void main() {\n"
    "    vec3 light = normalize(vec3(-0.5, 0.7, 0.8));\n"
    "    float shade = 0.4 + 0.6 * max(dot(normal, light), 0.0);\n"
    "    float shine = pow(max(dot(reflect(-light, normal), normalize(-place)), 0.0), 12.0);\n"
    "    pixel = vec4(min(color * shade + 0.35 * shine, 1.0), 1.0);\n"
    "}\n";

typedef struct {
    GtkGLArea *area;
    double angle;
    float color[3];
    gboolean turns, is_ticking;
    gint64 last_picture;
    double dragged;
    // What there is in the context, while there is one.
    GLuint program, vertices, frame, samples;
    int size[2];
    void (*on_turn)(void *data, double angle);
    void *data;
    void (*free_data)(void *data);
} Own;

static Own *own_of(gpointer solid) { return g_object_get_data(G_OBJECT(solid), "own"); }

// Shows it, and then tells the application, whose state follows.
static void turn_by(Own *own, double degrees)
{
    double angle = fmod(own->angle + degrees, 360);
    own->angle = angle < 0 ? angle + 360 : angle;
    gtk_gl_area_queue_render(own->area);
    own->on_turn(own->data, own->angle);
}

// snippet: device
static GLuint compile(GLenum kind, const char *code, GError **error)
{
    // The same language has two names.
    const char *header = epoxy_is_desktop_gl() ? "#version 150 core\n"
                                               : "#version 300 es\nprecision highp float;\n";
    const char *parts[] = { header, code };
    GLuint shader = glCreateShader(kind);
    GLint is_good = 0;
    char reason[1000] = "";
    glShaderSource(shader, 2, parts, NULL);
    glCompileShader(shader);
    glGetShaderiv(shader, GL_COMPILE_STATUS, &is_good);
    if (!is_good && *error == NULL) {
        glGetShaderInfoLog(shader, sizeof reason, NULL, reason);
        g_set_error_literal(error, GDK_GL_ERROR, GDK_GL_ERROR_COMPILATION_FAILED, reason);
    }
    return shader;
}

// GTK makes the context once the widget has a window, and takes it away when it leaves that.
// It may get another one, so everything is made in `realize`.
static void realize(GtkGLArea *area, Own *own)
{
    GError *error = NULL;
    GLuint vertex, fragment;
    gtk_gl_area_make_current(area);
    // Without a context GTK shows the reason in the place of the picture.
    if (gtk_gl_area_get_error(area) != NULL)
        return;
    vertex = compile(GL_VERTEX_SHADER, vertex_code, &error);
    fragment = compile(GL_FRAGMENT_SHADER, fragment_code, &error);
    own->program = glCreateProgram();
    glAttachShader(own->program, vertex);
    glAttachShader(own->program, fragment);
    glLinkProgram(own->program);
    glDeleteShader(vertex);
    glDeleteShader(fragment);
    // Without one, OpenGL draws nothing, even if there is nothing in it.
    glGenVertexArrays(1, &own->vertices);
    glGenFramebuffers(1, &own->frame);
    glGenRenderbuffers(1, &own->samples);
    own->size[0] = own->size[1] = 0;
    if (error != NULL)
        gtk_gl_area_set_error(area, error);
    g_clear_error(&error);
}

static void unrealize(GtkGLArea *area, Own *own)
{
    gtk_gl_area_make_current(area);
    if (gtk_gl_area_get_error(area) != NULL)
        return;
    glDeleteProgram(own->program);
    glDeleteVertexArrays(1, &own->vertices);
    glDeleteFramebuffers(1, &own->frame);
    glDeleteRenderbuffers(1, &own->samples);
}
// end: device

// snippet: drawing
static void draw(Own *own, int width, int height)
{
    float smaller = (float)MIN(width, height);
    glViewport(0, 0, width, height);
    // Nothing: the window is seen around the crystal, light or dark.
    glClearColor(0, 0, 0, 0);
    glClear(GL_COLOR_BUFFER_BIT);
    // A body without dents needs no more to hide its back. Others need the depth.
    glEnable(GL_CULL_FACE);
    glUseProgram(own->program);
    glUniform2f(glGetUniformLocation(own->program, "fit"), smaller / (float)width,
        smaller / (float)height);
    glUniform1f(glGetUniformLocation(own->program, "angle"), (float)own->angle);
    glUniform3fv(glGetUniformLocation(own->program, "color"), 1, own->color);
    glBindVertexArray(own->vertices);
    glDrawArrays(GL_TRIANGLES, 0, 36);
    glBindVertexArray(0);
}
// end: drawing

// snippet: drawing
// GTK asks for a picture also when the size or the scale of the screen is another one.
static gboolean render(GtkGLArea *area, GdkGLContext *context, Own *own)
{
    // The size of the widget is in logical pixels.
    int scale = gtk_widget_get_scale_factor(GTK_WIDGET(area));
    int width = gtk_widget_get_width(GTK_WIDGET(area)) * scale;
    int height = gtk_widget_get_height(GTK_WIDGET(area)) * scale;
    GLint target;
    (void)context;
    // The picture of GTK has one sample for each pixel. For smooth edges this goes into
    // another one first, which has four.
    glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &target);
    glBindFramebuffer(GL_FRAMEBUFFER, own->frame);
    if (own->size[0] != width || own->size[1] != height) {
        glBindRenderbuffer(GL_RENDERBUFFER, own->samples);
        glRenderbufferStorageMultisample(GL_RENDERBUFFER, 4, GL_RGBA8, width, height);
        glFramebufferRenderbuffer(
            GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, own->samples);
        own->size[0] = width, own->size[1] = height;
    }
    draw(own, width, height);
    glBindFramebuffer(GL_DRAW_FRAMEBUFFER, (GLuint)target);
    glBlitFramebuffer(
        0, 0, width, height, 0, 0, width, height, GL_COLOR_BUFFER_BIT, GL_NEAREST);
    glBindFramebuffer(GL_FRAMEBUFFER, (GLuint)target);
    return TRUE;
}
// end: drawing

// snippet: frames
static gboolean tick(GtkWidget *area, GdkFrameClock *clock, gpointer data)
{
    Own *own = data;
    gint64 now = gdk_frame_clock_get_frame_time(clock);
    double seconds = own->last_picture == 0 ? 0 : (double)(now - own->last_picture) / 1e6;
    // `map` starts it again.
    own->is_ticking = own->turns && gtk_widget_get_mapped(area);
    own->last_picture = now;
    if (!own->is_ticking)
        return G_SOURCE_REMOVE;
    turn_by(own, 30 * seconds);
    return G_SOURCE_CONTINUE;
}

// Asks GTK for its clock while the crystal turns and is seen.
static void go_on(GtkWidget *area, Own *own)
{
    if (!own->turns || own->is_ticking || !gtk_widget_get_mapped(area))
        return;
    own->is_ticking = TRUE;
    own->last_picture = 0;
    gtk_widget_add_tick_callback(area, tick, own, NULL);
}
// end: frames

static void begin_drag(GtkGestureDrag *drag, double x, double y, Own *own)
{
    (void)drag, (void)x, (void)y;
    own->dragged = 0;
    gtk_widget_grab_focus(GTK_WIDGET(own->area));
}

static void update_drag(GtkGestureDrag *drag, double x, double y, Own *own)
{
    double moved = x - own->dragged;
    (void)drag, (void)y;
    own->dragged = x;
    turn_by(own, moved / 2);
}

static gboolean press_key(
    GtkEventControllerKey *keys, guint key, guint code, GdkModifierType held, Own *own)
{
    (void)keys, (void)code;
    if ((held & (GDK_CONTROL_MASK | GDK_ALT_MASK)) || (key != GDK_KEY_Left && key != GDK_KEY_Right))
        return FALSE;
    turn_by(own, key == GDK_KEY_Left ? -5 : 5);
    return TRUE;
}

// GTK draws the line around it, as the guide on controls of one's own explains.
static void show_the_focus(GtkWidget *area)
{
    static GtkCssProvider *style;
    if (style == NULL) {
        style = gtk_css_provider_new();
        gtk_css_provider_load_from_string(style,
            ".crystal:focus-visible { outline: 2px solid alpha(currentColor, 0.5);"
            " outline-offset: 3px; }");
    }
    gtk_widget_add_css_class(area, "crystal");
    gtk_style_context_add_provider_for_display(gtk_widget_get_display(area),
        GTK_STYLE_PROVIDER(style), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
}

static void free_own(gpointer data)
{
    Own *own = data;
    own->free_data(own->data);
    g_free(own);
}

void *solid_new(const char *name, void (*on_turn)(void *data, double angle), void *data,
    void (*free_data)(void *data))
{
    GtkWidget *area
        = g_object_new(GTK_TYPE_GL_AREA, "accessible-role", GTK_ACCESSIBLE_ROLE_IMG, NULL);
    GtkGesture *drag = gtk_gesture_drag_new();
    GtkEventController *keys = gtk_event_controller_key_new();
    Own *own = g_new0(Own, 1);
    own->area = GTK_GL_AREA(area);
    own->on_turn = on_turn, own->data = data, own->free_data = free_data;
    g_object_set_data_full(G_OBJECT(area), "own", own, free_own);
    gtk_widget_set_focusable(area, TRUE);
    show_the_focus(area);
    gtk_accessible_update_property(
        GTK_ACCESSIBLE(area), GTK_ACCESSIBLE_PROPERTY_LABEL, name, -1);
    g_signal_connect(area, "realize", G_CALLBACK(realize), own);
    g_signal_connect(area, "unrealize", G_CALLBACK(unrealize), own);
    g_signal_connect(area, "render", G_CALLBACK(render), own);
    g_signal_connect(area, "map", G_CALLBACK(go_on), own);
    g_signal_connect(drag, "drag-begin", G_CALLBACK(begin_drag), own);
    g_signal_connect(drag, "drag-update", G_CALLBACK(update_drag), own);
    g_signal_connect(keys, "key-pressed", G_CALLBACK(press_key), own);
    gtk_widget_add_controller(area, GTK_EVENT_CONTROLLER(drag));
    gtk_widget_add_controller(area, keys);
    return area;
}

void solid_show(void *solid, double angle)
{
    own_of(solid)->angle = angle;
    gtk_gl_area_queue_render(solid);
}

void solid_paint(void *solid, float red, float green, float blue)
{
    Own *own = own_of(solid);
    own->color[0] = red, own->color[1] = green, own->color[2] = blue;
    gtk_gl_area_queue_render(solid);
}

void solid_turn(void *solid, int is_on)
{
    own_of(solid)->turns = is_on;
    go_on(solid, own_of(solid));
}
