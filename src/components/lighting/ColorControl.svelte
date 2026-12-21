<script lang="ts">
  import { hexToRgb, hsvToRgb, rgbToHex, rgbToHsv } from '$lib/utils/color';

  interface Props {
    id: string;
    label: string;
    /** QMK hue and saturation, 0-255. */
    hue: number;
    saturation: number;
    disabled?: boolean;
    onchange: (hue: number, saturation: number) => void;
  }

  let { id, label, hue, saturation, disabled = false, onchange }: Props = $props();

  /** QMK's named colours (quantum/color.h). */
  const PRESETS: readonly { name: string; hue: number; saturation: number }[] = [
    { name: 'Red', hue: 0, saturation: 255 },
    { name: 'Orange', hue: 21, saturation: 255 },
    { name: 'Yellow', hue: 43, saturation: 255 },
    { name: 'Green', hue: 85, saturation: 255 },
    { name: 'Cyan', hue: 128, saturation: 255 },
    { name: 'Blue', hue: 170, saturation: 255 },
    { name: 'Purple', hue: 191, saturation: 255 },
    { name: 'Magenta', hue: 213, saturation: 255 },
    { name: 'Pink', hue: 234, saturation: 128 },
    { name: 'White', hue: 0, saturation: 0 },
  ];

  const swatch = (h: number, s: number) => rgbToHex(hsvToRgb({ h, s, v: 255 }));

  const hex = $derived(rgbToHex(hsvToRgb({ h: hue, s: saturation, v: 255 })));
  const pureHue = $derived(rgbToHex(hsvToRgb({ h: hue, s: 255, v: 255 })));

  function fromPicker(event: Event) {
    const rgb = hexToRgb((event.currentTarget as HTMLInputElement).value);
    if (!rgb) return;
    const hsv = rgbToHsv(rgb);
    onchange(hsv.h, hsv.s);
  }
</script>

<div class="color-control">
  <div class="color" style="--swatch:{hex};--pure:{pureHue}">
    <input
      {id}
      class="picker"
      type="color"
      value={hex}
      {disabled}
      aria-label="{label} colour"
      oninput={fromPicker}
    />
    <div class="sliders">
      <label>
        <span>Hue</span>
        <input
          class="hue"
          type="range"
          min="0"
          max="255"
          value={hue}
          {disabled}
          aria-label="{label} hue"
          oninput={(event) => onchange(event.currentTarget.valueAsNumber, saturation)}
        />
      </label>
      <label>
        <span>Saturation</span>
        <input
          class="sat"
          type="range"
          min="0"
          max="255"
          value={saturation}
          {disabled}
          aria-label="{label} saturation"
          oninput={(event) => onchange(hue, event.currentTarget.valueAsNumber)}
        />
      </label>
    </div>
  </div>
  <div class="presets" role="group" aria-label="{label} presets">
    {#each PRESETS as preset (preset.name)}
      {@const active =
        preset.saturation === 0
          ? saturation === 0
          : preset.hue === hue && preset.saturation === saturation}
      <button
        type="button"
        class="preset"
        class:active
        style="--c:{swatch(preset.hue, preset.saturation)}"
        title={preset.name}
        aria-label={preset.name}
        aria-pressed={active}
        {disabled}
        onclick={() => onchange(preset.hue, preset.saturation)}
      ></button>
    {/each}
  </div>
</div>

<style>
  .color-control {
    display: grid;
    gap: 0.75rem;
    width: 100%;
  }

  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: 0.45rem;
  }

  .preset {
    width: 26px;
    height: 26px;
    padding: 0;
    border: 2px solid var(--surface);
    border-radius: 50%;
    background: var(--c);
    box-shadow: 0 0 0 1px var(--border-strong);
    cursor: pointer;
    transition: transform 100ms ease;
  }

  .preset:hover:not(:disabled) {
    transform: scale(1.12);
  }

  .preset.active {
    box-shadow: 0 0 0 2px var(--accent);
  }

  .preset:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }

  .color {
    display: flex;
    align-items: center;
    gap: 1rem;
    width: 100%;
  }

  .picker {
    flex: none;
    width: 52px;
    height: 52px;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 50%;
    background: var(--swatch);
    cursor: pointer;
    overflow: hidden;
  }

  .picker::-webkit-color-swatch-wrapper {
    padding: 0;
  }

  .picker::-webkit-color-swatch {
    border: none;
    border-radius: 50%;
  }

  .sliders {
    flex: 1;
    display: grid;
    gap: 0.35rem;
  }

  .sliders label {
    display: grid;
    grid-template-columns: 5.5rem 1fr;
    align-items: center;
    font-size: 0.82rem;
    color: var(--muted);
  }

  .hue,
  .sat {
    appearance: none;
    height: 10px;
    border-radius: 999px;
    border: 1px solid var(--border);
  }

  .hue {
    background: linear-gradient(
      to right,
      #f00 0%,
      #ff0 16.6%,
      #0f0 33.3%,
      #0ff 50%,
      #00f 66.6%,
      #f0f 83.3%,
      #f00 100%
    );
  }

  .sat {
    background: linear-gradient(to right, #fff, var(--pure));
  }

  .hue::-webkit-slider-thumb,
  .sat::-webkit-slider-thumb {
    appearance: none;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: #fff;
    border: 2px solid rgb(0 0 0 / 0.45);
    cursor: pointer;
  }

  .hue::-moz-range-thumb,
  .sat::-moz-range-thumb {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: #fff;
    border: 2px solid rgb(0 0 0 / 0.45);
  }
</style>
