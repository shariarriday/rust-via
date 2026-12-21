<script lang="ts">
  import type { Meter } from '$lib/lighting/usage';
  let { parts }: { parts: Meter[] } = $props();
</script>

<div class="track" aria-hidden="true">
  {#each parts as part (part.name)}
    <div class="side">
      <div
        class="fill"
        class:busy={part.busy}
        style:width={part.busy ? '12%' : part.fill + '%'}
        style:background={part.color}
      ></div>
    </div>
  {/each}
</div>

<style>
  .track {
    height: 100%;
    display: flex;
    gap: 4px;
  }
  .side {
    background: rgb(126 136 162 / 24%);
    border-radius: 99px;
    overflow: hidden;
    flex: 1;
  }
  .fill {
    height: 100%;
    border-radius: inherit;
    transition: width 200ms;
  }
  .busy {
    animation: scan 1.6s linear infinite;
  }
  @keyframes scan {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(840%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .busy {
      animation: none;
    }
    .fill {
      transition: none;
    }
  }
</style>
