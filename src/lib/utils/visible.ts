/**
 * Shows characters that nobody would see, or that turn the text after them around, so that
 * text from a stranger cannot look like something else.
 */
export const visible = (text: string): string =>
  text.replace(/[\p{C}\p{Z}\p{Default_Ignorable_Code_Point}\u2800]/gu, (char) => {
    if (char === ' ') return char;
    return char === '\n' ? '↵\n' : `‹${char.codePointAt(0)!.toString(16)}›`;
  });
