#include <assert.h>
#include <stdbool.h>
#include <stdint.h>

enum { id_custom_set_value = 7, id_custom_get_value, id_custom_save, id_unhandled = 255 };
enum { HS_MUSIC_CUT_PIN = 1 };
enum { RGBLED_NUM = 80, RGB_MATRIX_LED_COUNT = 151 };
static uint32_t now;
static uint32_t timer_read32(void) { return now; }
static uint32_t timer_elapsed32(uint32_t t) { return now - t; }
static uint8_t rl_rgb_brightness_val = 55;
static uint8_t pixels[80][3];
static void rgb_matrix_set_color(int led, uint8_t r, uint8_t g, uint8_t b) {
    assert(led >= 71 && led < 151);
    pixels[led - 71][0] = r;
    pixels[led - 71][1] = g;
    pixels[led - 71][2] = b;
}
static struct { uint8_t rgb_light_mode, rl_val, hs_music_cut; } confinfo;
static bool music_cut_flag, rgblight_cut_flag, pin;
static int saves, brightness;
static void hs_rl_brightness_switch(void) { brightness = confinfo.rl_val; }
static void eeconfig_confinfo_update(void) { saves++; }
static void gpio_write_pin_high(int p) { assert(p == HS_MUSIC_CUT_PIN); pin = true; }
static void gpio_write_pin_low(int p) { assert(p == HS_MUSIC_CUT_PIN); pin = false; }

#include "light_bar.h"

int main(void) {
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
    assert(pin && !bar_parts && saves == 1);
    nut65_bar_command(frame, sizeof frame);
    frame[6] = 0;
    nut65_bar_command(frame, sizeof frame);
    assert(!bar_parts && pin && confinfo.hs_music_cut);
    frame[6] = 2;
    nut65_bar_command(frame, 10);
    assert(frame[0] == id_unhandled && !bar_parts);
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
