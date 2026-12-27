/** Whether this is Windows, which keeps some shortcuts to itself. */
export const onWindows = (): boolean => /windows/i.test(navigator.userAgent);
