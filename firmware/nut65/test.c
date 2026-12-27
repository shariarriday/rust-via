#include <assert.h>
#include <stdbool.h>
#include <stdint.h>

enum { id_custom_set_value = 7, id_custom_get_value, id_custom_save, id_unhandled = 255 };
enum { HS_MUSIC_CUT_PIN = 1 };
enum { RGBLED_NUM = 80, RGB_MATRIX_LED_COUNT = 151 };
enum { MATRIX_ROWS = 6, MATRIX_COLS = 15, NO_LED = 255 };
static struct { uint8_t matrix_co[MATRIX_ROWS][MATRIX_COLS]; } g_led_config;
static uint8_t rgb_matrix_get_val(void) { return 128; }
static uint32_t now;
static uint32_t timer_read32(void) { return now; }
static uint32_t timer_elapsed32(uint32_t t) { return now - t; }
static uint8_t rl_rgb_brightness_val = 55;
static uint8_t pixels[80][3];
static uint8_t keys[71][3];
static void rgb_matrix_set_color(int led, uint8_t r, uint8_t g, uint8_t b) {
    assert(led >= 0 && led < 151);
    if (led < 71) {
        keys[led][0] = r;
        keys[led][1] = g;
        keys[led][2] = b;
        return;
    }
    pixels[led - 71][0] = r;
    pixels[led - 71][1] = g;
    pixels[led - 71][2] = b;
}
typedef struct { uint8_t g, r, b; } LED_TYPE;
LED_TYPE rgb_matrix_ws2812_array[RGB_MATRIX_LED_COUNT];
static struct { uint8_t rgb_light_mode, rl_val, hs_music_cut; } confinfo;
static bool music_cut_flag, rgblight_cut_flag, pin;
static int saves, brightness;
static void hs_rl_brightness_switch(void) { brightness = confinfo.rl_val; }
static void eeconfig_confinfo_update(void) { saves++; }
static void gpio_write_pin_high(int p) { assert(p == HS_MUSIC_CUT_PIN); pin = true; }
static void gpio_write_pin_low(int p) { assert(p == HS_MUSIC_CUT_PIN); pin = false; }

#include "light_bar.h"

static void draws_colors(void) {
    uint8_t probe[32] = {8, 0x4c, 0x53};
    nut65_bar_command(probe, sizeof probe);
    assert(probe[0] == 8 && probe[3] == 'R' && probe[4] == 'V' && probe[5] == 1 && probe[6] == 8);

    // Red to blue, with green in the middle.
    uint8_t frame[32] = {7, 0x4c, 0x53, 'R', 'V', 1, 3, 255, 0, 0, 0, 255, 0, 0, 0, 255};
    nut65_bar_command(frame, sizeof frame);
    nut65_bar_overlay();
    assert(pixels[0][0] == 55 && pixels[0][1] == 0 && pixels[0][2] == 0);
    assert(pixels[20][0] > 20 && pixels[20][1] > 20 && pixels[20][2] == 0);
    assert(pixels[39][1] > 50 && pixels[40][1] > 50);
    assert(pixels[79][0] == 0 && pixels[79][1] == 0 && pixels[79][2] == 55);

    // One colour fills the bar, and eight fit in one report.
    frame[6] = 1;
    nut65_bar_command(frame, sizeof frame);
    nut65_bar_overlay();
    for (int i = 0; i < 80; i++) assert(pixels[i][0] == 55 && pixels[i][2] == 0);
    frame[6] = 8;
    for (int i = 7; i < 31; i++) frame[i] = 255;
    nut65_bar_command(frame, 31);
    assert(frame[0] == 7 && bar_count == 8);
    nut65_bar_overlay();
    for (int i = 0; i < 80; i++) assert(pixels[i][1] == 55);
    nut65_bar_command(frame, 30);
    assert(frame[0] == id_unhandled && bar_count == 8);
    frame[0] = 7;
    frame[6] = 9;
    nut65_bar_command(frame, sizeof frame);
    assert(frame[0] == id_unhandled);

    now += 6000;
    nut65_bar_tick();
    assert(!bar_count && saves == 0);
}

static void reads_leds(void) {
    for (int i = 0; i < RGB_MATRIX_LED_COUNT; i++) rgb_matrix_ws2812_array[i] = (LED_TYPE){.r = i, .g = 1, .b = 2};
    uint8_t get[32] = {8, 0x4c, 0x4c, 64};
    nut65_bar_command(get, sizeof get);
    assert(get[0] == 8 && get[3] == 64 && get[4] == 'R' && get[5] == 'V' && get[6] == 1 && get[7] == 8);
    assert(get[8] == 64 && get[9] == 1 && get[10] == 2 && get[29] == 71);
    uint8_t end[32] = {8, 0x4c, 0x4c, 144};
    nut65_bar_command(end, sizeof end);
    assert(end[7] == 7 && end[8] == 144 && end[26] == 150);
    uint8_t beyond[32] = {8, 0x4c, 0x4c, 151};
    nut65_bar_command(beyond, sizeof beyond);
    assert(beyond[0] == id_unhandled);
}

