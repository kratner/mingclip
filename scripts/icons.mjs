// Builds MingClip's icons from branding/mingclip.svg (the Four Ounces product-icon grid: 128, tile radius 28,
// stroke 10, cream glyph on its own ground; forest #2D5E3E, cream at 6.4:1).
//
//   node scripts/icons.mjs        (npm run icons)
//
// Writes:
//   branding/app-icon-1024.png         824 px tile centred on a 1024 canvas (Apple's icon grid)
//   src-tauri/icons/tray-template.png  44 px black glyph for the menu bar (a template image macOS recolours)
//   src-tauri/icons/tray-windows.png   the same glyph in Four Ounces gold, for the Windows taskbar
//   src-tauri/icons/*                  every app icon size, from the 1024 PNG, by `tauri icon`
import { readFileSync, writeFileSync, rmSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import path from 'node:path';
import { Resvg } from '@resvg/resvg-js';

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const svg = readFileSync(path.join(root, 'branding/mingclip.svg'), 'utf8');
const tile = svg.replace(/^<svg[^>]*>/, '').replace(/<\/svg>\s*$/, '').replace(/<title>.*?<\/title>/, '');

const appIcon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <g transform="translate(100 100) scale(${824 / 128})">${tile}</g></svg>`;
const appIconPath = path.join(root, 'branding/app-icon-1024.png');
writeFileSync(appIconPath, new Resvg(appIcon, { fitTo: { mode: 'width', value: 1024 } }).render().asPng());
console.log('wrote branding/app-icon-1024.png');

// Menu bar: the glyph alone (no tile), a bit heavier so it holds up at 22 pt.
const glyph = (color) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="18 14 92 100">
  <g fill="none" stroke="${color}" stroke-width="11" stroke-linecap="round" stroke-linejoin="round">
    <path d="M44 32 H38 Q30 32 30 40 V98 Q30 106 38 106 H90 Q98 106 98 98 V40 Q98 32 90 32 H84"/>
    <rect x="48" y="22" width="32" height="20" rx="6"/><path d="M46 64 H82 M46 84 H70"/></g></svg>`;
writeFileSync(path.join(root, 'src-tauri/icons/tray-template.png'),
  new Resvg(glyph('#000'), { fitTo: { mode: 'height', value: 44 } }).render().asPng());
writeFileSync(path.join(root, 'src-tauri/icons/tray-windows.png'),
  new Resvg(glyph('#C9A24A'), { fitTo: { mode: 'height', value: 44 } }).render().asPng());
console.log('wrote src-tauri/icons/tray-template.png, tray-windows.png');

execFileSync('npx', ['tauri', 'icon', appIconPath], { cwd: root, stdio: 'inherit' });
for (const d of ['android', 'ios']) rmSync(path.join(root, 'src-tauri/icons', d), { recursive: true, force: true });
