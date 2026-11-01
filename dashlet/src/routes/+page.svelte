<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';

  type Probe = { cpu_percent:number; memory_used:number; memory_total:number; drives:{name:string;total:number;available:number}[]; media:{available:boolean;title:string;artist:string;source:string;message:string}; audio:{volume:number;muted:boolean;available:boolean;message:string}; recycle_bin:{available:boolean;items:number;bytes:number;message:string} };
  let probe = $state<Probe | null>(null);
  let error = $state('');
  let probeError = $state('');
  let pinned = $state(false);
  let minimal = $state(true);
  let history = $state<number[]>(Array(48).fill(0));
  const gb = (n:number) => `${(n / 1073741824).toFixed(1)} GB`;
  const mediaLabel = (media: Probe['media']) => {
    const track = [media.title, media.artist].filter(value => value.trim()).join(' · ');
    const source = media.source.trim();
    return [track || 'Media session active', source].filter(Boolean).join(' · ');
  };
  async function refresh() {
    try {
      probe = await invoke<Probe>('system_probe');
      history = [...history.slice(1), probe.cpu_percent];
      probeError = '';
    } catch (e) { probeError = String(e); }
  }
  async function setMode(mode:string) {
    error = '';
    try { await invoke('set_panel_size', { minimal: false }); await invoke('set_pin_mode', { mode }); pinned = true; minimal = false; }
    catch (e) { error = String(e); }
  }
  async function unpin() {
    error = '';
    try { await invoke('set_pin_mode', { mode: 'popup' }); await invoke('set_panel_size', { minimal: true }); pinned = false; minimal = true; }
    catch (e) { error = String(e); }
  }
  async function toggleMinimal() {
    const next = !minimal;
    error = '';
    try { await invoke('set_panel_size', { minimal: next }); minimal = next; }
    catch (e) { error = String(e); }
  }
  async function openBin() {
    error = '';
    try { await invoke('open_recycle_bin'); } catch (e) { error = String(e); }
  }
  async function emptyBin() {
    const count = probe?.recycle_bin.items ?? 0;
    error = '';
    try {
      await invoke('set_popup_dialog', { open: true });
      let confirmed = false;
      try { confirmed = confirm(`Permanently delete ${count} item(s) from the Recycle Bin? This cannot be undone.`); }
      finally { await invoke('set_popup_dialog', { open: false }); }
      if (!confirmed) return;
      await invoke('empty_recycle_bin');
      await refresh();
    } catch (e) { error = String(e); }
  }
  async function changeVolume(event: Event) {
    const volume = Number((event.currentTarget as HTMLInputElement).value) / 100;
    error = '';
    try { await invoke('set_master_volume', { volume }); if (probe) probe.audio.volume = volume; }
    catch (e) { error = String(e); }
  }
  async function toggleMute() {
    if (!probe) return;
    error = '';
    try { await invoke('set_master_mute', { muted: !probe.audio.muted }); probe.audio.muted = !probe.audio.muted; }
    catch (e) { error = String(e); }
  }
  async function media(action: string) {
    error = '';
    try { await invoke('control_media', { action }); await refresh(); }
    catch(e) { error = String(e); }
  }
  function dismissErrors() { error = ''; probeError = ''; }
  onMount(() => {
    if (new URLSearchParams(window.location.search).get('desktop') === '1') {
      pinned = true;
      minimal = false;
    }
    refresh();
    const timer = setInterval(refresh, 1000);
    const onKeydown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !pinned) {
        event.preventDefault();
        void invoke('hide_popup').catch(e => { error = String(e); });
      }
    };
    window.addEventListener('keydown', onKeydown);
    return () => { clearInterval(timer); window.removeEventListener('keydown', onKeydown); };
  });
</script>

<svelte:head><title>Dashlet · System panel</title><meta name="viewport" content="width=device-width, initial-scale=1" /></svelte:head>

