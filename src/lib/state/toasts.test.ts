import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Toasts from '../../components/common/Toasts.svelte';
import { ToastStore } from './toasts.svelte';

describe('ToastStore', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('takes messages away again, errors later', () => {
    const store = new ToastStore();
    store.push('success', 'Saved.');
    store.push('error', 'Failed.');
    const left = () => store.items.map(({ message }) => message);
    vi.advanceTimersByTime(3500);
    expect(left()).toEqual(['Failed.']);
    vi.advanceTimersByTime(3500);
    expect(left()).toEqual([]);
  });

  it('keeps one with a button while somebody is at it', async () => {
    const store = new ToastStore();
    render(Toasts, { props: { store } });
    const run = vi.fn();
    store.offer('success', 'Saved.', { label: 'Try it', run });
    const button = await vi.waitFor(() => screen.getByRole('button', { name: 'Try it' }));
    vi.advanceTimersByTime(9000);
    await fireEvent.focusIn(button);
    vi.advanceTimersByTime(60_000);
    expect(store.items).toHaveLength(1);
    await fireEvent.focusOut(button);
    vi.advanceTimersByTime(9000);
    expect(store.items).toHaveLength(1);
    // The mouse that leaves does not take it from whoever has the focus in it, nor the other way.
    const toast = screen.getByRole('status');
    await fireEvent.focusIn(button);
    await fireEvent.pointerEnter(toast);
    await fireEvent.pointerLeave(toast);
    vi.advanceTimersByTime(60_000);
    await fireEvent.pointerEnter(toast);
    await fireEvent.focusOut(button);
    vi.advanceTimersByTime(60_000);
    expect(store.items).toHaveLength(1);
    await fireEvent.click(button);
    expect(run).toHaveBeenCalledOnce();
    expect(store.items).toEqual([]);
  });
});
