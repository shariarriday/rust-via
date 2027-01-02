<script lang="ts">
  import ImportReview from './ImportReview.svelte';
  import type { Adopted } from '$lib/profiles/adopt';
  import type { SharedProfile } from '$lib/profiles/share';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';

  // Adds somebody's profile, once the user has seen what it does.
  interface Props {
    store: ProfilesStore;
    offer: Adopted;
    plugins: PluginsStore;
    toasts: ToastStore;
  }

  let { store, offer, plugins, toasts }: Props = $props();
  let review = $state<ReturnType<typeof ImportReview>>();
  let problem = $state('');
  let adding = false;

  function end() {
    review?.close();
    store.offered = null;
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

<ImportReview
  bind:this={review}
  {offer}
  {problem}
  references={store.references(plugins.plugins)}
  profiles={store.known.profiles}
  recentApps={store.status?.recentApps ?? []}
  onadd={add}
  oncancel={end}
/>
