#include <cairo.h>
#include <math.h>
#include <pango/pangocairo.h>

static const double tau = 6.283185307179586;

struct fact {
    const char *title;
    const char *detail;
};

static const struct fact facts[] = {
    {"Le poulpe a trois cœurs.", "Deux irriguent les branchies.\nLe troisième irrigue le reste du corps."},
    {"Le wombat fait des cubes.", "Son intestin façonne ses crottes\nen petits cubes."},
    {"Les papillons goûtent\navec leurs pattes.", "Des récepteurs leur permettent de goûter\nune feuille en se posant dessus."},
    {"Vénus prend son temps.", "Un tour sur elle-même dure plus longtemps\nqu’un tour autour du Soleil."},
    {"La loutre de mer\na des poches.", "Elle y garde parfois une pierre pour\nouvrir des coquillages."},
    {"Le requin est plus\nancien que l’arbre.", "Les premiers requins ont vécu avant\nl’apparition des premiers arbres."},
};

static void ink(cairo_t *cr, unsigned color, double alpha)
{
    cairo_set_source_rgba(cr, (color >> 16) / 255.0,
                         ((color >> 8) & 255) / 255.0,
                         (color & 255) / 255.0, alpha);
}

static void stop(cairo_pattern_t *gradient, double at, unsigned color, double alpha)
{
    cairo_pattern_add_color_stop_rgba(gradient, at, (color >> 16) / 255.0,
                                      ((color >> 8) & 255) / 255.0,
                                      (color & 255) / 255.0, alpha);
}

static void disc(cairo_t *cr, double x, double y, double radius, unsigned color,
                 double alpha)
{
    cairo_new_sub_path(cr);
    cairo_arc(cr, x, y, radius, 0, tau);
    ink(cr, color, alpha);
    cairo_fill(cr);
}

static void oval(cairo_t *cr, double x, double y, double rx, double ry,
                 unsigned color, double alpha)
{
    cairo_save(cr);
    cairo_translate(cr, x, y);
    cairo_scale(cr, rx, ry);
    disc(cr, 0, 0, 1, color, alpha);
    cairo_restore(cr);
}

static void glow(cairo_t *cr, double x, double y, double rx, double ry,
                 unsigned color, double alpha)
{
    cairo_save(cr);
    cairo_translate(cr, x, y);
    cairo_scale(cr, rx, ry);
    cairo_pattern_t *gradient = cairo_pattern_create_radial(0, 0, 0, 0, 0, 1);
    stop(gradient, 0, color, alpha);
    stop(gradient, 0.53, color, alpha * 0.42);
    stop(gradient, 1, color, 0);
    cairo_new_sub_path(cr);
    cairo_arc(cr, 0, 0, 1, 0, tau);
    cairo_set_source(cr, gradient);
    cairo_fill(cr);
    cairo_pattern_destroy(gradient);
    cairo_restore(cr);
}

static void sparkle(cairo_t *cr, double x, double y, double size, double alpha)
{
    cairo_save(cr);
    cairo_translate(cr, x, y);
    cairo_scale(cr, size, size);
    cairo_move_to(cr, 0, -1);
    cairo_curve_to(cr, .12, -.22, .22, -.12, .8, 0);
    cairo_curve_to(cr, .22, .12, .12, .22, 0, 1);
    cairo_curve_to(cr, -.12, .22, -.22, .12, -.8, 0);
    cairo_curve_to(cr, -.22, -.12, -.12, -.22, 0, -1);
    ink(cr, 0xc3eeff, alpha);
    cairo_fill(cr);
    cairo_restore(cr);
}

static void draw_trail(cairo_t *cr, double phase)
{
    cairo_pattern_t *gradient = cairo_pattern_create_linear(-440, 0, -135, 0);
    stop(gradient, 0, 0x7ccaff, 0);
    stop(gradient, 0.34, 0x7ccaff, .28);
    stop(gradient, 1, 0xb7e8ff, .43);
    const double dashes[] = {1, 7};
    cairo_save(cr);
    cairo_set_source(cr, gradient);
    cairo_set_line_width(cr, 1.8);
    cairo_set_dash(cr, dashes, 2, -phase * 24 / tau);
    cairo_move_to(cr, -439, 38);
    cairo_curve_to(cr, -396, 95, -314, 106, -237, 80);
    cairo_curve_to(cr, -163, 55, -123, 8, -124, -38);
    cairo_stroke(cr);
    cairo_restore(cr);
    cairo_pattern_destroy(gradient);

    sparkle(cr, -398, -9, 9, .56 + .23 * sin(phase));
    sparkle(cr, -281, -90, 6, .48 + .26 * cos(phase));
    sparkle(cr, -155, 45, 10, .57 + .22 * sin(phase + 2.4));
    sparkle(cr, -102, -75, 7, .61 + .26 * cos(phase + 1.2));
    disc(cr, -417, 45, 2.1, 0x99dbff, .60);
    disc(cr, -370, -42, 2.0, 0x99dbff, .48);
    disc(cr, -133, 14, 1.8, 0x99dbff, .61);
}

