import { fileURLToPath } from 'node:url';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { svelteTesting } from '@testing-library/svelte/vite';
import { defineConfig } from 'vitest/config';

// Docker Desktop on Windows/macOS does not forward file-system events into
// containers, so the dev container opts into polling via this variable.
const usePolling = process.env.VITE_USE_POLLING === 'true';

export default defineConfig({
  // Relative asset URLs work both inside the desktop app and on any static host.
  base: './',
  plugins: [svelte(), svelteTesting()],
  resolve: {
    alias: {
      $lib: fileURLToPath(new URL('./src/lib', import.meta.url)),
    },
  },
  server: {
    host: true,
    port: 5173,
    strictPort: true,
    watch: usePolling ? { usePolling: true, interval: 250 } : undefined,
  },
  preview: {
    host: true,
    port: 4173,
    strictPort: true,
  },
  build: {
    target: 'es2022',
    rolldownOptions: { input: ['index.html', 'overlay.html'] },
  },
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    // A busy machine takes long for the first test of a file. It has to be longer than a search
    // takes (see the setup file), or nobody gets to read what was not found.
    testTimeout: 20_000,
    include: ['src/**/*.test.ts'],
    restoreMocks: true,
    coverage: {
      provider: 'v8',
      include: ['src/**/*.{ts,svelte}'],
      exclude: [
        'src/**/*.test.ts',
        'src/test/**',
        'src/main.ts',
        'src/overlay.ts',
        'src/**/*.d.ts',
      ],
      reporter: ['text-summary', 'text', 'html', 'lcov'],
      // The build fails if coverage drops below these levels.
      thresholds: { statements: 90, branches: 78, functions: 90, lines: 92 },
    },
  },
});
