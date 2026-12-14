// Renders the app icon: the window favicon and the source image that `tauri icon`
// turns into the desktop app's .ico, .icns and PNGs. The SVG below is the single
// source of truth; run after changing it:
//   docker compose run --rm e2e node scripts/generate-icons.mjs
//   docker compose run --rm dev npx tauri icon src-tauri/icons/app-icon.png
import { writeFile } from 'node:fs/promises';
import { chromium } from '@playwright/test';

const SIZE = 1024;
const FAVICON = new URL('../public/favicon.svg', import.meta.url);
const APP_ICON = new URL('../src-tauri/icons/app-icon.png', import.meta.url);

/** A keycap above a glowing light bar. */
const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#202637"/>
      <stop offset="1" stop-color="#0b0d13"/>
    </linearGradient>
    <linearGradient id="cap" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#f6f7fb"/>
      <stop offset="1" stop-color="#cfd5e1"/>
    </linearGradient>
    <linearGradient id="bar" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0" stop-color="#ff5f7e"/>
      <stop offset="0.33" stop-color="#ffb457"/>
      <stop offset="0.66" stop-color="#3fe0b0"/>
      <stop offset="1" stop-color="#6f8cff"/>
    </linearGradient>
    <filter id="glow" x="-20%" y="-200%" width="140%" height="500%">
      <feGaussianBlur stdDeviation="16"/>
    </filter>
  </defs>
  <rect width="512" height="512" rx="112" fill="url(#bg)"/>
  <rect x="132" y="96" width="248" height="236" rx="48" fill="#8d97ab"/>
  <rect x="156" y="108" width="200" height="182" rx="34" fill="url(#cap)"/>
  <path d="M216 244V156l80 88v-88" fill="none" stroke="#1a1f2c" stroke-width="24"
    stroke-linecap="round" stroke-linejoin="round"/>
  <rect x="108" y="372" width="296" height="34" rx="17" fill="url(#bar)" filter="url(#glow)"/>
  <rect x="108" y="378" width="296" height="22" rx="11" fill="url(#bar)"/>
</svg>
`;

await writeFile(FAVICON, svg);
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: SIZE, height: SIZE } });
  await page.setContent(
    `<style>html,body{margin:0;background:transparent}svg{display:block}</style>` +
      svg.replace('<svg ', `<svg width="${SIZE}" height="${SIZE}" `),
  );
  await page.screenshot({ path: APP_ICON.pathname, omitBackground: true });
  console.warn('wrote public/favicon.svg and src-tauri/icons/app-icon.png');
} finally {
  await browser.close();
}
