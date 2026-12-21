export type Provider = 'claude' | 'codex';

export interface UsageSettings {
  mode: 'off' | Provider | 'split' | 'auto';
  metric: 'primary' | 'secondary' | 'task';
  remaining: boolean;
  warning: number;
  critical: number;
  colors: [string, string, string];
}

export const DEFAULT_USAGE: UsageSettings = {
  mode: 'off',
  metric: 'primary',
  remaining: false,
  warning: 70,
  critical: 90,
  colors: ['#28d889', '#ffb429', '#ff4057'],
};

interface Limit {
  used: number;
  reset: number | null;
}
interface Limits {
  primary: Limit | null;
  secondary: Limit | null;
  at: number;
}
interface Task {
  progress: number | null;
  at: number;
}

export interface UsageStatus {
  settings: UsageSettings;
  output: 'idle' | 'unsupported' | 'ready' | 'showing' | 'error';
  paused: boolean;
  resting: boolean;
  executable: string;
  problem: string | null;
  readings: {
    active: Provider | null;
    claude: Limits;
    codex: Limits;
    claudeTask: Task | null;
    codexTask: Task | null;
  };
}

export function sampleUsage(): UsageStatus {
  const quota = (used: number) => ({ used, reset: null });
  return {
    settings: structuredClone(DEFAULT_USAGE),
    output: 'idle',
    paused: false,
    resting: false,
    executable: 'rust-via',
    problem: null,
    readings: {
      active: 'claude',
      claude: { primary: quota(35), secondary: quota(74), at: 0 },
      codex: { primary: quota(92), secondary: quota(48), at: 0 },
      claudeTask: { at: 0, progress: null },
      codexTask: { at: 0, progress: 60 },
    },
  };
}

export interface Meter {
  name: string;
  label: string;
  color: string;
  fill: number;
  busy: boolean;
  reset: number | null;
}

export function meters(settings: UsageSettings, data: UsageStatus['readings']): Meter[] {
  const { mode, metric, remaining, colors } = settings;
  const source = mode === 'auto' ? data.active : mode;
  const providers: Provider[] =
    source === 'split' ? ['claude', 'codex'] : !source || source === 'off' ? [] : [source];
  return providers.map((provider) => {
    const name = provider === 'claude' ? 'Claude' : 'Codex';
    const blank = { name, color: colors[0], fill: 0, busy: false, reset: null, label: 'No data' };
    if (metric === 'task') {
      const task = data[provider === 'claude' ? 'claudeTask' : 'codexTask'];
      if (!task) return { ...blank, label: 'Idle' };
      return task.progress === null
        ? { ...blank, busy: true, label: 'Working' }
        : { ...blank, fill: task.progress, label: `${task.progress}% complete` };
    }
    const limit = data[provider][metric];
    if (!limit) return blank;
    const { used, reset } = limit;
    const fill = remaining ? 100 - used : used;
    const color = colors[used >= settings.critical ? 2 : used >= settings.warning ? 1 : 0];
    return {
      name,
      color,
      fill,
      reset,
      busy: false,
      label: `${fill}% ${remaining ? 'remaining' : 'used'}`,
    };
  });
}

/** Only generate examples. Never modify the user's existing hooks or status line. */
export function usageSetup(executable: string, provider: Provider): string {
  const path = executable.replaceAll('\\', '/').replace(/["$`]/g, '\\$&');
  const command = (action: string) => ({
    type: 'command',
    command: `"${path}" --usage ${provider} ${action}`,
  });
  const hook = (action: string) => [{ hooks: [command(action)] }];
  const ending = provider === 'codex' ? { Interrupt: hook('done') } : { StopFailure: hook('done') };
  return JSON.stringify(
    {
      ...(provider === 'claude' ? { statusLine: command('status') } : {}),
      hooks: {
        UserPromptSubmit: hook('busy'),
        Stop: hook('done'),
        SessionEnd: hook('done'),
        ...ending,
      },
    },
    null,
    2,
  );
}
