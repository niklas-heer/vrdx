// From the repo root: node assets/header/render.mjs
// Requires ImageMagick 7 and the Playwright / Chromium setup in website/README.md.
import { execFileSync } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';

const { chromium } = createRequire(new URL('../../website/build.mjs', import.meta.url))('playwright');
const formats = [
  ['../header.png', 2560, 1000],
  ['../social-preview.png', 1280, 640],
  ['../../website/public/social.png', 1200, 630],
];

const browser = await chromium.launch();
try {
  const page = await browser.newPage();
  await page.goto(new URL('index.html', import.meta.url).href);
  await page.evaluate(async () => {
    await Promise.all([...document.images].map(image => image.decode()));
    await Promise.all([...document.fonts].map(font => font.load()));
    await document.fonts.ready;
  });

  for (const [file, width, height] of formats) {
    await page.setViewportSize({ width, height });
    const input = await page.screenshot();
    // An indexed palette preserves the flat inks without adding dithering noise.
    const png = execFileSync('magick', [
      'png:-', '-strip', '-dither', 'None', '-colors', '256', '-depth', '8', 'PNG8:-',
    ], { input, maxBuffer: 8 * 1024 * 1024 });
    await writeFile(new URL(file, import.meta.url), png);
    console.log(`${file}  ${width}×${height}  ${png.length} bytes`);
  }
} finally {
  await browser.close();
}
