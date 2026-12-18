// Render the latest Rust exports. The agent never needs to steer the viewer by hand.
const fs = require('node:fs');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { unzipSync } = require('fflate');
const { chromium } = require('playwright-core');
const { devDependencies } = require('./package.json');

const usage = 'node preview.js <asset> [--levels 0 4] [--size 640]';
const output = path.join(__dirname, 'output');
const views = [['Three-quarter', 34, 67], ['Front', 0, 90], ['Side', 90, 90], ['Back', 180, 90]];

function inputs(stem, args) {
  if (!/^[a-zA-Z0-9_-]+$/.test(stem || '') || stem.startsWith('-')) throw Error(usage);
  let size = 640;
  const levels = new Set();
  while (args.length) {
    const flag = args.shift();
    if (flag === '--size') size = Number(args.shift());
    else if (flag === '--levels' && /^[0-4]$/.test(args[0])) {
      while (/^[0-4]$/.test(args[0])) levels.add(Number(args.shift()));
    } else throw Error(usage);
  }
  if (!Number.isInteger(size) || size < 128 || size > 1024) throw Error('Use --size 128 to 1024.');

  const zip = path.join(output, `${stem}.materials.zip`);
  if (!fs.existsSync(zip)) throw Error(`Build first: cargo run --release --locked -- ${stem}`);
  const manifest = unzipSync(fs.readFileSync(zip), { filter: f => f.name === 'manifest.json' });
  if (!manifest['manifest.json']) throw Error('Missing material manifest.');
  const { version, models } = JSON.parse(new TextDecoder().decode(manifest['manifest.json']));
  if (version !== 1 || !models) throw Error('Unsupported material manifest.');
  const name = level => `${stem}_lod${level}.glb`;
  const selected = levels.size ? [...levels].sort() : [0, 1, 2, 3, 4].filter(i => models[name(i)]);
  if (!selected.length) throw Error(`No levels found for ${stem}.`);
  const files = selected.map(i => {
    const file = path.join(output, name(i));
    if (!models[name(i)] || !fs.existsSync(file)) throw Error(`Missing ${name(i)}. Rebuild ${stem}.`);
    return file;
  });
  return { size, selected, files: [zip, ...files] };
}

async function sheet(browser, stem, { size, selected, files }) {
  const page = await browser.newPage({ viewport: { width: size, height: size }, locale: 'en-US' });
  page.setDefaultTimeout(15000);
  // Use the viewer's exact package loader, materials, lighting and shadows offline.
  const libraries = new Map();
  for (const [pkg, file] of [['fflate', 'umd/index.js'], ['@google/model-viewer', 'dist/model-viewer.min.js']]) {
    const url = `https://cdn.jsdelivr.net/npm/${pkg}@${devDependencies[pkg]}/${file}`;
    libraries.set(url, path.join(__dirname, 'node_modules', pkg, file));
  }
  await page.route('https://**', route => {
    const file = libraries.get(route.request().url());
    if (!file) return route.abort();
    return route.fulfill({ path: file, contentType: 'text/javascript',
      headers: { 'Access-Control-Allow-Origin': '*' } });
  });
  await page.goto(pathToFileURL(path.join(__dirname, 'index.html')).href);
  await page.evaluate(() => {
    const renderer = customElements.get('model-viewer');
    if (!renderer || !window.fflate) throw Error('Check npm ci and the viewer dependency versions.');
    renderer.minimumRenderScale = 1;
  });
  await page.setInputFiles('#file', files);

  const rows = [];
  for (const level of selected) {
    if (rows.length) await page.selectOption('#lod', String(level));
    await page.waitForFunction(name => document.querySelector('#file-error').textContent ||
      (document.querySelector('model-viewer').alt === name && !document.querySelector('#triangles').hidden),
      `${stem}_lod${level}.glb`);
    const error = await page.textContent('#file-error');
    if (error) throw Error(error);
    // Preserve the first level's camera distance, target and field of view on every row.
    const row = await page.evaluate(async ({ views, camera }) => {
      const model = document.querySelector('model-viewer');
      const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
      if (!camera) {
        const { x, y, z } = model.getCameraTarget();
        camera = { radius: model.getCameraOrbit().radius * 1.1, target: `${x}m ${y}m ${z}m`,
          field: model.getFieldOfView() };
      }
      model.maxCameraOrbit = `auto auto ${camera.radius * 2}m`;
      model.cameraTarget = camera.target;
      model.fieldOfView = `${camera.field}deg`;
      const images = [];
      for (const [, angle, polar] of views) {
        model.cameraOrbit = `${angle}deg ${polar}deg ${camera.radius}m`;
        model.jumpCameraToGoal();
        await model.updateComplete;
        await frame();
        await frame();
        images.push(model.toDataURL());
      }
      return { camera, images, background: getComputedStyle(model).background,
        count: document.querySelector('#triangles').value };
    }, { views, camera: rows[0]?.camera });
    rows.push({ ...row, level });
  }

  // Composite transparent captures on the viewer backdrop without its controls.
  const width = 4 * size + 50;
  const height = 42 + rows.length * (size + 38);
  await page.setViewportSize({ width, height });
  await page.evaluate(async ({ rows, views, size, stem }) => {
    document.body.replaceChildren();
    document.body.style.cssText = `display:grid;grid-template-columns:repeat(4,${size}px);
      gap:10px;padding:10px;background:#151c23;color:#dae6ee;font:15px/18px system-ui`;
    function label(text, wide) {
      const div = document.createElement('div');
      div.textContent = text;
      if (wide) div.style.cssText = 'grid-column:1/-1;color:#8ed8ce';
      document.body.append(div);
    }
    for (const [view] of views) label(view);
    for (const { level, count, images, background } of rows) {
      label(`${stem}   /   LOD${level}   /   ${count}`, true);
      for (const src of images) {
        const image = new Image(size, size);
        image.style.background = background;
        image.src = src;
        document.body.append(image);
        await image.decode();
      }
    }
  }, { rows, views, size, stem });
  return page.screenshot({ type: 'jpeg', quality: 92 });
}

async function main(stem, args) {
  if (stem === '--help') return console.log(usage);
  const options = inputs(stem, args);
  const channel = fs.existsSync(chromium.executablePath()) ? 'chromium' : 'chrome';
  const browser = await chromium.launch({ channel }).catch(error => {
    throw Error(`Could not start ${channel}. Try npx playwright-core install chromium.\n${error.message}`);
  });
  try {
    const jpeg = await sheet(browser, stem, options);
    const result = path.join(output, `${stem}.preview.jpg`);
    fs.writeFileSync(result, jpeg);
    console.log(result);
  } finally {
    await browser.close();
  }
}

main(process.argv[2], process.argv.slice(3)).catch(error => {
  console.error(error.message);
  process.exitCode = 1;
});
