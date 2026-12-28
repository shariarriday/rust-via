<script lang="ts">
  import FileButton from '../common/FileButton.svelte';
  import ImportReview from './ImportReview.svelte';
  import type { References } from '$lib/profiles/actions';
  import { adopt, type Adopted } from '$lib/profiles/adopt';
  import { readShared, type SharedProfile } from '$lib/profiles/share';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';
  import { readJsonFile } from '$lib/utils/files';

  // Adds a profile from a file, once the user has seen what it does.
  interface Props {
    store: ProfilesStore;
    references: References;
    toasts: ToastStore;
  }

  let { store, references, toasts }: Props = $props();
  let offer = $state.raw<Adopted | null>(null);
  let review = $state<ReturnType<typeof ImportReview>>();
  let problem = $state('');
  let adding = false;

  /** More than anybody could look through. */
  const LARGEST = 200_000;

  async function read(file: File) {
    try {
      if (file.size > LARGEST) throw new Error('it is too large to be a profile.');
      const shared = readShared(await readJsonFile(file));
      // Whether what a hotkey opens is one of them matters from the start.
      await store.apps.refresh();
      problem = '';
      offer = adopt(shared, store.known);
    } catch (error) {
      toasts.push('error', `Could not import “${file.name}”: ${errorMessage(error)}`);
    }
  }

  function end() {
    review?.close();
    offer = null;
  }

  async function add(chosen: SharedProfile) {
    // A second click would add it twice.
    if (adding) return;
    adding = true;
    try {
      await store.addShared(chosen);
      end();
      toasts.push('success', `Added the profile “${chosen.profile.name}”.`);
    } catch (error) {
      problem = `Nothing was added: ${errorMessage(error)}`;
    } finally {
      adding = false;
    }
  }
</script>

<FileButton onfile={read} label="Profile file to import">Import a profile…</FileButton>

{#if offer}
  <ImportReview
    bind:this={review}
    {offer}
    {problem}
    {references}
    profiles={store.known.profiles}
    recentApps={store.status?.recentApps ?? []}
    onadd={add}
    oncancel={end}
  />
{/if}
