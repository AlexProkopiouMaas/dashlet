# README app images

The PNGs are app-only captures of the compiled Svelte UI, not captures of a user's Windows desktop. `scripts/capture-readme.mjs` supplies a fixed mock Tauri bridge with synthetic metrics, generic **Drive 1 / Drive 2** labels, and **Demo track / Sample artist** metadata. It never reads live machine statistics, application settings, media sessions or the Recycle Bin.

The browser uses a fresh isolated context. Every request is intercepted and fulfilled from `dashlet/build`; no web server is started and no external page is contacted. The captures are cropped to the app panel, excluding browser chrome, desktop wallpaper and taskbar icons. Native Windows window behavior is not represented or validated by these images.

To regenerate on Windows with Microsoft Edge installed, build the frontend and install Playwright in a separate tools directory:

```powershell
npm --prefix dashlet run build
npm install --prefix "$env:TEMP\dashlet-readme-tools" playwright
$env:DASHLET_PLAYWRIGHT_MODULE = "$env:TEMP\dashlet-readme-tools\node_modules\playwright\index.mjs"
node scripts/capture-readme.mjs
```

Playwright is a documentation capture tool, not a runtime or project dependency. Inspect all three images before committing them, and keep the sample-data caption in the main README.