<main class:minimal>
  <header><div><span class="eyebrow">DASHLET · {pinned ? 'PANEL' : 'POPUP'}</span><h1>{minimal ? 'Quick status' : 'System panel'}</h1></div><div class="headright"><button class="mode" onclick={toggleMinimal}>{minimal ? 'Full' : 'Minimal'}</button><span class="live"><i></i> LIVE</span></div></header>
  <section class="card cpu"><div class="row"><span>CPU</span><strong>{probe ? `${probe.cpu_percent.toFixed(1)}%` : '—'}</strong></div>
    <svg viewBox="0 0 300 42" preserveAspectRatio="none" aria-label="CPU history"><polyline points={history.map((v,i)=>`${i*300/(history.length-1)},${40-Math.min(100,v)*.38}`).join(' ')} /></svg>
  </section>
  <section class="card"><div class="row"><span>MEMORY</span><strong>{probe ? `${gb(probe.memory_used)} / ${gb(probe.memory_total)}` : '—'}</strong></div><div class="bar"><i style={`width:${probe?.memory_total ? probe.memory_used/probe.memory_total*100 : 0}%`}></i></div></section>
  <section class="card"><div class="row"><span>DRIVES</span><strong>{probe?.drives.length ?? '—'}</strong></div>
    {#if probe && probe.drives.length === 0}<div class="empty-state">No drives detected</div>{/if}
    {#each probe?.drives ?? [] as drive}<div class="drive"><div class="row"><span>{drive.name}</span><span>{gb(drive.available)} free / {gb(drive.total)}</span></div><div class="bar slim"><i style={`width:${drive.total ? (drive.total-drive.available)/drive.total*100 : 0}%`}></i></div></div>{/each}
  </section>
  <section class="card integrations"><div class="row"><span>CONTROLS</span></div>
    <div class="integration"><span>Media session</span><span>{probe?.media.available ? mediaLabel(probe.media) : probe?.media.message ?? 'Checking…'}</span></div>
    <div class="buttons"><button class="icon-button" aria-label="Play or pause" title="Play or pause" disabled={!probe?.media.available} onclick={() => media('toggle')}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5v14l11-7L8 5zM4 5v14" /></svg></button><button class="icon-button" aria-label="Next track" title="Next track" disabled={!probe?.media.available} onclick={() => media('next')}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 5l11 7-11 7V5zM19 5v14" /></svg></button></div>
    <div class="integration"><span>Master audio</span><span>{probe?.audio.available ? `${Math.round(probe.audio.volume * 100)}%${probe.audio.muted ? ' · muted' : ''} · ${probe.audio.message}` : probe?.audio.message ?? 'Checking…'}</span></div>
    <div class="audio-controls"><input aria-label="Master volume" type="range" min="0" max="100" value={Math.round((probe?.audio.volume ?? 0) * 100)} disabled={!probe?.audio.available} oninput={changeVolume} /><button class="icon-button" aria-label={probe?.audio.muted ? 'Unmute' : 'Mute'} title={probe?.audio.muted ? 'Unmute' : 'Mute'} onclick={toggleMute} disabled={!probe?.audio.available}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 9v6h4l5 4V5L7 9H3z" />{#if probe?.audio.muted}<path d="m16 9 5 6m0-6-5 6" />{:else}<path d="M16 9a5 5 0 0 1 0 6m2-9a9 9 0 0 1 0 12" />{/if}</svg></button></div>
    <div class="integration"><span>Recycle bin</span><span>{probe?.recycle_bin.message ?? 'Checking…'}</span></div>
    <div class="buttons"><button class="icon-button" aria-label="Open recycle bin" title="Open recycle bin" onclick={openBin}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h16l-1 14H5L4 7zm3 0V4h10v3M9 11v6m6-6v6" /><path d="m14 3 3-2m-3 0 3 2" /></svg></button><button class="icon-button" aria-label="Empty recycle bin" title="Empty recycle bin" onclick={emptyBin} disabled={!probe?.recycle_bin.available || !probe.recycle_bin.items}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h16l-1 14H5L4 7zm3 0V4h10v3M9 11v6m6-6v6" /></svg></button></div>
  </section>
  <section class="card pin"><div class="pin-info"><div class="row"><span>PANEL WINDOW</span><strong>{pinned ? 'Pinned' : 'Popup'}</strong></div><p>Choose where the panel stays visible.</p></div><div class="buttons"><button class="icon-button" aria-label="Pin to desktop" title="Pin to desktop" onclick={() => setMode('desktop')}><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="4" width="18" height="13" rx="1" /><path d="M8 21h8m-4-4v4" /></svg></button><button class="icon-button" aria-label="Always on top" title="Always on top" onclick={() => setMode('top')}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m8 3 8 8-3 1 3 5-2 1-3-5-2 2-1-12zM5 21l5-5" /></svg></button>{#if pinned}<button class="icon-button" aria-label="Unpin to popup" title="Unpin to popup" onclick={unpin}><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="4" width="18" height="13" rx="1" /><path d="M8 21h8m-4-4v4M8 10l3 3 5-6" /></svg></button>{/if}</div></section>
  {#if error || probeError}<p class="error" role="alert"><span>{error || `Status update failed: ${probeError}`}</span><button class="dismiss-error" aria-label="Dismiss error" onclick={dismissErrors}>×</button></p>{/if}
  <footer>Updates every second</footer>
</main>

<style>
  :global(*){box-sizing:border-box} :global(html),:global(body){background:transparent!important} :global(body){margin:0;color:#eef1f5;font:13px/1.45 "Segoe UI",Inter,system-ui,sans-serif} main{width:min(100%,440px);margin:auto;padding:22px 20px 16px;background:linear-gradient(145deg,rgba(27,30,36,.95),rgba(20,22,27,.95));min-height:100vh;border:1px solid #ffffff12;border-radius:18px;box-shadow:0 24px 90px #0008}main.minimal{width:350px;min-height:0;padding:8px}main.minimal header{justify-content:flex-end;margin:0 0 2px}main.minimal .eyebrow,main.minimal h1,main.minimal .live{display:none}main.minimal footer{display:none}main.minimal .card{padding:7px 9px;margin:4px 0;border-radius:9px}main.minimal .integrations>.row{display:none}main.minimal .row{font-size:11px}main.minimal svg{height:24px;margin-top:3px}main.minimal .bar{height:5px;margin-top:5px}main.minimal .drive{margin-top:6px}main.minimal .drive .row{font-size:10px}main.minimal .slim{height:3px;margin-top:3px}main.minimal .integration{margin-top:5px;font-size:10px;gap:6px}main.minimal .integration span:last-child{max-width:68%}main.minimal .buttons,main.minimal .audio-controls{gap:5px;margin-top:6px}main.minimal button{padding:5px 5px;font-size:11px}.headright{display:flex;align-items:center;gap:9px}.mode{flex:0 0 auto;padding:5px 9px;font-size:11px}header,.row{display:flex;justify-content:space-between;align-items:center}header{margin:0 0 18px}.eyebrow,footer{font-size:10px;letter-spacing:.12em;color:#9099a8}h1{font-size:21px;margin:2px 0 0;font-weight:600}.live{font-size:10px;letter-spacing:.12em;color:#91d7b6}.live i{display:inline-block;width:7px;height:7px;background:#52d49b;border-radius:50%;margin-right:6px;box-shadow:0 0 9px #52d49b} .card{padding:13px 14px;background:#ffffff08;border:1px solid #ffffff0b;border-radius:12px;margin:9px 0}.row{gap:12px;color:#aab2bf;font-size:12px}.row strong{color:#eef1f5;font-weight:500;font-variant-numeric:tabular-nums}svg{width:100%;height:40px;margin-top:7px;overflow:visible}polyline{fill:none;stroke:#45a8ff;stroke-width:2.4;vector-effect:non-scaling-stroke;stroke-linejoin:round;stroke-linecap:round}.bar{height:7px;background:#343943;border-radius:8px;margin-top:11px;overflow:hidden}.bar i{display:block;height:100%;background:linear-gradient(90deg,#2491ef,#50c1ff);border-radius:8px;transition:width .3s}.drive{margin-top:13px}.drive .row{font-size:11px}.slim{height:4px;margin-top:6px}.slim i{background:#40a9f5}.empty-state{margin-top:8px;color:#9099a8;font-size:11px}.integration{display:flex;justify-content:space-between;gap:12px;margin-top:12px;color:#aab2bf;font-size:11px}.integration span:last-child{color:#dbe2ec;text-align:right;max-width:60%}.pin p{color:#858e9b;font-size:11px;margin:5px 0 0}.buttons,.audio-controls{display:flex;gap:7px;margin-top:12px}button{flex:1;border:1px solid #ffffff18;background:#ffffff0c;color:#e8edf5;border-radius:8px;padding:8px 7px;font:inherit;cursor:pointer}button:hover{border-color:#40a9f5;color:#78c4ff}button:disabled{opacity:.42;cursor:default}button:disabled:hover{border-color:#ffffff18;color:#e8edf5}.error{display:flex;align-items:center;gap:8px;color:#ff9c9c;font-size:11px;margin:6px 10px}.dismiss-error{flex:0 0 auto;padding:2px 7px;color:inherit;border:0;background:transparent;font-size:16px}.dismiss-error:hover{color:#fff;border:0}footer{text-align:center;margin-top:15px;letter-spacing:.02em}
  main.minimal .pin-info{display:none}main.minimal .pin{padding:4px 8px}main.minimal .pin .buttons{margin:0}main.minimal .icon-button{min-height:28px}main.minimal .icon-button svg{width:16px;height:16px;margin:0}.icon-button{display:inline-flex;align-items:center;justify-content:center;min-height:34px}.icon-button svg{width:18px;height:18px;margin:0;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}
</style>