static void draw_plane(cairo_t *cr, double x, double y, double angle)
{
    cairo_save(cr);
    cairo_translate(cr, x, y);
    cairo_rotate(cr, angle);
    glow(cr, 0, 0, 88, 63, 0x31aaff, .32);

    cairo_move_to(cr, -56, -10);
    cairo_line_to(cr, 58, -28);
    cairo_line_to(cr, -10, 40);
    cairo_line_to(cr, -21, 14);
    cairo_close_path(cr);
    cairo_pattern_t *paper = cairo_pattern_create_linear(-16, -24, 4, 38);
    stop(paper, 0, 0xc6f5ff, 1);
    stop(paper, .47, 0x55caff, 1);
    stop(paper, 1, 0x2679ee, 1);
    cairo_set_source(cr, paper);
    cairo_fill_preserve(cr);
    cairo_pattern_destroy(paper);
    cairo_set_line_width(cr, 1.2);
    ink(cr, 0xb6edff, .8);
    cairo_stroke(cr);

    cairo_move_to(cr, -31, 31);
    cairo_line_to(cr, -33, 5);
    cairo_line_to(cr, 58, -28);
    cairo_line_to(cr, -17, 18);
    cairo_close_path(cr);
    ink(cr, 0x2d8be9, 1);
    cairo_fill(cr);
    cairo_move_to(cr, -31, 31);
    cairo_line_to(cr, -17, 18);
    cairo_line_to(cr, -14, 25);
    cairo_close_path(cr);
    ink(cr, 0x1d54b1, 1);
    cairo_fill(cr);

    cairo_move_to(cr, -33, 5);
    cairo_line_to(cr, 56, -27);
    ink(cr, 0xe7fbff, .80);
    cairo_stroke(cr);
    cairo_restore(cr);
}

static void edge(cairo_t *cr, double width, unsigned color, double alpha)
{
    cairo_set_line_width(cr, width);
    ink(cr, color, alpha);
    cairo_stroke(cr);
}

static void draw_paw(cairo_t *cr, double x, double y, double angle, unsigned color)
{
    cairo_save(cr);
    cairo_translate(cr, x, y);
    cairo_rotate(cr, angle);
    oval(cr, 11, 0, 23, 12, color, 1);
    cairo_move_to(cr, 24, 5);
    cairo_line_to(cr, 29, 7);
    cairo_move_to(cr, 28, 1);
    cairo_line_to(cr, 32, 3);
    edge(cr, 1.2, 0x6786ab, .46);
    cairo_restore(cr);
}

