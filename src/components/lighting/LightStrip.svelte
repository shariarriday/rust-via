<script lang="ts">
  interface Props {
    /** CSS colours from left to right, null where it is dark. Null when nobody knows. */
    colors: readonly (string | null)[] | null;
  }

  let { colors }: Props = $props();
  const lit = $derived(colors?.some(Boolean) ?? false);
  const background = $derived(
    colors && `linear-gradient(90deg, ${colors.map((color) => color ?? 'transparent').join(', ')})`,
  );
</script>

<div class="strip" class:unknown={!colors} aria-hidden="true">
  {#if lit}
    <div class="glow" style:background></div>
    <div class="light" style:background></div>
  {/if}
</div>

<style>
  .strip {
    position: relative;
    height: 100%;
    min-height: 4px;
    border-radius: 999px;
    background: rgb(126 136 162 / 0.2);
  }

  .light,
  .glow {
    position: absolute;
    inset: 0;
    border-radius: inherit;
  }

  .glow {
    inset: -3px -4px;
    filter: blur(10px);
    opacity: 0.8;
  }

  .unknown {
    background: repeating-linear-gradient(
      90deg,
      rgb(126 136 162 / 0.45) 0 6px,
      transparent 6px 12px
    );
  }
</style>
