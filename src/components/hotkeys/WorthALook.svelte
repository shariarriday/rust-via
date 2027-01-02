<script lang="ts">
  import AdviceList from '../common/AdviceList.svelte';
  import type { References } from '$lib/profiles/actions';
  import { worthALook, type World } from '$lib/profiles/check';
  import { keysOf } from '$lib/profiles/computer-keys';
  import type { Hotkey } from '$lib/profiles/hotkeys';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import { onWindows } from '$lib/utils/system';

  // Hotkeys that never work, or do something that may surprise.
  interface Props {
    hotkeys: readonly Hotkey[];
    references: References;
    controller: KeyboardController | null;
    matter: World['matter'];
    onshow: (hotkey: Hotkey) => void;
  }

  let { hotkeys, references, controller, matter, onshow }: Props = $props();

  const keyboard = $derived.by((): World['keyboard'] => {
    if (!controller?.ready || controller.isDemo || !controller.codec) return null;
    const keys = keysOf(controller.keymap, controller.macros, controller.codec);
    return keys && { name: controller.definition?.name ?? controller.productName, keys };
  });
  const findings = $derived(
    worthALook(hotkeys, { windows: onWindows(), references, keyboard, matter }),
  );
</script>

<AdviceList
  items={findings}
  summary="Worth a look ({findings.length})"
  label="Worth a look"
  onshow={({ hotkey }) => onshow(hotkey)}
/>
