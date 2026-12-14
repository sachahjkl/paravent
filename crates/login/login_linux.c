#include <cairo.h>
#include <errno.h>
#include <linux/fb.h>
#include <linux/kd.h>
#include <linux/vt.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sysexits.h>
#include <sys/ioctl.h>
#include <systemd/sd-daemon.h>
#include <time.h>
#include <unistd.h>

void draw_login(cairo_t *cr, int width, int height, double seconds, unsigned seed);

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec / 1e9;
}

static cairo_surface_t *background(const char *file, int w, int h) {
    cairo_surface_t *picture = cairo_image_surface_create_from_png(file);
    cairo_surface_t *base = cairo_image_surface_create(CAIRO_FORMAT_RGB24, w, h);
    cairo_t *cr = cairo_create(base);
    cairo_set_source_rgb(cr, 0.055, 0.227, 0.388);
    cairo_paint(cr);
    if (cairo_surface_status(picture) == CAIRO_STATUS_SUCCESS) {
        double scale = fmax(w / 1920., h / 1080.);
        cairo_save(cr);
        cairo_translate(cr, (w - 1920 * scale) / 2, (h - 1080 * scale) / 2);
        cairo_scale(cr, scale, scale);
        cairo_set_source_surface(cr, picture, 0, 0);
        cairo_paint(cr);
        cairo_restore(cr);
    }
    cairo_surface_destroy(picture);

    // Match the dark login screen's top and bottom shade.
    cairo_pattern_t *shade = cairo_pattern_create_linear(0, 0, 0, h);
    cairo_pattern_add_color_stop_rgba(shade, 0, 0, 0, 0, .5);
    cairo_pattern_add_color_stop_rgba(shade, .35, 0, 0, 0, .2);
    cairo_pattern_add_color_stop_rgba(shade, .7, 0, 0, 0, .2);
    cairo_pattern_add_color_stop_rgba(shade, 1, 0, 0, 0, .6);
    cairo_set_source(cr, shade);
    cairo_paint(cr);
    cairo_pattern_destroy(shade);
    cairo_destroy(cr);
    return base;
}

static int console_mode(int tty, int vt) {
    struct vt_stat state;
    int mode;
    if (ioctl(tty, VT_GETSTATE, &state) || ioctl(tty, KDGETMODE, &mode)) {
        // greetd takes the controlling terminal away from the previous session.
        // Ask systemd for a fresh descriptor without changing the terminal mode.
        if (errno == EIO)
            exit(EX_TEMPFAIL);
        perror("Read console mode");
        exit(1);
    }
    if (state.v_active != vt)
        return -1;
    return mode;
}

static int animate(int tty, int screen, int vt, const char *file) {
    struct fb_var_screeninfo v;
    struct fb_fix_screeninfo f;
    if (ioctl(screen, FBIOGET_VSCREENINFO, &v) || ioctl(screen, FBIOGET_FSCREENINFO, &f))
        return 1;
    // Cairo RGB24 is native-endian XRGB8888. Never guess a console's layout.
    if (v.bits_per_pixel != 32 || v.red.offset != 16 || v.green.offset != 8 ||
        v.blue.offset || v.red.length != 8 || v.green.length != 8 || v.blue.length != 8 ||
        v.xoffset || v.yoffset || !v.xres || !v.yres || f.line_length % 4 ||
        f.line_length < 4ULL * v.xres || (size_t)f.line_length * v.yres > f.smem_len) {
        fprintf(stderr, "Unsupported console framebuffer: %ux%u, %u bpp, stride %u, %u bytes\n",
                v.xres, v.yres, v.bits_per_pixel, f.line_length, f.smem_len);
        return 0;
    }

    int w = v.xres, h = v.yres;
    if (console_mode(tty, vt) < 0)
        return 0;
    unsigned seed = (unsigned)(now() * 1000);
    cairo_surface_t *base = background(file, w, h);
    cairo_surface_t *frame = cairo_image_surface_create(CAIRO_FORMAT_RGB24, f.line_length / 4, h);
    if (cairo_surface_status(base) || cairo_surface_status(frame))
        return 1;
    cairo_t *cr = cairo_create(frame);
    unsigned char *pixels = cairo_image_surface_get_data(frame);
    double start = now();
    int visible = 0;
    for (;;) {
        int mode = console_mode(tty, vt);
        double elapsed = now() - start;
        if (mode < 0 || elapsed > 30 || (mode != KD_TEXT && (visible || elapsed > 4)))
            break;
        // The greeter can still own the display when the worker starts.
        if (mode == KD_TEXT) {
            if (!visible) {
                visible = 1;
                start = now();
                elapsed = 0;
            }
            cairo_save(cr);
            cairo_set_source_surface(cr, base, 0, 0);
            cairo_paint(cr);
            draw_login(cr, w, h, elapsed, seed);
            cairo_restore(cr);
            cairo_surface_flush(frame);
            if (console_mode(tty, vt) != KD_TEXT)
                break;
            size_t bytes = (size_t)f.line_length * h;
            if (pwrite(screen, pixels, bytes, 0) != (ssize_t)bytes) {
                perror("Write login frame");
                return 1;
            }
            if (!elapsed)
                fprintf(stderr, "Login frame displayed on tty%d\n", vt);
        }
        // Only this worker paces frames. Neither compositor waits for it.
        struct timespec interval = {.tv_nsec = visible ? 33333333 : 8000000};
        nanosleep(&interval, NULL);
    }
    cairo_destroy(cr);
    cairo_surface_destroy(frame);
    cairo_surface_destroy(base);
    return 0;
}

int main(int argc, char **argv) {
    char **names;
    if (argc != 3 || sd_listen_fds_with_names(1, &names) != 2)
        return 1;
    int tty = -1, screen = -1;
    for (int i = 0; i < 2; ++i) {
        if (!strcmp(names[i], "vt"))
            tty = SD_LISTEN_FDS_START + i;
        if (!strcmp(names[i], "screen"))
            screen = SD_LISTEN_FDS_START + i;
        free(names[i]);
    }
    free(names);
    if (tty < 0 || screen < 0)
        return 1;
    return animate(tty, screen, atoi(argv[2]), argv[1]);
}
