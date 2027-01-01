import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import ProfilesTab from './ProfilesTab.svelte';
import { createDemoKeyboard } from '$lib/device/demo';
import { BUILTIN_DEFINITIONS } from '$lib/definition/builtin';
import { DefinitionRegistry } from '$lib/definition/registry';
import type { Binding } from '$lib/profiles/model';
import { shareProfile } from '$lib/profiles/share';
import { ConfirmStore } from '$lib/state/confirm.svelte';
import { KeyboardController } from '$lib/state/keyboard-controller.svelte';
import { PluginsStore } from '$lib/state/plugins.svelte';
import { ProfilesStore } from '$lib/state/profiles.svelte';
import { ToastStore } from '$lib/state/toasts.svelte';
import * as files from '$lib/utils/files';
import { FakeNative, newProfile } from '../../test/fake-native';

async function setup(prepare: (native: FakeNative) => void = () => {}, keyboard = true) {
  const native = new FakeNative();
  prepare(native);
  const toasts = new ToastStore();
  const confirm = new ConfirmStore();
  const controller = new KeyboardController({
    registry: new DefinitionRegistry(null, BUILTIN_DEFINITIONS),
    notify: toasts.push,
  });
  if (keyboard) await controller.connect(createDemoKeyboard(), { demo: true });
  const store = new ProfilesStore(native);
  await store.load();
  const plugins = new PluginsStore(native);
  await plugins.refresh();
  const [onhotkeys, onentry] = [vi.fn(), vi.fn()];
  const props = { controller, store, plugins, toasts, confirm, onhotkeys, onentry };
  render(ProfilesTab, { props });
  const toast = () => toasts.items.at(-1)?.message;
  await screen.findByRole('navigation', { name: 'Profiles' });
  return { native, toast, confirm, onhotkeys };
}

const saveButton = () => screen.getByRole('button', { name: 'Save changes' });

