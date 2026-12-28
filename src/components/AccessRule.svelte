<script lang="ts">
  import CopyButton from './common/CopyButton.svelte';
  import { rulesFile, udevRules } from '$lib/device/access';
  import type { NativeKeyboardInfo } from '$lib/native';

  interface Props {
    keyboard: NativeKeyboardInfo;
  }

  let { keyboard }: Props = $props();
</script>

<!-- How to let the app use a keyboard on Linux. -->
<ol>
  <li>
    As the administrator, save these lines as <code>{rulesFile(keyboard)}</code>.
    <pre>{udevRules(keyboard)}</pre>
    <CopyButton
      text={udevRules(keyboard)}
      label="Copy the lines"
      otherwise="Select the lines and copy them."
    />
  </li>
  <li>
    Run <code>sudo udevadm control --reload-rules && sudo udevadm trigger</code>, or restart the
    computer.
  </li>
  <li>Unplug the keyboard and plug it back in. The app connects by itself.</li>
</ol>

<style>
  ol {
    display: grid;
    gap: 0.6rem;
    margin: 0;
    padding-left: 1.2rem;
  }

  li {
    min-width: 0;
  }

  code {
    overflow-wrap: anywhere;
  }

  pre {
    margin: 0.5rem 0;
    padding: 0.6rem 0.7rem;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    font-family: var(--mono);
    font-size: 0.8rem;
    overflow-x: auto;
    user-select: all;
  }
</style>
