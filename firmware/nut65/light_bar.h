#pragma once

// Included in nut65.c so the manufacturer's settings stay private.
void nut65_bar_command(uint8_t *data, uint8_t length);
void nut65_bar_overlay(void);
void nut65_bar_tick(void);

// What the app can ask for on this channel, by id.
enum {
    BAR_SETTINGS = 0x42, // the manufacturer's own bar settings
    BAR_KEYS = 0x4B,     // lights some of the keys in one colour
    BAR_LEDS = 0x4C,     // the colours all LEDs show now
    BAR_METERS = 0x50,   // draws one or two meters: fill and colour
    BAR_COLORS = 0x53,   // draws colours blended along the bar
};
#define BAR_MAX_COLORS 8

// The drawing never touches confinfo or the dirty bit. Missing heartbeats
// release the bar even after an abrupt disconnect or host crash.
static uint8_t bar_shape;
static uint8_t bar_count; // meters or colours; 0 leaves the bar to the keyboard
static uint8_t bar_data[BAR_MAX_COLORS * 3];
static uint32_t bar_updated;

// Keys the app lights, by their place in the switch matrix, and their colours.
#define KEY_PLACES (MATRIX_ROWS * MATRIX_COLS)
#define KEY_BYTES ((KEY_PLACES + 7) / 8)
static uint8_t key_lit[KEY_BYTES];
static uint8_t key_rgb[KEY_PLACES][3];
static uint32_t keys_updated;

extern LED_TYPE rgb_matrix_ws2812_array[RGB_MATRIX_LED_COUNT];

static void bar_input(void) {
    if (!bar_count && confinfo.hs_music_cut) {
        gpio_write_pin_high(HS_MUSIC_CUT_PIN);
    } else {
        gpio_write_pin_low(HS_MUSIC_CUT_PIN);
    }
}

void nut65_bar_tick(void) {
    if (bar_count && timer_elapsed32(bar_updated) >= 6000) {
        bar_count = 0;
        bar_input();
    }
    if (timer_elapsed32(keys_updated) >= 6000) {
        for (uint8_t i = 0; i < KEY_BYTES; i++) key_lit[i] = 0;
    }
}

static void keys_draw(void) {
    uint8_t level = rgb_matrix_get_val();
    for (uint8_t i = 0; i < KEY_PLACES; i++) {
        uint8_t led = g_led_config.matrix_co[i / MATRIX_COLS][i % MATRIX_COLS];
        if (!(key_lit[i / 8] & (1 << (i % 8))) || led == NO_LED) continue;
        const uint8_t *rgb = key_rgb[i];
        rgb_matrix_set_color(led, rgb[0] * level / 255, rgb[1] * level / 255, rgb[2] * level / 255);
    }
}

// "RV" 1, 1 to light or 0 to let go, a colour, and a bit for each key it is about.
static bool keys_command(uint8_t *data, uint8_t length) {
    if (length < 10 + KEY_BYTES) return false;
    if (data[0] == id_custom_get_value) {
        data[3] = 'R';
        data[4] = 'V';
        data[5] = 1;
        data[6] = MATRIX_ROWS;
        data[7] = MATRIX_COLS;
        return true;
    }
    if (data[0] != id_custom_set_value || data[3] != 'R' || data[4] != 'V' || data[5] != 1 || data[6] > 1) {
        return false;
    }
    for (uint8_t i = 0; i < KEY_PLACES; i++) {
        uint8_t bit = 1 << (i % 8);
        if (!(data[10 + i / 8] & bit)) continue;
        if (data[6]) {
            key_lit[i / 8] |= bit;
            for (uint8_t c = 0; c < 3; c++) key_rgb[i][c] = data[7 + c];
        } else {
            key_lit[i / 8] &= ~bit;
        }
    }
    keys_updated = timer_read32();
    return true;
}

static void bar_led(uint8_t i, uint8_t r, uint8_t g, uint8_t b) {
    uint8_t level = rl_rgb_brightness_val;
    rgb_matrix_set_color(RGB_MATRIX_LED_COUNT - RGBLED_NUM + i, r * level / 255, g * level / 255, b * level / 255);
}

static void bar_draw_meters(void) {
    uint8_t width = RGBLED_NUM / bar_count;
    uint8_t head = (timer_read32() / 40) % width;
    for (uint8_t i = 0; i < width * bar_count; i++) {
        const uint8_t *meter = &bar_data[i / width * 4];
        uint8_t at = i % width;
        // Fill 101 is a light that moves while something is busy.
        bool on = meter[0] == 101 ? (at + width - head) % width < 5 : at < (meter[0] * width + 50) / 100;
        bar_led(i, on ? meter[1] : 0, on ? meter[2] : 0, on ? meter[3] : 0);
    }
}