describe('ProfilesTab', () => {
  it('shows the profile in use and follows changes', async () => {
    const { native } = await setup();
    expect(screen.getByRole('status')).toHaveTextContent('Using Default for Code.exe.');
    native.setStatus({
      app: 'firefox',
      profile: 'Browsing',
      problems: ['Profile lighting: nope', 'Key bindings are off: no access'],
    });
    await waitFor(() =>
      expect(screen.getByRole('status')).toHaveTextContent('Using Browsing for firefox.'),
    );
    expect(screen.getByText('Profile lighting: nope')).toBeInTheDocument();
    expect(screen.getByText('Key bindings are off: no access')).toBeInTheDocument();

    native.setStatus({ resting: true });
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Resting'));
  });

  it('keeps saying that profiles were set aside until the user has seen it', async () => {
    const notice = 'profiles.json is not valid. It was kept as profiles.json.broken.';
    const { native } = await setup((native) => (native.status.notice = notice));
    await fireEvent.click(screen.getByLabelText('Pause'));
    await waitFor(() => expect(native.profiles.paused).toBe(true));
    expect(screen.getByText(notice)).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'Got it' }));
    await waitFor(() => expect(screen.queryByText(notice)).not.toBeInTheDocument());

    native.setStatus({ notice });
    await fireEvent.input(await screen.findByLabelText('Name'), { target: { value: 'Mine' } });
    expect(screen.getByText(notice)).toBeInTheDocument();
    await fireEvent.click(saveButton());
    await waitFor(() => expect(native.status.notice).toBeNull());
  });

  it('says which scene is shown, and takes the lighting of one', async () => {
    const lighting = [{ command: [3, 1], value: [40] }];
    const { native, toast } = await setup((native) => {
      native.profiles.scenes = [{ name: 'Calm', lighting }];
      native.status.scene = 'Calm';
    });
    expect(screen.getByRole('status')).toHaveTextContent('with the scene Calm.');
    const scenes = screen.getByLabelText('Use a scene');
    await fireEvent.change(scenes, { target: { value: '0' } });
    expect(screen.getByText('brightness 16%')).toBeInTheDocument();
    expect(scenes).toHaveValue('');
    await fireEvent.click(saveButton());
    await waitFor(() => expect(toast()).toBe('Changes saved.'));
    expect(native.profiles.profiles[0]?.lighting).toEqual(lighting);
    expect(native.profiles.scenes).toHaveLength(1);
  });

  it('does not blame a keyboard that is not there', async () => {
    const lighting = [{ command: [3, 1], value: [40] }];
    const { native, toast } = await setup((native) => {
      native.profiles.profiles = [
        newProfile('Default', { lighting }),
        newProfile('Film', { apps: ['vlc'], matchScreen: true }),
      ];
    }, false);
    expect(screen.queryByText(/has no colour to follow/)).not.toBeInTheDocument();
    expect(screen.getByLabelText("Match the screen's colour")).toBeDisabled();
    expect(screen.getByText('Connect a keyboard to turn this on.')).toBeInTheDocument();
    expect(screen.getByText(/Lighting of its own/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Use current lighting' })).toBeDisabled();

    // What is set already can still be taken away.
    await fireEvent.click(screen.getByRole('button', { name: 'Clear lighting' }));
    await fireEvent.click(screen.getByRole('button', { name: /^Film/ }));
    await fireEvent.click(screen.getByLabelText("Match the screen's colour"));
    await fireEvent.click(saveButton());
    await waitFor(() => expect(toast()).toBe('Changes saved.'));
    expect(native.profiles.profiles[0]?.lighting).toEqual([]);
    expect(native.profiles.profiles[1]?.matchScreen).toBe(false);
  });

  it('does not take the lights being off for a look', async () => {
    await setup((native) => void native.turnLightsOff(true));
    expect(screen.getByRole('button', { name: 'Use current lighting' })).toBeDisabled();
    expect(screen.getByText(/The lights are off/)).toBeInTheDocument();
  });

  it('pauses and resumes profiles', async () => {
    const { native, toast } = await setup();
    const pause = screen.getByLabelText<HTMLInputElement>('Pause');
    await fireEvent.click(pause);
    await waitFor(() => expect(native.profiles.paused).toBe(true));
    expect(screen.getByRole('status')).toHaveTextContent('Paused');

    native.rejectSave = 'cannot write the settings file';
    await fireEvent.click(pause);
    await waitFor(() => expect(toast()).toBe('cannot write the settings file'));
    // It works all the same.
    expect(pause.checked).toBe(false);
    expect(native.profiles.paused).toBe(false);
  });

  it('creates an app profile and saves it', async () => {
    const { native, toast } = await setup();
    expect(saveButton()).toBeDisabled();

    await fireEvent.click(screen.getByRole('button', { name: '+ firefox' }));
    expect(screen.getByLabelText('Name')).toHaveValue('firefox');
    expect(screen.queryByRole('button', { name: '+ firefox' })).not.toBeInTheDocument();

    await fireEvent.input(screen.getByLabelText('App to add'), { target: { value: 'Code.exe' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Add app' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Remove firefox' }));

    expect(screen.getByText('Unsaved changes')).toBeInTheDocument();
    await fireEvent.click(saveButton());
    await waitFor(() => expect(toast()).toBe('Changes saved.'));
    expect(native.profiles.profiles[1]).toEqual(newProfile('firefox', { apps: ['Code.exe'] }));
    expect(saveButton()).toBeDisabled();
  });

  it('makes a profile for an app that is chosen by its name', async () => {
    const { native, toast } = await setup();
    await fireEvent.click(screen.getByRole('button', { name: 'New profile' }));
    expect(native.appsRead).toBe(0);
    const field = screen.getByLabelText('App to add');
    await fireEvent.focus(field);
    await fireEvent.input(field, { target: { value: 'word' } });
    await fireEvent.mouseDown(await screen.findByRole('option', { name: /^Word/ }));
    await fireEvent.submit(field.closest('form')!);
    expect(field).toHaveValue('');
    expect(screen.getByRole('button', { name: 'Remove WINWORD.EXE' })).toBeInTheDocument();
    await fireEvent.click(saveButton());
    await waitFor(() => expect(toast()).toBe('Changes saved.'));
    expect(native.profiles.profiles[1]?.apps).toEqual(['WINWORD.EXE']);
    expect(native.appsRead).toBe(1);
  });

  it('finds the program of an app that was added before the list came', async () => {
    let arrive = () => {};
    await setup((native) => {
      native.installedApps = () => new Promise((done) => (arrive = () => done(native.apps)));
    });
    await fireEvent.click(screen.getByRole('button', { name: 'New profile' }));
    const field = screen.getByLabelText('App to add');
    for (const name of ['word', 'vim', 'WINWORD.EXE', 'calculator']) {
      await fireEvent.input(field, { target: { value: name } });
      await fireEvent.submit(field.closest('form')!);
    }
    const added = () =>
      screen.getAllByRole('button', { name: /^Remove / }).map((one) => one.ariaLabel);
    expect(added()).toContain('Remove word');
    arrive();
    await waitFor(() =>
      expect(added()).toEqual(['Remove vim', 'Remove WINWORD.EXE', 'Remove CalculatorApp.exe']),
    );
  });

  it('counts the hotkeys of a profile and leads to them', async () => {
    const { onhotkeys } = await setup((native) => {
      const hotkey = { action: 'run', value: 'calc', when: 'press' } as const;
      native.profiles.profiles[0]!.bindings = [
        { ...hotkey, trigger: 'F1', enabled: true },
        { ...hotkey, trigger: 'F2', enabled: false },
      ];
    });
    expect(screen.getByText('2 hotkeys, 1 of them turned off.')).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'Show them in the Hotkeys tab' }));
    expect(onhotkeys).toHaveBeenLastCalledWith(expect.objectContaining({ name: 'Default' }));
    await fireEvent.click(screen.getByRole('button', { name: 'New profile' }));
    expect(screen.getByText('No hotkeys of its own.')).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'Add some in the Hotkeys tab' }));
    expect(onhotkeys).toHaveBeenLastCalledWith(expect.objectContaining({ name: 'New profile' }));
  });

  it('has a profile for one website', async () => {
    const { native, toast } = await setup((native) => {
      native.profiles.profiles.push(newProfile('Web', { apps: ['firefox'] }));
    });
    expect(screen.queryByLabelText('Words in the title')).not.toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'New profile' }));
    const type = async (label: string, value: string, button: string) => {
      await fireEvent.input(screen.getByLabelText(label), { target: { value } });
      await fireEvent.click(screen.getByRole('button', { name: button }));
    };
    await type('App to add', 'firefox', 'Add app');
    expect(screen.getByText(/Every window. To have a profile for one website/)).toBeInTheDocument();
    for (const words of [' YouTube ', 'youtube', 'Film'])
      await type('Words in the title', words, 'Add words');
    const list = within(screen.getByRole('navigation', { name: 'Profiles' }));
    const item = list.getByRole('button', { name: /^New profile firefox/ });
    expect(item).toHaveTextContent('firefox with “YouTube” or “Film” in the title');
    await fireEvent.click(screen.getByRole('button', { name: 'Remove Film' }));
    await fireEvent.click(saveButton());
    await waitFor(() => expect(toast()).toBe('Changes saved.'));
    expect(native.profiles.profiles[2]).toMatchObject({
      apps: ['firefox'],
      titleWords: ['YouTube'],
    });
    // The whole app is still without a profile when only some of its windows have one.
    await fireEvent.click(screen.getByRole('button', { name: /^Web/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Remove firefox' }));
    expect(list.getByRole('button', { name: '+ firefox' })).toBeInTheDocument();
  });

  it('explains why profiles could not be saved and can revert', async () => {
    const { native, toast } = await setup();
    await fireEvent.click(screen.getByRole('button', { name: 'New profile' }));
    expect(screen.getByText(/only one profile can have none/)).toBeInTheDocument();
    native.rejectSave = 'profile "New profile": the command is empty';
    await fireEvent.click(saveButton());
    await waitFor(() =>
      expect(toast()).toBe('Could not save: profile "New profile": the command is empty'),
    );

    await fireEvent.click(screen.getByRole('button', { name: 'Revert' }));
    expect(screen.getByLabelText('Name')).toHaveValue('Default');
    expect(
      within(screen.getByRole('navigation')).queryByText('New profile', { selector: '.name' }),
    ).toBeNull();
    expect(saveButton()).toBeDisabled();
  });

  it('stays with a profile until told otherwise', async () => {
    const { native, toast } = await setup((native) => {
      native.profiles.profiles.push(newProfile('Games', { apps: ['game'] }));
    });
    const use = screen.getByRole('combobox', { name: 'Use' });
    await fireEvent.change(use, { target: { value: 'Games' } });
    await waitFor(() =>
      expect(screen.getByRole('status')).toHaveTextContent('Staying with Games for Code.exe.'),
    );
    await fireEvent.change(use, { target: { value: '' } });
    await waitFor(() => expect(native.status.pinned).toBe(false));
    native.rejectSave = 'busy';
    await fireEvent.change(use, { target: { value: 'Games' } });
    await waitFor(() => expect(toast()).toBe('busy'));
  });

  it('has the other hotkeys rest in an app', async () => {
    const { native } = await setup();
    const box = () => screen.queryByLabelText("Only this profile's hotkeys");
    expect(box(), 'there is nothing to rest in the default profile').not.toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: '+ Code.exe' }));
    expect(screen.getByText(/text shortcuts work here, too/)).toBeInTheDocument();
    await fireEvent.click(box()!);
    expect(screen.getByText(/lighting still applies, and automations go on/)).toBeInTheDocument();
    await fireEvent.click(saveButton());
    await waitFor(() => expect(native.profiles.profiles[1]?.onlyOwnHotkeys).toBe(true));
    expect(native.profiles.profiles[0]?.onlyOwnHotkeys).toBe(false);

    native.setStatus({ profile: 'Code', onlyOwnHotkeys: true });
    await waitFor(() =>
      expect(screen.getByRole('status')).toHaveTextContent(
        'Using Code for Code.exe. Only its own hotkeys work now.',
      ),
    );
  });

  it('lights the keys with hotkeys when the firmware can', async () => {
    const { native } = await setup((native) => {
      const { lightsStatus } = native;
      native.lightsStatus = async () => ({
        ...(await lightsStatus.call(native)),
        singleKeys: true,
      });
    });
    await fireEvent.click(screen.getByLabelText('Light the keys that have hotkeys'));
    await fireEvent.click(screen.getByLabelText('Keep the others dark'));
    await fireEvent.click(saveButton());
    await waitFor(() =>
      expect(native.profiles.profiles[0]?.hotkeyLight).toEqual({ color: '#ffffff', only: false }),
    );
  });

  it('keeps hotkeys that switch to a profile when it is renamed', async () => {
    const { native } = await setup((native) => {
      native.profiles.profiles[0]!.bindings = [
        { trigger: 'F9', action: 'profile', value: 'Default', when: 'press', enabled: true },
      ];
      native.profiles.macros = [{ name: 'Back', text: '{do profile Default on}' }];
    });
    await fireEvent.input(screen.getByLabelText('Name'), { target: { value: 'Everywhere' } });
    await fireEvent.click(saveButton());
    await waitFor(() => expect(native.profiles.profiles[0]?.bindings[0]?.value).toBe('Everywhere'));
    expect(native.profiles.macros[0]?.text).toBe('{do profile Everywhere on}');
  });

  it('captures the current lighting for a profile', async () => {
    await setup();
    await fireEvent.click(screen.getByRole('button', { name: 'Use current lighting' }));
    expect(screen.getByText(/brightness \d+%/)).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'Clear lighting' }));
    expect(screen.getByText("The keyboard's own lighting.")).toBeInTheDocument();
  });

  it('makes a profile follow the screen, as set up in Screen colour', async () => {
    const { native, toast } = await setup();
    const card = within(screen.getByRole('region', { name: 'Screen colour' }));
    const display = card.getByLabelText('Display');
    await waitFor(() =>
      expect(
        within(display)
          .getAllByRole('option')
          .map((o) => o.textContent),
      ).toEqual(['Display 1: DP-1, 2560×1440 (primary)', 'Display 2: HDMI-1, 1920×1080']),
    );

    await fireEvent.click(screen.getByLabelText("Match the screen's colour"));
    await fireEvent.change(display, { target: { value: '1' } });
    await fireEvent.change(card.getByLabelText('Colour'), { target: { value: 'average' } });
    await fireEvent.input(card.getByLabelText(/Updates per second/), { target: { value: '20' } });
    await fireEvent.click(card.getByLabelText("Follow the screen's brightness too"));
    expect(card.getByText('Updates per second: 20')).toBeInTheDocument();

    await fireEvent.click(saveButton());
    await waitFor(() => expect(toast()).toBe('Changes saved.'));
    expect(native.profiles.profiles[0]?.matchScreen).toBe(true);
    expect(native.profiles.screen).toMatchObject({
      display: 1,
      mode: 'average',
      rate: 20,
      followBrightness: true,
      color: [3, 4],
      brightness: [3, 1],
      solid: { command: [3, 2], value: [1] },
    });

    native.setStatus({ screen: true });
    await waitFor(() =>
      expect(screen.getByRole('status')).toHaveTextContent(
        'Using Default for Code.exe, following the screen.',
      ),
    );
  });

  it('explains when the screen cannot be followed', async () => {
    const problem = 'following the screen needs an X11 session; Wayland does not allow it';
    await setup((native) => (native.displaysError = problem));
    expect(await screen.findByText(problem)).toBeInTheDocument();
    expect(screen.getByRole('option', { name: 'Display 1 (not connected)' })).toBeInTheDocument();
  });

  describe('with a profile from a file', () => {
    const hotkey = (trigger: string, change: Partial<Binding>): Binding => ({
      trigger,
      action: 'open',
      value: 'zoom',
      when: 'press',
      enabled: true,
      ...change,
    });
    const theirs = {
      profile: newProfile('Code', {
        apps: ['code', 'vim'],
        bindings: [
          hotkey('F1', { action: 'run', value: 'del \u202e*' }),
          hotkey('F2', { action: 'play', value: 'Greeting', when: 'hold' }),
          hotkey('F3', { action: 'window', value: 'left' }),
          hotkey('F4', { action: 'profile', value: 'Work' }),
        ],
      }),
      macros: [{ name: 'Greeting', text: 'Hello{do open https://example.com}' }],
      scenes: [],
    };
    it('leaves the microphone alone unless the user agrees', async () => {
      await setup();
      const bindings = [
        hotkey('F1', { action: 'talk', value: 'push' }),
        hotkey('F2', { action: 'talk', value: 'mute' }),
      ];
      const profile = newProfile('Calls', { apps: ['zoom'], bindings });
      await choose(JSON.stringify(shareProfile({ profile, macros: [], scenes: [] })));
      const dialog = within(await screen.findByRole('dialog'));
      const microphone = dialog.getByRole('list', { name: 'Turns the microphone on' });
      expect(within(microphone).getByRole('checkbox')).not.toBeChecked();
      expect(dialog.getByLabelText(/^F2/)).toBeChecked();
    });

    it('says that a key does nothing which an older version switched off', async () => {
      await setup();
      const bindings = [hotkey('F1', { action: 'macro', value: '' })];
      const profile = newProfile('Work', { apps: ['vim'], bindings });
      await choose(JSON.stringify(shareProfile({ profile, macros: [], scenes: [] })));
      const dialog = within(await screen.findByRole('dialog'));
      const others = dialog.getByRole('list', { name: 'Other hotkeys' });
      expect(others).toHaveTextContent('Does nothing, and no app gets the key');
    });

    it('leaves names alone that are not in the list of apps', async () => {
      await setup();
      const bindings = [
        hotkey('F1', { value: 'logoff' }),
        hotkey('F2', { value: 'Word' }),
        hotkey('F3', { value: 'https://example.com' }),
      ];
      const profile = newProfile('Work', { apps: ['vim'], bindings });
      await choose(JSON.stringify(shareProfile({ profile, macros: [], scenes: [] })));
      const dialog = within(await screen.findByRole('dialog'));
      const commands = dialog.getByRole('list', { name: 'Can run commands' });
      expect(within(commands).getByRole('checkbox', { name: /^F1/ })).not.toBeChecked();
      expect(within(commands).getAllByRole('checkbox')).toHaveLength(1);
      expect(dialog.getByLabelText(/^F2/)).toBeChecked();
      expect(dialog.getByLabelText(/^F3/)).toBeChecked();
    });

    const choose = (text: string) =>
      fireEvent.change(screen.getByLabelText('Profile file to import'), {
        target: { files: [new File([text], 'code.json')] },
      });
    const mine = (native: FakeNative) => {
      native.profiles.profiles.push(newProfile('Code', { apps: ['Code.exe', 'codium'] }));
      native.profiles.macros = [{ name: 'Greeting', text: 'Mine' }];
    };

    it('says what it does, and adds it once the user agrees', async () => {
      const { native, toast } = await setup(mine);
      await choose(JSON.stringify(shareProfile(theirs)));
      const dialog = within(await screen.findByRole('dialog'));
      expect(dialog.getByRole('heading', { name: /“Code \(2\)”/ })).toBeInTheDocument();

      const commands = within(dialog.getByRole('list', { name: 'Can run commands' }));
      expect(commands.getByText('del ‹202e›*')).toBeInTheDocument();
      // It types into what it has opened.
      expect(commands.getByText('https://example.com')).toBeInTheDocument();
      expect(commands.getByText('Hello')).toBeInTheDocument();
      expect(dialog.getByRole('list', { name: 'Other hotkeys' })).toHaveTextContent('Left half');
      expect(dialog.getByRole('list', { name: 'Left out' })).toHaveTextContent(
        'F4: there is no profile called “Work”',
      );
      expect(dialog.getByRole('list', { name: 'Comes with it' })).toHaveTextContent('Greeting (2)');
      expect(native.profiles.profiles).toHaveLength(2);

      const [command, greeting] = commands.getAllByRole('checkbox');
      expect(command).not.toBeChecked();
      expect(dialog.getByLabelText(/^F3/)).toBeChecked();
      await fireEvent.click(greeting!);

      native.rejectSave = 'profile "Code (2)": unknown key "F99"';
      await fireEvent.click(dialog.getByRole('button', { name: 'Add profile' }));
      expect(await dialog.findByRole('alert')).toHaveTextContent(
        'Nothing was added: profile "Code',
      );
      expect(native.profiles.profiles).toHaveLength(2);

      const add = dialog.getByRole('button', { name: 'Add profile' });
      await Promise.all([fireEvent.click(add), fireEvent.click(add)]);
      await waitFor(() => expect(toast()).toBe('Added the profile “Code (2)”.'));
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
      expect(screen.getByLabelText('Name')).toHaveValue('Code (2)');
      expect(native.profiles.profiles).toHaveLength(3);
      const added = native.profiles.profiles[2]!;
      // The app stays with the profile that has it.
      expect(added.apps).toEqual(['vim']);
      expect(added.bindings.map(({ value, enabled }) => [value, enabled])).toEqual([
        ['del \u202e*', false],
        ['Greeting (2)', true],
        ['left', true],
      ]);
      expect(native.profiles.macros.map(({ text }) => text)).toEqual([
        'Mine',
        theirs.macros[0]!.text,
      ]);
      expect(saveButton()).toBeDisabled();
    });

    it("says when it has the user's own hotkeys rest, and lets them keep those", async () => {
      const { native } = await setup();
      const add = async (change: Partial<typeof theirs.profile>, keep = false) => {
        const profile = { ...theirs.profile, onlyOwnHotkeys: true, ...change };
        await choose(JSON.stringify(shareProfile({ ...theirs, profile })));
        const dialog = within(await screen.findByRole('dialog'));
        expect(
          dialog.getByRole('heading', { name: 'Your own hotkeys rest there' }),
        ).toBeInTheDocument();
        const box = dialog.getByLabelText("Only this profile's hotkeys");
        expect(box).toBeChecked();
        if (keep) await fireEvent.click(box);
        const named = dialog.queryByLabelText('App it is for');
        if (named) await fireEvent.input(named, { target: { value: 'gimp' } });
        const count = native.profiles.profiles.length;
        await fireEvent.click(dialog.getByRole('button', { name: 'Add profile' }));
        await waitFor(() => expect(native.profiles.profiles).toHaveLength(count + 1));
        return native.profiles.profiles.at(-1);
      };
      expect(await add({})).toMatchObject({ onlyOwnHotkeys: true });
      expect(await add({ apps: ['vlc'] }, true)).toMatchObject({ onlyOwnHotkeys: false });
      expect(await add({ apps: [] })).toMatchObject({ apps: ['gimp'], onlyOwnHotkeys: true });
    });

    it('says nothing of that when it is for every app, where it means nothing', async () => {
      const { native } = await setup((native) => (native.profiles.profiles = []));
      const profile = { ...theirs.profile, apps: [], onlyOwnHotkeys: true };
      await choose(JSON.stringify(shareProfile({ ...theirs, profile })));
      const dialog = within(await screen.findByRole('dialog'));
      expect(dialog.queryByLabelText("Only this profile's hotkeys")).not.toBeInTheDocument();
      await fireEvent.click(dialog.getByRole('button', { name: 'Add profile' }));
      await waitFor(() => expect(native.profiles.profiles).toHaveLength(1));
      expect(native.profiles.profiles[0]?.onlyOwnHotkeys).toBe(false);
    });

    it('takes an app from another profile only when asked to', async () => {
      const { native } = await setup(mine);
      await choose(JSON.stringify(shareProfile(theirs)));
      const dialog = within(await screen.findByRole('dialog'));
      await fireEvent.click(dialog.getByLabelText('Take code from your profile “Code”'));
      await fireEvent.click(dialog.getByRole('button', { name: 'Add profile' }));
      await waitFor(() => expect(native.profiles.profiles).toHaveLength(3));
      expect(native.profiles.profiles.map(({ apps }) => apps)).toEqual([
        [],
        ['codium'],
        ['code', 'vim'],
      ]);
    });

    it('leaves an app to its profile when it is only for some windows', async () => {
      const { native } = await setup(mine);
      const titleWords = ['rust\u202evia'];
      const some = { ...theirs, profile: { ...theirs.profile, titleWords } };
      await choose(JSON.stringify(shareProfile(some)));
      const dialog = within(await screen.findByRole('dialog'));
      expect(dialog.getByText(/^Only in windows/)).toHaveTextContent(
        'Only in windows with “rust‹202e›via” in the title. There it goes before your profile “Code”.',
      );
      expect(dialog.queryByLabelText(/^Take code/)).not.toBeInTheDocument();
      await fireEvent.click(dialog.getByRole('button', { name: 'Add profile' }));
      await waitFor(() => expect(native.profiles.profiles).toHaveLength(3));
      expect(native.profiles.profiles[1]?.apps).toEqual(['Code.exe', 'codium']);
      expect(native.profiles.profiles[2]).toMatchObject({ apps: ['code', 'vim'], titleWords });
    });

    it('names every profile that an app would be taken from', async () => {
      const { native } = await setup((native) => {
        const video = { apps: ['code', 'firefox'], titleWords: ['YouTube', 'Film'] };
        const mail = { apps: ['code', 'thunderbird'], titleWords: ['Mail'] };
        native.profiles.profiles.push(newProfile('Video', video), newProfile('Mail', mail));
      });
      const titleWords = ['YouTube', 'Mail'];
      const both = { ...theirs, profile: { ...theirs.profile, titleWords } };
      await choose(JSON.stringify(shareProfile(both)));
      const dialog = within(await screen.findByRole('dialog'));
      await fireEvent.click(
        dialog.getByLabelText('Take code from your profiles “Video” and “Mail”'),
      );
      await fireEvent.click(dialog.getByRole('button', { name: 'Add profile' }));
      await waitFor(() => expect(native.profiles.profiles).toHaveLength(4));
      expect(native.profiles.profiles.map(({ apps }) => apps)).toEqual([
        [],
        ['firefox'],
        ['thunderbird'],
        ['code', 'vim'],
      ]);
    });

    it('asks for an app when it would be for every app', async () => {
      const { native } = await setup();
      const everywhere = { ...theirs, profile: { ...theirs.profile, apps: [] } };
      await choose(JSON.stringify(shareProfile(everywhere)));
      const dialog = within(await screen.findByRole('dialog'));
      const add = dialog.getByRole('button', { name: 'Add profile' });
      expect(dialog.getByRole('alert')).toHaveTextContent('Say which app it is for.');
      expect(add).toBeDisabled();
      await fireEvent.input(dialog.getByLabelText('App it is for'), { target: { value: 'gimp' } });
      await fireEvent.click(add);
      await waitFor(() => expect(native.profiles.profiles[1]?.apps).toEqual(['gimp']));
    });

    it('adds nothing when the user does not agree, or the file is none', async () => {
      const { native, toast } = await setup();
      const before = structuredClone(native.profiles);
      await choose(JSON.stringify(shareProfile(theirs)));
      await fireEvent.click(await screen.findByRole('button', { name: 'Cancel' }));
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

      await choose('{');
      await waitFor(() =>
        expect(toast()).toMatch(/import “code.json”: The file is not valid JSON/),
      );
      await choose(JSON.stringify({ ...shareProfile(theirs), version: 2 }));
      await waitFor(() => expect(toast()).toMatch(/newer version of rust-via/));
      await choose(' '.repeat(200_001));
      await waitFor(() => expect(toast()).toMatch(/too large/));
      expect(native.profiles).toEqual(before);
      expect(saveButton()).toBeDisabled();
    });

    it('writes one with what it uses', async () => {
      const download = vi.spyOn(files, 'downloadJson').mockImplementation(() => undefined);
      const { toast } = await setup((native) => {
        native.profiles.profiles[0]!.bindings = [
          hotkey('F1', { action: 'play', value: 'Hi' }),
          // What is not finished stays here, as nobody else could finish it.
          hotkey('F2', { action: 'open', value: '' }),
        ];
        native.profiles.macros = ['Hi', 'Private'].map((name) => ({ name, text: name }));
      });
      await fireEvent.click(screen.getByRole('button', { name: 'Export…' }));
      const [name, data] = download.mock.calls[0]!;
      expect(name).toMatch(/^default-.*\.json$/);
      expect(data).toMatchObject({ version: 1, macros: [{ name: 'Hi', text: 'Hi' }], scenes: [] });
      expect(data).toHaveProperty('profile.bindings.length', 1);
      expect(toast()).toContain('Look it over before you pass it on');
      download.mockRestore();
    });
  });

  it('deletes a profile after asking', async () => {
    const { confirm } = await setup();
    await fireEvent.click(screen.getByRole('button', { name: '+ Code.exe' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Delete profile' }));
    expect(confirm.current?.title).toBe('Delete "Code"?');
    confirm.answer(true);
    await waitFor(() => expect(screen.getByLabelText('Name')).toHaveValue('Default'));
  });
});
