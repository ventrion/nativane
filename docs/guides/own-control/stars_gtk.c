//go:build linux

// The rating on Linux: a widget of GTK4.

#include <gtk/gtk.h>
#include <math.h>

#include "stars.h"

// snippet: widget
G_DECLARE_FINAL_TYPE(OwnStars, own_stars, OWN, STARS, GtkWidget)

struct _OwnStars {
    GtkWidget parent;
    int value;
    // How many stars are filled just now, while that changes.
    double filled;
    gboolean is_filling;
    gint64 last_picture;
    void (*on_change)(void *data, int value);
    void *data;
    void (*free_data)(void *data);
};

static void use_range(GtkAccessibleRangeInterface *range);
G_DEFINE_FINAL_TYPE_WITH_CODE(OwnStars, own_stars, GTK_TYPE_WIDGET,
    G_IMPLEMENT_INTERFACE(GTK_TYPE_ACCESSIBLE_RANGE, use_range))

static void draw(GtkSnapshot *snapshot, const GdkRGBA *color, double filled);

static void measure(GtkWidget *widget, GtkOrientation orientation, int for_size, int *minimum,
    int *natural, int *minimum_baseline, int *natural_baseline)
{
    (void)widget, (void)for_size;
    *minimum = *natural = orientation == GTK_ORIENTATION_HORIZONTAL ? 5 * 28 - 4 : 24;
    *minimum_baseline = *natural_baseline = -1;
}

static void snapshot(GtkWidget *widget, GtkSnapshot *snapshot)
{
    GdkRGBA color;
    gtk_widget_get_color(widget, &color);
    draw(snapshot, &color, OWN_STARS(widget)->filled);
}

static void finalize(GObject *object)
{
    OwnStars *self = OWN_STARS(object);
    self->free_data(self->data);
    G_OBJECT_CLASS(own_stars_parent_class)->finalize(object);
}

static void own_stars_class_init(OwnStarsClass *class)
{
    G_OBJECT_CLASS(class)->finalize = finalize;
    GTK_WIDGET_CLASS(class)->measure = measure;
    GTK_WIDGET_CLASS(class)->snapshot = snapshot;
    gtk_widget_class_set_css_name(GTK_WIDGET_CLASS(class), "own-stars");
    gtk_widget_class_set_accessible_role(GTK_WIDGET_CLASS(class), GTK_ACCESSIBLE_ROLE_SLIDER);
}
// end: widget

// snippet: animation
// Fills the stars one after the other, each in 40 ms. The time is that of the picture, so it
// takes as long on every screen, and nothing runs once `value` is reached.
static gboolean fill_more(GtkWidget *widget, GdkFrameClock *clock, gpointer data)
{
    (void)data;
    OwnStars *self = OWN_STARS(widget);
    gint64 now = gdk_frame_clock_get_frame_time(clock);
    double step = self->last_picture ? (double)(now - self->last_picture) / 40000.0 : 0;
    double rest = self->value - self->filled;
    self->last_picture = now;
    // Exactly the value at the end, which a sum would miss by a hair.
    self->filled = self->value - (rest - CLAMP(rest, -step, step));
    self->is_filling = fabs(rest) > step;
    gtk_widget_queue_draw(widget);
    return self->is_filling ? G_SOURCE_CONTINUE : G_SOURCE_REMOVE;
}

static void fill(OwnStars *self)
{
    GtkWidget *widget = GTK_WIDGET(self);
    gboolean is_animated;
    g_object_get(gtk_widget_get_settings(widget), "gtk-enable-animations", &is_animated, NULL);
    // Not before it is seen, and not if the user has switched animations off.
    if (!is_animated || !gtk_widget_get_mapped(widget)) {
        self->filled = self->value;
        gtk_widget_queue_draw(widget);
    } else if (!self->is_filling) {
        self->is_filling = TRUE;
        self->last_picture = 0;
        gtk_widget_add_tick_callback(widget, fill_more, NULL, NULL);
    }
}
// end: animation

// snippet: value
void stars_show(void *stars, int value)
{
    OwnStars *self = OWN_STARS(stars);
    self->value = value;
    char *text = g_strdup_printf("%d of 5", value);
    gtk_accessible_update_property(GTK_ACCESSIBLE(self), GTK_ACCESSIBLE_PROPERTY_VALUE_NOW,
        (double)value, GTK_ACCESSIBLE_PROPERTY_VALUE_TEXT, text, -1);
    g_free(text);
    fill(self);
}

// The user wants this value.
static void choose(OwnStars *self, int wanted)
{
    wanted = CLAMP(wanted, 0, 5);
    if (wanted == self->value)
        return;
    stars_show(self, wanted);
    self->on_change(self->data, wanted);
}

// GTK takes the input from what is in a host that is disabled, but tells screen readers only
// of the widget itself.
void stars_enable(void *stars, int is_enabled)
{
    gtk_widget_set_sensitive(stars, is_enabled);
}
// end: value

// snippet: input
static void pressed(GtkGestureClick *click, int count, double x, double y, gpointer data)
{
    (void)click, (void)count, (void)y;
    gtk_widget_grab_focus(data);
    choose(data, (int)(x / 28) + 1);
}

