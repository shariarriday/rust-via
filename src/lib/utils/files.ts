/** Offers `data` as a downloadable JSON file. */
export function downloadJson(filename: string, data: unknown): void {
  const blob = new Blob([`${JSON.stringify(data, null, 2)}\n`], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.rel = 'noopener';
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 0);
}

/** Reads and parses a JSON file chosen by the user. */
export async function readJsonFile(file: Blob): Promise<unknown> {
  const text = await file.text();
  try {
    return JSON.parse(text) as unknown;
  } catch {
    throw new Error('The file is not valid JSON.');
  }
}

/** `NUT65` → `nut65-2026-12-14.json`. */
export function backupFilename(keyboardName: string, date = new Date()): string {
  const slug = keyboardName
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '');
  return `${slug || 'keyboard'}-${date.toISOString().slice(0, 10)}.json`;
}
