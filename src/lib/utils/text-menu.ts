/** Whether a right click is on a field to type in or on selected text, and so wants a menu for that. */
export function isOnText({ target, clientX: x, clientY: y }: MouseEvent): boolean {
  if (target instanceof Element && target.matches(':read-write')) return true;
  // What is selected in a field that can only be read is known to nobody but the field.
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLInputElement)
    return target.selectionStart !== target.selectionEnd;
  const selection = getSelection();
  if (!selection || selection.isCollapsed) return false;
  const lines = [...selection.getRangeAt(0).getClientRects()];
  return lines.some((at) => at.left <= x && x <= at.right && at.top <= y && y <= at.bottom);
}