static void bar_draw_colors(void) {
    uint8_t last = bar_count - 1;
    for (uint8_t i = 0; i < RGBLED_NUM; i++) {
        // Where this LED is among the colours, in 1/256 steps.
        uint32_t at = (uint32_t)i * last * 256 / (RGBLED_NUM - 1);
        uint8_t left = at >> 8, right = left < last ? left + 1 : last, blend = at;
        uint8_t mixed[3];
        for (uint8_t c = 0; c < 3; c++) {
            mixed[c] = (bar_data[left * 3 + c] * (256 - blend) + bar_data[right * 3 + c] * blend) >> 8;
        }
        bar_led(i, mixed[0], mixed[1], mixed[2]);
    }
}

void nut65_bar_overlay(void) {
    keys_draw();
    if (!bar_count) return;
    if (bar_shape == BAR_METERS) {
        bar_draw_meters();
    } else {
        bar_draw_colors();
    }
}

static bool bar_signed(const uint8_t *data) {
    return data[0] == 'R' && data[1] == 'V' && data[2] == 1;
}

static void bar_sign(uint8_t *data) {
    data[0] = 'R';
    data[1] = 'V';
    data[2] = 1;
}

// Both shapes: "RV" 1, a count, then that many groups of `size` bytes.
static bool bar_draw(uint8_t *data, uint8_t length, uint8_t max, uint8_t size) {
    if (length < 7) return false;
    if (data[0] == id_custom_get_value) {
        bar_sign(&data[3]);
        data[6] = data[2] == BAR_METERS ? RGBLED_NUM : max;
        return true;
    }
    uint8_t count = data[6];
    if (data[0] != id_custom_set_value || !bar_signed(&data[3]) || count > max || length < 7 + size * count) {
        return false;
    }
    if (data[2] == BAR_METERS) {
        for (uint8_t i = 0; i < count; i++) {
            if (data[7 + i * size] > 101) return false;
        }
    }
    for (uint8_t i = 0; i < size * count; i++) bar_data[i] = data[7 + i];
    bar_shape = data[2];
    bar_count = count;
    bar_updated = timer_read32();
    bar_input();
    return true;
}

// Asks for LEDs from data[3] on; answers with "RV" 1, how many follow, and their colours.
static bool bar_read_leds(uint8_t *data, uint8_t length) {
    if (data[0] != id_custom_get_value || length < 8 + BAR_MAX_COLORS * 3 || data[3] >= RGB_MATRIX_LED_COUNT) {
        return false;
    }
    uint8_t first = data[3], count = 0;
    bar_sign(&data[4]);
    for (; count < BAR_MAX_COLORS && first + count < RGB_MATRIX_LED_COUNT; count++) {
        uint8_t *color = &data[8 + count * 3];
        color[0] = rgb_matrix_ws2812_array[first + count].r;
        color[1] = rgb_matrix_ws2812_array[first + count].g;
        color[2] = rgb_matrix_ws2812_array[first + count].b;
    }
    data[7] = count;
    return true;
}

static bool bar_settings(uint8_t *data, uint8_t length, bool *dirty) {
    if (length < 9) return false;
    if (data[0] == id_custom_get_value) {
        bar_sign(&data[3]);
        data[6] = confinfo.rgb_light_mode;
        data[7] = confinfo.rl_val;
        data[8] = confinfo.hs_music_cut;
        return true;
    }
    if (data[0] != id_custom_set_value || !bar_signed(&data[3]) || data[6] > 12 || data[7] > 4 || data[8] > 1) {
        return false;
    }
    confinfo.rgb_light_mode = data[6];
    confinfo.rl_val = data[7];
    hs_rl_brightness_switch();
    confinfo.hs_music_cut = data[8];
    music_cut_flag = !confinfo.hs_music_cut;
    rgblight_cut_flag = confinfo.hs_music_cut;
    bar_input();
    *dirty = true;
    return true;
}

void nut65_bar_command(uint8_t *data, uint8_t length) {
    static bool dirty;
    if (data[0] == id_custom_save) {
        if (dirty) {
            eeconfig_confinfo_update();
            dirty = false;
        }
        return;
    }
    bool known = false;
    switch (length < 3 ? 0 : data[2]) {
        case BAR_SETTINGS: known = bar_settings(data, length, &dirty); break;
        case BAR_KEYS:     known = keys_command(data, length); break;
        case BAR_LEDS:     known = bar_read_leds(data, length); break;
        case BAR_METERS:   known = bar_draw(data, length, 2, 4); break;
        case BAR_COLORS:   known = bar_draw(data, length, BAR_MAX_COLORS, 3); break;
    }
    if (!known) data[0] = id_unhandled;
}