static void draw_head(cairo_t *cr, double blink)
{
    cairo_move_to(cr, -40, 4);
    cairo_curve_to(cr, -46, -9, -49, -30, -46, -48);
    cairo_curve_to(cr, -41, -52, -24, -45, -12, -32);
    cairo_curve_to(cr, -2, -36, 10, -37, 19, -35);
    cairo_curve_to(cr, 31, -48, 46, -53, 49, -49);
    cairo_curve_to(cr, 51, -38, 45, -14, 43, -9);
    cairo_curve_to(cr, 51, 2, 51, 15, 44, 24);
    cairo_curve_to(cr, 30, 42, -7, 45, -29, 33);
    cairo_curve_to(cr, -44, 26, -48, 14, -40, 4);
    cairo_close_path(cr);
    cairo_pattern_t *fur = cairo_pattern_create_linear(0, -42, 0, 42);
    stop(fur, 0, 0xffffff, 1);
    stop(fur, .64, 0xf6faff, 1);
    stop(fur, 1, 0xb8cdeb, 1);
    cairo_set_source(cr, fur);
    cairo_fill_preserve(cr);
    cairo_pattern_destroy(fur);
    edge(cr, 1.4, 0x456289, .78);

    cairo_move_to(cr, -38, -40);
    cairo_curve_to(cr, -31, -38, -24, -33, -21, -28);
    cairo_curve_to(cr, -28, -26, -34, -22, -36, -18);
    cairo_curve_to(cr, -39, -25, -40, -36, -38, -40);
    cairo_move_to(cr, 41, -41);
    cairo_curve_to(cr, 35, -39, 29, -35, 26, -30);
    cairo_curve_to(cr, 32, -28, 36, -25, 38, -21);
    cairo_curve_to(cr, 40, -28, 43, -37, 41, -41);
    ink(cr, 0xe8a9c5, .84);
    cairo_fill(cr);

    oval(cr, -16, 15, 7, 3.2, 0xe391b0, .48);
    oval(cr, 37, 10, 6, 3, 0xe391b0, .48);
    oval(cr, -7, 1, 4.1, 6.4 * blink, 0x263953, 1);
    oval(cr, 28, -4, 3.7, 5.7 * blink, 0x263953, 1);
    disc(cr, -5.8, 1 - 2.1 * blink, 1.25, 0xffffff, blink);
    disc(cr, 29.1, -4 - 1.9 * blink, 1.1, 0xffffff, blink);

    cairo_move_to(cr, 10, 9);
    cairo_curve_to(cr, 13, 6, 20, 6, 22, 8);
    cairo_curve_to(cr, 22, 10, 18, 14, 16, 14);
    cairo_curve_to(cr, 14, 14, 10, 11, 10, 9);
    ink(cr, 0xd2759b, 1);
    cairo_fill(cr);
    cairo_move_to(cr, 16, 13);
    cairo_curve_to(cr, 16, 20, 9, 22, 6, 18);
    cairo_move_to(cr, 16, 15);
    cairo_curve_to(cr, 20, 22, 26, 19, 27, 15);
    edge(cr, 1.45, 0x5c5271, .9);

    cairo_move_to(cr, -28, 16);
    cairo_line_to(cr, -46, 13);
    cairo_move_to(cr, -27, 22);
    cairo_line_to(cr, -45, 24);
    cairo_move_to(cr, 42, 10);
    cairo_line_to(cr, 54, 4);
    cairo_move_to(cr, 44, 15);
    cairo_line_to(cr, 57, 13);
    edge(cr, 1.35, 0xb4cbe4, .94);
}

static void draw_cat(cairo_t *cr, double x, double y, double phase)
{
    double reach = sin(phase);
    cairo_save(cr);
    cairo_translate(cr, x, y);
    cairo_rotate(cr, -.13 - .12 * reach);

    cairo_move_to(cr, -45, 21);
    cairo_curve_to(cr, -72, 32, -92, 24, -101, 6);
    cairo_curve_to(cr, -113, -17 - 9 * reach, -136, -11 - 15 * reach,
                   -131, 7 - 11 * reach);
    cairo_set_line_width(cr, 15);
    ink(cr, 0x49678f, .9);
    cairo_stroke_preserve(cr);
    edge(cr, 12, 0xe3edfb, 1);

    draw_paw(cr, -39, 22, 2.46 + .25 * reach, 0x9eb7dc);
    draw_paw(cr, 22, 11, -.57 - .13 * reach, 0xb8cdeb);
    cairo_move_to(cr, -58, 18);
    cairo_curve_to(cr, -63, 1, -40, -16, -10, -22);
    cairo_curve_to(cr, 12, -27, 36, -18, 36, 1);
    cairo_curve_to(cr, 34, 24, 7, 40, -22, 41);
    cairo_curve_to(cr, -44, 42, -56, 32, -58, 18);
    cairo_close_path(cr);
    cairo_pattern_t *fur = cairo_pattern_create_linear(-10, -22, -10, 42);
    stop(fur, 0, 0xf7fbff, 1);
    stop(fur, .56, 0xe9f3ff, 1);
    stop(fur, 1, 0xb1c8e8, 1);
    cairo_set_source(cr, fur);
    cairo_fill_preserve(cr);
    cairo_pattern_destroy(fur);
    edge(cr, 1.5, 0x597598, .75);

    draw_paw(cr, -36, 28, 2.69 - .25 * reach, 0xe0ebfa);
    draw_paw(cr, 23, 25, -.28 - .22 * reach, 0xe8f2ff);

    cairo_translate(cr, 24, -18);
    cairo_rotate(cr, .05 + .08 * cos(phase));
    // Close the eyes briefly, with no change in rhythm at the loop boundary.
    double blink = 1 - .91 * pow(.5 + .5 * cos(phase * .5 - 2.35), 90);
    draw_head(cr, blink);
    cairo_restore(cr);
}

