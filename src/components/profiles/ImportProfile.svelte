<script lang="ts">
  import FileButton from '../common/FileButton.svelte';
  import { adopt } from '$lib/profiles/adopt';
  import { readShared } from '$lib/profiles/share';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';
  import { readJsonFile } from '$lib/utils/files';

  // Reads a profile from a file. `ImportOffer` shows what it does, and adds it.
  interface Props {
    store: ProfilesStore;
    toasts: ToastStore;
  }

  let { store, toasts }: Props = $props();

  /** More than anybody could look through. */
  const LARGEST = 200_000;

  async function read(file: File) {
    try {
      if (file.size > LARGEST) throw new Error('it is too large to be a profile.');
      const shared = readShared(await readJsonFile(file));
      // Whether what a hotkey opens is one of them matters from the start.
      await store.apps.refresh();
      store.offered = adopt(shared, store.known);
    } catch (error) {
      toasts.push('error', `Could not import “${file.name}”: ${errorMessage(error)}`);
    }
  }
</script>

<FileButton onfile={read} label="Profile file to import">Import a profile…</FileButton>