static gboolean key_pressed(GtkEventControllerKey *keys, guint key, guint code,
    GdkModifierType held, gpointer data)
{
    (void)keys, (void)code;
    OwnStars *self = data;
    gunichar digit = gdk_keyval_to_unicode(key);
    // The shortcuts are for others.
    if (held & (GDK_CONTROL_MASK | GDK_ALT_MASK))
        return GDK_EVENT_PROPAGATE;
    if (key == GDK_KEY_Left || key == GDK_KEY_Down)
        choose(self, self->value - 1);
    else if (key == GDK_KEY_Right || key == GDK_KEY_Up)
        choose(self, self->value + 1);
    else if (key == GDK_KEY_Home)
        choose(self, 0);
    else if (key == GDK_KEY_End)
        choose(self, 5);
    else if (digit >= '0' && digit <= '5')
        choose(self, (int)digit - '0');
    else // And so is Tab.
        return GDK_EVENT_PROPAGATE;
    return GDK_EVENT_STOP;
}

static void take_input(OwnStars *self)
{
    gtk_widget_set_focusable(GTK_WIDGET(self), TRUE);
    GtkGesture *click = gtk_gesture_click_new();
    g_signal_connect(click, "pressed", G_CALLBACK(pressed), self);
    gtk_widget_add_controller(GTK_WIDGET(self), GTK_EVENT_CONTROLLER(click));
    GtkEventController *keys = gtk_event_controller_key_new();
    g_signal_connect(keys, "key-pressed", G_CALLBACK(key_pressed), self);
    gtk_widget_add_controller(GTK_WIDGET(self), keys);
}
// end: input

// snippet: names
// The role is in `own_stars_class_init`. The value follows in `stars_show`.
static void set_name(OwnStars *self, const char *name)
{
    gtk_accessible_update_property(GTK_ACCESSIBLE(self), GTK_ACCESSIBLE_PROPERTY_LABEL, name,
        GTK_ACCESSIBLE_PROPERTY_VALUE_MIN, 0.0, GTK_ACCESSIBLE_PROPERTY_VALUE_MAX, 5.0, -1);
}

// A screen reader can set the value, too.
static gboolean set_current_value(GtkAccessibleRange *range, double value)
{
    choose(OWN_STARS(range), (int)round(value));
    return TRUE;
}

static void use_range(GtkAccessibleRangeInterface *range)
{
    range->set_current_value = set_current_value;
}
// end: names

// snippet: drawing
// Draws five stars of 24 by 24, 28 from one to the next, in logical pixels: GTK brings them
// to the scale of the screen.
static void draw(GtkSnapshot *snapshot, const GdkRGBA *color, double filled)
{
    GskStroke *line = gsk_stroke_new(1.5f);
    gsk_stroke_set_line_join(line, GSK_LINE_JOIN_ROUND);
    for (int star = 0; star < 5; star++) {
        GskPathBuilder *builder = gsk_path_builder_new();
        for (int corner = 0; corner < 10; corner++) {
            // The first one is at the top, and each second one further inside.
            double angle = (corner * 36 - 90) * G_PI / 180, radius = corner % 2 ? 4.8 : 10.5;
            float x = (float)(28 * star + 12 + radius * cos(angle));
            float y = (float)(12.6 + radius * sin(angle));
            if (corner == 0)
                gsk_path_builder_move_to(builder, x, y);
            else
                gsk_path_builder_line_to(builder, x, y);
        }
        gsk_path_builder_close(builder);
        GskPath *path = gsk_path_builder_free_to_path(builder);
        // One that is just being filled is seen through.
        GdkRGBA inside = *color;
        inside.alpha *= (float)CLAMP(filled - star, 0, 1);
        gtk_snapshot_append_fill(snapshot, path, GSK_FILL_RULE_WINDING, &inside);
        gtk_snapshot_append_stroke(snapshot, path, line, color);
        gsk_path_unref(path);
    }
    gsk_stroke_free(line);
}
// end: drawing

// snippet: colors
// The colours are those of the theme, also when it changes, because GTK gives them to the
// widget by its name in CSS. It draws the outline by itself.
static void follow_the_theme(GdkDisplay *display)
{
    static GtkCssProvider *style;
    if (style == NULL) {
        style = gtk_css_provider_new();
        // Nearer to the text, so that it is light enough where the theme is dark.
        gtk_css_provider_load_from_string(style,
            "own-stars { color: mix(@theme_selected_bg_color, @theme_fg_color, 0.3); }"
            "own-stars:disabled { color: @insensitive_fg_color; }"
            "own-stars:focus-visible { outline: 2px solid alpha(currentColor, 0.5);"
            "    outline-offset: 3px; border-radius: 4px; }");
    }
    // Without effect for one that is there already.
    gtk_style_context_add_provider_for_display(
        display, GTK_STYLE_PROVIDER(style), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
}
// end: colors

static void own_stars_init(OwnStars *self)
{
    follow_the_theme(gtk_widget_get_display(GTK_WIDGET(self)));
    take_input(self);
}

void *stars_new(const char *name, void (*on_change)(void *data, int value), void *data,
    void (*free_data)(void *data))
{
    OwnStars *self = g_object_new(own_stars_get_type(), NULL);
    self->on_change = on_change;
    self->data = data;
    self->free_data = free_data;
    set_name(self, name);
    return self;
}