static PangoLayout *make_layout(PangoContext *context, int size, PangoWeight weight)
{
    PangoLayout *layout = pango_layout_new(context);
    PangoFontDescription *font = pango_font_description_new();
    pango_font_description_set_family(font, "Inter");
    pango_font_description_set_absolute_size(font, size * PANGO_SCALE);
    pango_font_description_set_weight(font, weight);
    pango_layout_set_font_description(layout, font);
    pango_font_description_free(font);
    return layout;
}

static void label(cairo_t *cr, PangoLayout *layout, double x, double y,
                  unsigned color)
{
    cairo_move_to(cr, x, y + 2);
    ink(cr, 0x060e21, .74);
    pango_cairo_show_layout(cr, layout);
    cairo_move_to(cr, x, y);
    ink(cr, color, 1);
    pango_cairo_show_layout(cr, layout);
}

static void draw_fact(cairo_t *cr, unsigned index)
{
    static PangoLayout *heading;
    static PangoLayout *title;
    static PangoLayout *detail;
    static unsigned previous = (unsigned)-1;
    static int title_height;

    // The framebuffer worker owns these layouts until the process exits.
    if (!heading) {
        PangoFontMap *fonts = pango_cairo_font_map_get_default();
        PangoContext *context = pango_font_map_create_context(fonts);
        cairo_font_options_t *options = cairo_font_options_create();
        cairo_font_options_set_hint_metrics(options, CAIRO_HINT_METRICS_OFF);
        cairo_font_options_set_hint_style(options, CAIRO_HINT_STYLE_NONE);
        pango_cairo_context_set_font_options(context, options);
        cairo_font_options_destroy(options);
        pango_context_set_language(context, pango_language_from_string("fr"));
        heading = make_layout(context, 14, PANGO_WEIGHT_BOLD);
        title = make_layout(context, 33, PANGO_WEIGHT_BOLD);
        detail = make_layout(context, 20, PANGO_WEIGHT_MEDIUM);
        g_object_unref(context);

        pango_layout_set_width(title, 465 * PANGO_SCALE);
        pango_layout_set_wrap(title, PANGO_WRAP_WORD_CHAR);
        pango_layout_set_width(detail, 465 * PANGO_SCALE);
        pango_layout_set_wrap(detail, PANGO_WRAP_WORD_CHAR);
        pango_layout_set_text(heading, "LA PETITE CURIOSITÉ", -1);
        PangoAttrList *tracking = pango_attr_list_new();
        pango_attr_list_insert(tracking, pango_attr_letter_spacing_new(3 * PANGO_SCALE));
        pango_layout_set_attributes(heading, tracking);
        pango_attr_list_unref(tracking);
    }

    if (previous != index) {
        pango_layout_set_text(title, facts[index].title, -1);
        pango_layout_set_text(detail, facts[index].detail, -1);
        pango_layout_get_pixel_size(title, NULL, &title_height);
        previous = index;
    }

    double top = -54 - .5 * title_height;
    sparkle(cr, -34, top + 8, 7, .95);
    label(cr, heading, -19, top, 0xb2e9ff);
    label(cr, title, -40, top + 31, 0xf5f9ff);
    label(cr, detail, -40, top + 40 + title_height, 0xd5e4fa);
}

void draw_login(cairo_t *cr, int width, int height, double seconds, unsigned seed)
{
    if (width <= 0 || height <= 0)
        return;

    double band = height * .46;
    double scale = fmin(width / 960.0, band / 250.0);
    double phase = fmod(seconds, 4.4) * tau / 2.2;
    double hop = .5 + .5 * sin(phase);
    double cat_x = -286 + 12 * cos(phase);
    double plane_x = -175 + 18 * cos(phase - .75);
    double plane_y = -66 - 13 * sin(phase - .75);

    cairo_save(cr);
    cairo_new_path(cr);
    cairo_rectangle(cr, 0, (height - band) * .5, width, band);
    cairo_clip(cr);
    cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
    cairo_translate(cr, width * .5, height * .5);
    cairo_scale(cr, scale, scale);
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);

    glow(cr, -269, -2, 197, 114, 0x459be9, .22);
    glow(cr, cat_x - 17, 77, 78 - 15 * hop, 14 - 3 * hop, 0x030919, .66 - .29 * hop);
    draw_trail(cr, phase);
    draw_cat(cr, cat_x, 26 - 38 * hop, phase);
    draw_plane(cr, plane_x, plane_y, -.12 + .14 * cos(phase - .75));
    draw_fact(cr, seed % (sizeof facts / sizeof facts[0]));
    cairo_new_path(cr);
    cairo_restore(cr);
}
