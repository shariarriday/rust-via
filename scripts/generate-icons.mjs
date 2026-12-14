// Renders the app icon in every size the web app manifest and browsers need.
// The SVG below is the single source of truth; run after changing it:
//   docker compose run --rm e2e node scripts/generate-icons.mjs
//   docker compose run --rm dev npx tauri icon src-tauri/icons/app-icon.png
import { mkdir, writeFile } from 'node:fs/promises';
import { chromium } from '@playwright/test';

const PUBLIC = new URL('../public/', import.meta.url);

/**
 * A keycap above a glowing light bar.
 * `maskable` fills the whole square and keeps the artwork inside the central
 * safe zone, so launchers can crop it to any shape.
 */
function iconSvg({ maskable = false } = {}) {
  const artwork = `
    <rect x="132" y="96" width="248" height="236" rx="48" fill="#8d97ab"/>
    <rect x="156" y="108" width="200" height="182" rx="34" fill="url(#cap)"/>
    <path d="M216 244V156l80 88v-88" fill="none" stroke="#1a1f2c" stroke-width="24"
      stroke-linecap="round" stroke-linejoin="round"/>
    <rect x="108" y="372" width="296" height="34" rx="17" fill="url(#bar)" filter="url(#glow)"/>
    <rect x="108" y="378" width="296" height="22" rx="11" fill="url(#bar)"/>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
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
  <rect width="512" height="512" rx="${maskable ? 0 : 112}" fill="url(#bg)"/>
  ${maskable ? `<g transform="translate(256 256) scale(0.8) translate(-256 -256)">${artwork}</g>` : artwork}
</svg>
`;
}

const targets = [
  // Source for `tauri icon`, which makes the desktop app's .ico, .icns and PNGs.
  { file: '../src-tauri/icons/app-icon.png', size: 1024, maskable: false },
  { file: 'icons/icon-192.png', size: 192, maskable: false },
  { file: 'icons/icon-512.png', size: 512, maskable: false },
  { file: 'icons/maskable-512.png', size: 512, maskable: true },
  // iOS rounds the corners itself and does not support transparency.
  { file: 'icons/apple-touch-icon.png', size: 180, maskable: true },
];

await mkdir(new URL('icons/', PUBLIC), { recursive: true });
await mkdir(new URL('../src-tauri/icons/', PUBLIC), { recursive: true });
await writeFile(new URL('favicon.svg', PUBLIC), iconSvg());

const browser = await chromium.launch();
try {
  const page = await browser.newPage();
  for (const { file, size, maskable } of targets) {
    await page.setViewportSize({ width: size, height: size });
    const svg = iconSvg({ maskable }).replace('<svg ', `<svg width="${size}" height="${size}" `);
    await page.setContent(
      `<style>html,body{margin:0;background:transparent}svg{display:block}</style>${svg}`,
    );
    await page.screenshot({ path: new URL(file, PUBLIC).pathname, omitBackground: true });
    console.warn(`wrote public/${file}`);
  }
} finally {
  await browser.close();
}
