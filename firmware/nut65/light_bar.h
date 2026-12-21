#pragma once

// Included in nut65.c so the manufacturer's settings stay private.
void nut65_bar_command(uint8_t *data, uint8_t length);
void nut65_bar_overlay(void);
void nut65_bar_tick(void);

// The overlay never touches confinfo or the dirty bit. Missing heartbeats
// release the bar even after an abrupt disconnect or host crash.
static uint8_t bar_parts;
static uint8_t bar_values[2][4];
static uint32_t bar_updated;

static void bar_input(void) {
    if (!bar_parts && confinfo.hs_music_cut) {
        gpio_write_pin_high(HS_MUSIC_CUT_PIN);
    } else {
        gpio_write_pin_low(HS_MUSIC_CUT_PIN);
    }
}

void nut65_bar_tick(void) {
    if (bar_parts && timer_elapsed32(bar_updated) >= 6000) {
        bar_parts = 0;
        bar_input();
    }
}

void nut65_bar_overlay(void) {
    if (!bar_parts) return;
    uint8_t width = RGBLED_NUM / bar_parts;
    for (uint8_t part = 0; part < bar_parts; part++) {
        const uint8_t *value = bar_values[part];
        uint8_t count = (value[0] * width + 50) / 100;
        uint8_t head = (timer_read32() / 40) % width;
        for (uint8_t i = 0; i < width; i++) {
            bool on = value[0] == 101 ? (i + width - head) % width < 5 : i < count;
            uint8_t level = on ? rl_rgb_brightness_val : 0;
            rgb_matrix_set_color(RGB_MATRIX_LED_COUNT - RGBLED_NUM + part * width + i,
                                 value[1] * level / 255, value[2] * level / 255, value[3] * level / 255);
        }
    }
}

static void bar_progress(uint8_t *data, uint8_t length) {
    if (data[0] == id_custom_get_value && length >= 7) {
        data[3] = 'R';
        data[4] = 'V';
        data[5] = 1;
        data[6] = RGBLED_NUM;
        return;
    }
    if (data[0] != id_custom_set_value || length < 7 || data[3] != 'R' ||
        data[4] != 'V' || data[5] != 1 || data[6] > 2 || length < 7 + 4 * data[6] ||
        (data[6] && data[7] > 101) || (data[6] == 2 && data[11] > 101)) {
        data[0] = id_unhandled;
        return;
    }
    for (uint8_t p = 0; p < data[6]; p++) {
        for (uint8_t i = 0; i < 4; i++) bar_values[p][i] = data[7 + p * 4 + i];
    }
    bar_updated = timer_read32();
    bar_parts = data[6];
    bar_input();
}

void nut65_bar_command(uint8_t *data, uint8_t length) {
    static bool dirty;
    if (length >= 3 && data[2] == 0x50) {
        bar_progress(data, length);
        return;
    }
    if (data[0] == id_custom_save) {
        if (dirty) {
            eeconfig_confinfo_update();
            dirty = false;
        }
        return;
    }

    if (length < 9 || data[2] != 0x42) {
        data[0] = id_unhandled;
        return;
    }

    if (data[0] == id_custom_get_value) {
        data[3] = 'R';
        data[4] = 'V';
        data[5] = 1;
        data[6] = confinfo.rgb_light_mode;
        data[7] = confinfo.rl_val;
        data[8] = confinfo.hs_music_cut;
        return;
    }

    if (data[0] != id_custom_set_value || data[3] != 'R' || data[4] != 'V' ||
        data[5] != 1 || data[6] > 12 || data[7] > 4 || data[8] > 1) {
        data[0] = id_unhandled;
        return;
    }

    confinfo.rgb_light_mode = data[6];
    confinfo.rl_val = data[7];
    hs_rl_brightness_switch();
    confinfo.hs_music_cut = data[8];
    music_cut_flag = !confinfo.hs_music_cut;
    rgblight_cut_flag = confinfo.hs_music_cut;
    bar_input();
    dirty = true;
}