static void lights_keys(void) {
    // The second row starts at LED 14, and its last place has no LED.
    for (int i = 0; i < MATRIX_ROWS * MATRIX_COLS; i++) g_led_config.matrix_co[i / 15][i % 15] = i < 71 ? i : NO_LED;
    g_led_config.matrix_co[0][14] = NO_LED;

    uint8_t probe[32] = {8, 0x4c, 0x4b};
    nut65_bar_command(probe, sizeof probe);
    assert(probe[0] == 8 && probe[3] == 'R' && probe[4] == 'V' && probe[5] == 1 && probe[6] == 6 && probe[7] == 15);

    now = 100;
    uint8_t red[32] = {7, 0x4c, 0x4b, 'R', 'V', 1, 1, 255, 0, 0, 0x01, 0x40, 0x01};
    nut65_bar_command(red, sizeof red);
    assert(red[0] == 7);
    nut65_bar_overlay();
    assert(keys[0][0] == 128 && keys[16][0] == 128 && keys[0][1] == 0);
    assert(keys[1][0] == 0 && keys[14][0] == 0);

    // Another colour joins it, and one key goes back to the keyboard.
    uint8_t blue[32] = {7, 0x4c, 0x4b, 'R', 'V', 1, 1, 0, 0, 255, 0x02};
    nut65_bar_command(blue, sizeof blue);
    uint8_t release[32] = {7, 0x4c, 0x4b, 'R', 'V', 1, 0, 0, 0, 0, 0x01};
    nut65_bar_command(release, sizeof release);
    for (int i = 0; i < 71; i++) keys[i][0] = keys[i][2] = 9;
    nut65_bar_overlay();
    assert(keys[0][0] == 9 && keys[1][2] == 128 && keys[16][0] == 128);

    uint8_t wrong[32] = {7, 0x4c, 0x4b, 'R', 'V', 1, 2};
    nut65_bar_command(wrong, sizeof wrong);
    assert(wrong[0] == id_unhandled);

    // Without news they all go back.
    now += 6000;
    nut65_bar_tick();
    for (int i = 0; i < 71; i++) keys[i][0] = keys[i][2] = 9;
    nut65_bar_overlay();
    assert(keys[1][2] == 9 && keys[16][0] == 9 && saves == 0);
    now = 0;
}

int main(void) {
    lights_keys();
    draws_colors();
    reads_leds();
    now = 0;
    uint8_t get[32] = {8, 0x4c, 0x42};
    uint8_t set[32] = {7, 0x4c, 0x42, 'R', 'V', 1, 9, 3, 1};
    uint8_t save[32] = {9, 0x4c};
    nut65_bar_command(set, sizeof set);
    assert(pin && !music_cut_flag && rgblight_cut_flag && brightness == 3);
    nut65_bar_command(get, sizeof get);
    for (int i = 1; i < 9; ++i) assert(get[i] == set[i]);
    set[8] = 0;
    nut65_bar_command(set, sizeof set);
    assert(!pin && music_cut_flag && !rgblight_cut_flag && saves == 0);
    nut65_bar_command(save, sizeof save);
    nut65_bar_command(save, sizeof save);
    assert(saves == 1);

    confinfo.hs_music_cut = 1;
    uint8_t probe[32] = {8, 76, 80};
    nut65_bar_command(probe, sizeof probe);
    assert(probe[3] == 'R' && probe[4] == 'V' && probe[5] == 1 && probe[6] == 80);
    uint8_t frame[32] = {7,76,80,'R','V',1,2,50,255,0,0,100,0,0,255};
    nut65_bar_command(frame, sizeof frame);
    nut65_bar_overlay();
    assert(!pin && pixels[19][0] == 55 && pixels[20][0] == 0);
    assert(pixels[40][2] == 55 && pixels[79][2] == 55);
    frame[6] = 1;
    frame[7] = 101;
    nut65_bar_command(frame, sizeof frame);
    now = 400;
    nut65_bar_overlay();
    assert(pixels[9][0] == 0 && pixels[10][0] == 55 && pixels[15][0] == 0);
    now = 6000;
    nut65_bar_tick();
    assert(pin && !bar_count && saves == 1);
    nut65_bar_command(frame, sizeof frame);
    frame[6] = 0;
    nut65_bar_command(frame, sizeof frame);
    assert(!bar_count && pin && confinfo.hs_music_cut);
    frame[6] = 2;
    nut65_bar_command(frame, 10);
    assert(frame[0] == id_unhandled && !bar_count);
    nut65_bar_command(save, sizeof save);
    assert(saves == 1);

    set[6] = 13;
    nut65_bar_command(set, sizeof set);
    assert(set[0] == id_unhandled && confinfo.rgb_light_mode == 9);
    set[0] = 7;
    set[6] = 1;
    set[5] = 2;
    nut65_bar_command(set, sizeof set);
    assert(set[0] == id_unhandled && confinfo.rgb_light_mode == 9);
    nut65_bar_command(save, sizeof save);
    assert(saves == 1);
}
