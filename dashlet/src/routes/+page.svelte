<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { getVersion } from '@tauri-apps/api/app';
  import { onMount } from 'svelte';
  import { isDriveVisible } from '$lib/drive-selection';

  type Probe = { cpu_percent:number; cpu_history:number[]; memory_used:number; memory_total:number; drives:{name:string;total:number;available:number}[]; media:{available:boolean;title:string;artist:string;source:string;message:string}; audio:{volume:number;muted:boolean;available:boolean;device_id:string|null;message:string}; recycle_bin:{available:boolean;items:number;bytes:number;message:string} };
  type Settings = {version:number;sections:string[];hidden:string[];drives:string[];all_drives:boolean;tint:string;opacity:number;mode:string;locked:boolean;position:[number,number]|null;shortcut:string;output_device:string|null;show_on_hover:boolean};
  type OutputDevice = {id:string;name:string;is_default:boolean};
  type MixerSession = {id:string;name:string;process_id:number;volume:number;muted:boolean};
  type UpdateInfo = {current_version:string;latest_version:string;available:boolean;release_url:string;installer_url:string|null;notes:string};
  let probe = $state<Probe | null>(null);
  let error = $state('');
  let probeError = $state('');
  let refreshBusy = false;
  let pinned = $state(false);
  let minimal = $state(true);
  let history = $state<number[]>(Array(60).fill(0));
  let settings = $state<Settings>({version:3,sections:['cpu','memory','drives','controls'],hidden:[],drives:[],all_drives:true,tint:'#2491ef',opacity:95,mode:'popup',locked:false,position:null,shortcut:'Ctrl+Alt+D',output_device:null,show_on_hover:true});
  let settingsOpen = $state(false);
  let shortcutDraft = $state('Ctrl+Alt+D');
  let shortcutMessage = $state('');
  let shortcutBusy = $state(false);
  let startAtLogin = $state(false);
  let startAtLoginBusy = $state(false);
  let appVersion = $state('');
  let outputDevices = $state<OutputDevice[]>([]);
  let mixerSessions = $state<MixerSession[]>([]);
  let audioError = $state('');
  let mixerBusy = $state(false);
  let updateInfo = $state<UpdateInfo|null>(null);
  let updateError = $state('');
  let updateBusy = $state(false);
  let updateInstallBusy = $state(false);
  let emptyConfirmOpen = $state(false);
  let emptyConfirmCount = $state(0);
  let cancelEmptyButton = $state<HTMLButtonElement>();
  let confirmEmptyButton = $state<HTMLButtonElement>();
  let emptyBinTrigger:HTMLElement|null = null;
  let dragging = false;
  let dragReleased = false;
  let dragStart:{x:number;y:number;px:number;py:number;scale:number}|null = null;
  let dragPointerId:number|null = null;
  let pendingDragPoint:{x:number;y:number}|null = null;
  let queuedDragPosition:[number,number]|null = null;
  let applyingDragPosition = false;
  let settingsReady = false;
  let startupComplete = false;
  let panelResizeBusy = false;
  let panelFitPending = false;
  let panelScale = $state(1);
  let panelElement:HTMLElement|null = null;
  let fitTimer:ReturnType<typeof setTimeout>;
  const sectionLabels:Record<string,string>={cpu:'CPU',memory:'Memory',drives:'Drives',controls:'Media, volume and bin'};
  let saveTimer: ReturnType<typeof setTimeout>;
  $effect(()=>{document.documentElement.style.setProperty('--tint',settings.tint);document.documentElement.style.setProperty('--panel-alpha',String(settings.opacity/100));});
  $effect(()=>{if(emptyConfirmOpen)requestAnimationFrame(()=>cancelEmptyButton?.focus());});
  $effect(()=>{void invoke('set_monitor_settings_open',{open:settingsOpen}).catch(e=>error=String(e));});
  $effect(()=>{if(settingsOpen){void loadAudioDevices();void loadMixerSessions();}});
  function saveSettings(){ clearTimeout(saveTimer); saveTimer=setTimeout(()=>invoke('save_settings',{settings}).catch(e=>error=String(e)),250); }
  function schedulePanelFit(){if(!settingsReady||panelResizeBusy){panelFitPending=true;return;}clearTimeout(fitTimer);fitTimer=setTimeout(()=>void fitPanelToContent(),80);}
  async function fitPanelToContent(){
    if(!panelElement)return;
    if(panelResizeBusy){panelFitPending=true;return;}
    panelResizeBusy=true;panelFitPending=false;
    try{
      panelScale=await invoke<number>('fit_panel_height',{height:panelElement.offsetHeight,minimal,scaleFactor:window.devicePixelRatio||1});
      if(settingsReady){
        if(settings.mode!=='popup'&&settings.position){
          await invoke('set_panel_position',{x:settings.position[0],y:settings.position[1]});
        }else{
          settings.position=await invoke<[number,number]>('get_panel_position');saveSettings();
        }
        if(!startupComplete){await invoke('complete_panel_startup');startupComplete=true;}
      }
    }catch(e){error=String(e);}
    finally{panelResizeBusy=false;if(panelFitPending&&settingsReady){panelFitPending=false;schedulePanelFit();}}
  }
  async function setPanelSize(minimal:boolean){panelResizeBusy=true;clearTimeout(fitTimer);try{await invoke('set_panel_size',{minimal,scaleFactor:window.devicePixelRatio||1});}finally{panelResizeBusy=false;if(panelFitPending&&settingsReady){panelFitPending=false;schedulePanelFit();}}}
  function setSetting<K extends keyof Settings>(key:K,value:Settings[K]){settings[key]=value;saveSettings();}
  async function applyShortcut(){
    clearTimeout(saveTimer);
    const previous=settings.shortcut;
    shortcutBusy=true;shortcutMessage='';settings.shortcut=shortcutDraft.trim();
    try{await invoke('save_settings',{settings,retryShortcut:true});shortcutMessage=settings.shortcut?'Shortcut saved':'Shortcut disabled';}
    catch(cause){settings.shortcut=previous;shortcutMessage=String(cause);}
    finally{shortcutBusy=false;}
  }
  async function setStartAtLogin(enabled:boolean){
    const previous=startAtLogin;
    startAtLogin=enabled;
    startAtLoginBusy=true;
    try{await invoke('set_start_at_login',{enabled});}
    catch(cause){startAtLogin=previous;error=String(cause);}
    finally{startAtLoginBusy=false;}
  }
  function toggleSection(id:string){settings.hidden=settings.hidden.includes(id)?settings.hidden.filter(x=>x!==id):[...settings.hidden,id];saveSettings();}
  function moveSection(id:string,delta:number){const i=settings.sections.indexOf(id),j=i+delta;if(j<0||j>=settings.sections.length)return;[settings.sections[i],settings.sections[j]]=[settings.sections[j],settings.sections[i]];settings.sections=[...settings.sections];saveSettings();}
  async function beginDrag(e:PointerEvent){if(!pinned||settings.mode==='popup'||settings.locked||e.button!==0)return;const handle=e.currentTarget as HTMLElement,pointerId=e.pointerId;try{handle.setPointerCapture(pointerId);}catch(cause){error=String(cause);return;}dragPointerId=pointerId;dragging=true;dragReleased=false;const startX=e.screenX,startY=e.screenY,scale=window.devicePixelRatio||1;pendingDragPoint={x:startX,y:startY};try{const [px,py]=await invoke<[number,number]>('get_panel_position');if(dragPointerId!==pointerId||(!dragging&&!dragReleased))return;dragStart={x:startX,y:startY,px,py,scale};const latest=pendingDragPoint;pendingDragPoint=null;if(latest)queueDragPosition(latest.x,latest.y);if(dragReleased){dragging=false;dragPointerId=null;dragStart=null;settings.position=await invoke<[number,number]>('get_panel_position');saveSettings();}}catch(cause){dragging=false;dragReleased=false;dragStart=null;dragPointerId=null;pendingDragPoint=null;error=String(cause);}}
  async function applyQueuedDragPosition(){if(applyingDragPosition)return;applyingDragPosition=true;try{while(queuedDragPosition){const [x,y]=queuedDragPosition;queuedDragPosition=null;settings.position=await invoke<[number,number]>('set_panel_position',{x,y});}}catch(cause){queuedDragPosition=null;error=String(cause);}finally{applyingDragPosition=false;saveSettings();}}
  function queueDragPosition(screenX:number,screenY:number){if(!dragStart)return;const x=dragStart.px+Math.round((screenX-dragStart.x)*dragStart.scale),y=dragStart.py+Math.round((screenY-dragStart.y)*dragStart.scale);queuedDragPosition=[x,y];void applyQueuedDragPosition();}
  function moveDrag(e:PointerEvent){if(!dragging||dragPointerId!==e.pointerId)return;if(!dragStart){pendingDragPoint={x:e.screenX,y:e.screenY};return;}queueDragPosition(e.screenX,e.screenY);}
  function endDrag(e:PointerEvent){if(dragPointerId!==e.pointerId)return;if(!dragStart){dragReleased=true;return;}dragging=false;dragReleased=false;dragPointerId=null;dragStart=null;pendingDragPoint=null;if(!applyingDragPosition&&!queuedDragPosition)saveSettings();}
  function cancelDrag(e:PointerEvent){if(dragPointerId!==e.pointerId)return;dragging=false;dragReleased=false;dragPointerId=null;dragStart=null;pendingDragPoint=null;queuedDragPosition=null;}
  function sectionVisible(id:string){return !settings.hidden.includes(id);}
  function driveVisible(name:string){return isDriveVisible(name,settings);}
  function setDriveVisible(name:string,visible:boolean){const all=probe?.drives.map(d=>d.name)??[];if(settings.all_drives){settings.all_drives=false;settings.drives=all;}settings.drives=visible?[...new Set([...settings.drives,name])]:settings.drives.filter(d=>d!==name);if(all.length>0&&all.every(d=>settings.drives.includes(d))){settings.all_drives=true;settings.drives=[];}saveSettings();}
  // Turning off "all drives" starts with an empty custom selection so the user
  // can pick the drives they actually want to see.
  function setAllDrives(visible:boolean){settings.all_drives=visible;settings.drives=[];saveSettings();}
  async function resetSettings(){settings={version:3,sections:['cpu','memory','drives','controls'],hidden:[],drives:[],all_drives:true,tint:'#2491ef',opacity:95,mode:'popup',locked:false,position:null,shortcut:'Ctrl+Alt+D',output_device:null,show_on_hover:true};shortcutDraft=settings.shortcut;settingsOpen=false;minimal=true;pinned=false;await invoke('set_pin_mode',{mode:'popup'});await setPanelSize(true);await invoke('save_settings',{settings});}
  const gb = (n:number) => `${(n / 1073741824).toFixed(1)} GB`;
  const mediaLabel = (media: Probe['media']) => {
    const track = [media.title, media.artist].filter(value => value.trim()).join(' · ');
    return track || 'Media session active';
  };
  function applyProbe(next:Probe){
    probe=next;
    const samples=next.cpu_history.slice(-60);
    history=[...Array(Math.max(0,60-samples.length)).fill(0),...samples];
    probeError='';
  }
  async function refresh(force=true) {
    if(refreshBusy)return;
    refreshBusy=true;
    try {
      const next=await invoke<Probe|null>('system_probe',{force});
      if(next)applyProbe(next);
    } catch (e) { probeError = String(e); }
    finally {refreshBusy=false;}
  }
  async function setMode(mode:string) {
    error = '';
    try { await setPanelSize(false); const [x,y]=await invoke<[number,number]>('get_panel_position'); await invoke('set_pin_mode', { mode }); pinned = true; minimal = false; settings.mode=mode; settings.position=await invoke<[number,number]>('set_panel_position',{x,y}); saveSettings(); schedulePanelFit(); }
    catch (e) { error = String(e); }
  }
  async function togglePanelMode(mode:'desktop'|'top'){if(settings.mode===mode){await unpin();return;}await setMode(mode);}
  async function unpin() {
    error = '';
    try { await invoke('set_pin_mode', { mode: 'popup' }); await setPanelSize(true); pinned = false; minimal = true;settings.mode='popup';settings.position=await invoke<[number,number]>('get_panel_position');saveSettings();schedulePanelFit(); }
    catch (e) { error = String(e); }
  }
  async function toggleMinimal() {
    const next = !minimal;
    error = '';
    try { await setPanelSize(next); minimal = next;if(settings.mode==='popup'||!settings.position){settings.position=await invoke<[number,number]>('get_panel_position');saveSettings();}else{await invoke('set_panel_position',{x:settings.position[0],y:settings.position[1]});} }
    catch (e) { error = String(e); }
  }
  async function openBin() {
    error = '';
    try { await invoke('open_recycle_bin'); } catch (e) { error = String(e); }
  }
  async function emptyBin() {
    emptyBinTrigger=document.activeElement instanceof HTMLElement?document.activeElement:null;
    emptyConfirmCount = probe?.recycle_bin.items ?? 0;
    error = '';
    try { await invoke('set_popup_dialog', { open: true }); emptyConfirmOpen = true; }
    catch (e) { error = String(e); }
  }
  async function cancelEmptyBin() {
    emptyConfirmOpen = false;
    requestAnimationFrame(()=>emptyBinTrigger?.focus());
    try { await invoke('set_popup_dialog', { open: false }); } catch (e) { error = String(e); }
  }
  async function confirmEmptyBin() {
    emptyConfirmOpen = false;
    try { await invoke('empty_recycle_bin'); await refresh(); }
    catch (e) { error = String(e); }
    finally { await invoke('set_popup_dialog', { open: false }).catch(e=>error=String(e)); }
  }
  async function changeVolume(event: Event) {
    const volume = Number((event.currentTarget as HTMLInputElement).value) / 100;
    error = '';
    try { await invoke('set_master_volume', { volume, deviceId:settings.output_device }); if (probe) probe.audio.volume = volume; }
    catch (e) { error = String(e); }
  }
  async function toggleMute() {
    if (!probe) return;
    error = '';
    try { await invoke('set_master_mute', { muted: !probe.audio.muted, deviceId:settings.output_device }); probe.audio.muted = !probe.audio.muted; }
    catch (e) { error = String(e); }
  }
  async function media(action: string) {
    error = '';
    try { await invoke('control_media', { action }); await refresh(); }
    catch(e) { error = String(e); }
  }
  async function openMediaSource(){
    if(!probe?.media.available||!probe.media.source)return;
    error='';
    try { await invoke('open_media_source',{source:probe.media.source,title:probe.media.title}); }
    catch(cause){ error=String(cause); }
  }
  async function loadAudioDevices(){
    try { outputDevices=await invoke<OutputDevice[]>('audio_devices'); audioError=''; }
    catch(cause){ audioError=String(cause); outputDevices=[]; }
  }
  async function loadMixerSessions(){
    if(!settingsOpen)return;
    mixerBusy=true;
    try { mixerSessions=await invoke<MixerSession[]>('audio_sessions',{deviceId:settings.output_device}); audioError=''; }
    catch(cause){ audioError=String(cause); mixerSessions=[]; }
    finally { mixerBusy=false; }
  }
  async function changeOutputDevice(event:Event){
    const value=(event.currentTarget as HTMLSelectElement).value;
    settings.output_device=value||null;saveSettings();audioError='';
    await refresh(true);await loadMixerSessions();
  }
  async function changeMixerVolume(session:MixerSession,event:Event){
    const volume=Number((event.currentTarget as HTMLInputElement).value)/100;
    try { await invoke('set_mixer_volume',{deviceId:settings.output_device,sessionId:session.id,volume});session.volume=volume; }
    catch(cause){audioError=String(cause);}
  }
  async function toggleMixerMute(session:MixerSession){
    try { await invoke('set_mixer_mute',{deviceId:settings.output_device,sessionId:session.id,muted:!session.muted});session.muted=!session.muted; }
    catch(cause){audioError=String(cause);}
  }
  async function checkUpdates(){
    updateBusy=true;updateError='';
    try { updateInfo=await invoke<UpdateInfo>('check_for_updates'); }
    catch(cause){updateError=String(cause);}
    finally{updateBusy=false;}
  }
  async function installUpdate(){
    updateInstallBusy=true;updateError='';
    try { await invoke('install_update'); }
    catch(cause){updateError=String(cause);updateInstallBusy=false;}
  }
  function dismissErrors() { error = ''; probeError = ''; }
  onMount(() => {
    let disposed=false;
    getVersion().then(version=>{appVersion=version;}).catch(cause=>{error=String(cause);});
    invoke<boolean>('start_at_login_status').then(enabled=>{startAtLogin=enabled;}).catch(cause=>{error=String(cause);});
    invoke<string|null>('shortcut_status').then(message=>{shortcutMessage=message??'';}).catch(e=>shortcutMessage=String(e));
    let unlistenRecovery:(()=>void)|undefined;
    let unlistenProbe:(()=>void)|undefined;
    listen<Probe>('system-probe',event=>applyProbe(event.payload)).then(unlisten=>{if(disposed)unlisten();else unlistenProbe=unlisten;}).catch(e=>probeError=String(e));
    listen('recover-panel',()=>{settingsOpen=false;void unpin();}).then(unlisten=>{if(disposed)unlisten();else unlistenRecovery=unlisten;}).catch(e=>error=String(e));
    panelElement = document.querySelector('main');
    let resolutionQuery:MediaQueryList|undefined;
    const onResolutionChanged=()=>{watchResolution();schedulePanelFit();};
    function watchResolution(){
      resolutionQuery?.removeEventListener('change',onResolutionChanged);
      resolutionQuery=window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
      resolutionQuery.addEventListener('change',onResolutionChanged);
    }
    watchResolution();
    window.addEventListener('resize',schedulePanelFit);
    const resizeObserver = panelElement ? new ResizeObserver(schedulePanelFit) : null;
    if(panelElement&&resizeObserver)resizeObserver.observe(panelElement);
    invoke<Settings>('load_settings').then(async saved=>{settings={...settings,...saved};shortcutDraft=settings.shortcut;if(saved.mode==='desktop'||saved.mode==='top'){await setPanelSize(false);await invoke('set_pin_mode',{mode:saved.mode});pinned=true;minimal=false;}if(saved.position){const restored=await invoke<[number,number]>('set_panel_position',{x:saved.position[0],y:saved.position[1]});const monitorAvailable=await invoke<boolean>('position_has_connected_monitor',{x:saved.position[0],y:saved.position[1]});settings.position=monitorAvailable?saved.position:restored;if(!monitorAvailable&&(restored[0]!==saved.position[0]||restored[1]!==saved.position[1]))saveSettings();}settingsReady=true;schedulePanelFit();}).catch(e=>{error=String(e);settingsReady=true;schedulePanelFit();});
    refresh();
    const onKeydown = (event: KeyboardEvent) => {
      if (event.key === 'Tab' && emptyConfirmOpen) {
        event.preventDefault();
        if(document.activeElement===cancelEmptyButton)confirmEmptyButton?.focus();
        else cancelEmptyButton?.focus();
        return;
      }
      if (event.key === 'Escape' && emptyConfirmOpen) { event.preventDefault(); void cancelEmptyBin(); return; }
      if (event.key === 'Escape' && !pinned) {
        event.preventDefault();
        void invoke('hide_popup').catch(e => { error = String(e); });
      }
    };
    window.addEventListener('keydown', onKeydown);
    return () => { disposed=true;unlistenRecovery?.();unlistenProbe?.();resolutionQuery?.removeEventListener('change',onResolutionChanged);window.removeEventListener('resize',schedulePanelFit);clearTimeout(fitTimer);clearTimeout(saveTimer);resizeObserver?.disconnect(); window.removeEventListener('keydown', onKeydown); };
  });
</script>

<svelte:head><title>Dashlet · System panel</title><meta name="viewport" content="width=device-width, initial-scale=1" /></svelte:head>

<main class:minimal style={`--panel-fit:${panelScale}`}>
  <header><div role="presentation" class="drag-handle" class:draggable={pinned&&settings.mode!=='popup'&&!settings.locked} onpointerdown={beginDrag} onpointermove={moveDrag} onpointerup={endDrag} onpointercancel={cancelDrag}><span class="eyebrow">DASHLET · {pinned ? 'PANEL' : 'POPUP'}</span><h1>{minimal ? 'Quick status' : 'System panel'}</h1></div><div class="headright"><button class="icon-button settings-toggle" aria-label="Settings" title="Settings" onclick={()=>settingsOpen=!settingsOpen}>⚙</button><button class="icon-button head-mode" class:active={settings.mode==='desktop'} aria-label={settings.mode==='desktop'?'Unpin from desktop':'Pin to desktop'} title="Desktop widget" aria-pressed={settings.mode==='desktop'} onclick={()=>togglePanelMode('desktop')}><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="4" width="18" height="13" rx="1"/><path d="M8 21h8m-4-4v4"/></svg></button><button class="icon-button head-mode" class:active={settings.mode==='top'} aria-label={settings.mode==='top'?'Return to popup':'Always on top'} title="Always on top" aria-pressed={settings.mode==='top'} onclick={()=>togglePanelMode('top')}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m8 3 8 8-3 1 3 5-2 1-3-5-2 2-1-12zM5 21l5-5"/></svg></button><button class="mode" onclick={toggleMinimal}>{minimal ? 'Full' : 'Minimal'}</button></div></header>
  {#if settingsOpen}<section class="card settings"><div class="row"><strong>SETTINGS</strong><button class="mode" onclick={()=>settingsOpen=false}>Done</button></div>
    <div class="setting-title">Sections · reorder with arrows</div>{#each settings.sections as id,i}<div class="setting-row"><label><input type="checkbox" checked={sectionVisible(id)} onchange={()=>toggleSection(id)} />{sectionLabels[id]}</label><div><button class="small" aria-label={`Move ${sectionLabels[id]} up`} onclick={()=>moveSection(id,-1)}>↑</button><button class="small" aria-label={`Move ${sectionLabels[id]} down`} onclick={()=>moveSection(id,1)}>↓</button></div></div>{/each}
     <div class="setting-title">Drives</div><label class="setting-row all-drives"><span>Show all detected drives{probe ? ` · ${probe.drives.length}` : ''}</span><input type="checkbox" checked={settings.all_drives} onchange={e=>setAllDrives((e.currentTarget as HTMLInputElement).checked)} /></label>{#each probe?.drives??[] as d}<label class="setting-row drive-setting"><span>{d.name}</span><input type="checkbox" checked={driveVisible(d.name)} disabled={settings.all_drives} onchange={e=>setDriveVisible(d.name,(e.currentTarget as HTMLInputElement).checked)} /></label>{/each}{#if probe&&probe.drives.length===0}<div class="setting-row">Waiting for detected drives…</div>{/if}
     <div class="setting-title">Audio output</div><label class="setting-row audio-setting"><span>Control output</span><select aria-label="Audio output" value={settings.output_device ?? ''} onchange={changeOutputDevice}><option value="">Windows default output</option>{#each outputDevices as device}<option value={device.id}>{device.name}{device.is_default ? ' · default' : ''}</option>{/each}</select></label><div class="setting-help">Dashlet changes this output's volume without changing Windows' default device.</div>
     <div class="setting-title">Per-app mixer</div>{#if mixerBusy}<div class="setting-help">Loading active audio apps…</div>{:else if mixerSessions.length===0}<div class="setting-help">No active audio apps on this output.</div>{:else}{#each mixerSessions as session}<div class="mixer-row"><span class="mixer-name" title={session.name}>{session.name}</span><input aria-label={`Volume for ${session.name}`} type="range" min="0" max="100" value={Math.round(session.volume*100)} oninput={e=>void changeMixerVolume(session,e)} /><button class="small" aria-label={session.muted ? `Unmute ${session.name}` : `Mute ${session.name}`} onclick={()=>void toggleMixerMute(session)}>{session.muted ? 'Unmute' : 'Mute'}</button></div>{/each}{/if}{#if audioError}<div class="setting-help error-text">{audioError}</div>{/if}
    <div class="setting-title">Appearance</div><label class="setting-row">Tint <input type="color" value={settings.tint} oninput={e=>setSetting('tint',(e.currentTarget as HTMLInputElement).value)} /></label><label class="setting-row">Background opacity <input type="range" min="35" max="100" value={settings.opacity} oninput={e=>setSetting('opacity',Number((e.currentTarget as HTMLInputElement).value))} /></label>
    <div class="setting-title">Panel</div><label class="setting-row">Show on taskbar icon hover <input type="checkbox" checked={settings.show_on_hover} onchange={e=>setSetting('show_on_hover',(e.currentTarget as HTMLInputElement).checked)} /></label><label class="setting-row">Lock position <input type="checkbox" checked={settings.locked} onchange={e=>setSetting('locked',(e.currentTarget as HTMLInputElement).checked)} /></label><button class="reset" onclick={resetSettings}>Reset to defaults</button>
    <div class="setting-title">Startup</div><label class="setting-row">Start Dashlet when I sign in <input type="checkbox" checked={startAtLogin} disabled={startAtLoginBusy} onchange={e=>void setStartAtLogin((e.currentTarget as HTMLInputElement).checked)} /></label>
     <div class="setting-title">About</div><div class="setting-row"><span>Dashlet version</span><span>{appVersion ? `v${appVersion}` : 'Unavailable'}</span></div><div class="update-row"><button onclick={()=>void checkUpdates()} disabled={updateBusy}>{updateBusy ? 'Checking…' : 'Check for updates'}</button>{#if updateInfo}{#if updateInfo.available}<span class="update-available">v{updateInfo.latest_version} available</span>{:else}<span class="setting-help">You are up to date.</span>{/if}{/if}</div>{#if updateInfo?.available}<div class="update-row"><button onclick={()=>void installUpdate()} disabled={updateInstallBusy||!updateInfo.installer_url}>{updateInstallBusy ? 'Downloading…' : updateInfo.installer_url ? 'Download and install' : 'Installer unavailable'}</button><a href={updateInfo.release_url} target="_blank" rel="noreferrer">Release notes</a></div>{/if}{#if updateError}<div class="setting-help error-text">{updateError}</div>{/if}
    <div class="setting-title">Keyboard</div><label class="setting-row" for="panel-shortcut">Show/hide shortcut</label><div class="shortcut-row"><input id="panel-shortcut" type="text" bind:value={shortcutDraft} placeholder="Ctrl+Alt+D" spellcheck="false" onkeydown={e=>{if(e.key==='Enter'){e.preventDefault();void applyShortcut();}}} /><button disabled={shortcutBusy} onclick={applyShortcut}>Apply</button></div><div class="shortcut-help">Toggles the panel in its current mode. Leave blank to disable.</div><div class="shortcut-status" role="status" aria-live="polite">{shortcutMessage}</div>
  </section>{:else}
  {#each settings.sections as id}
  {#if id==='cpu'&&sectionVisible(id)}<section class="card cpu"><div class="row"><span>CPU</span><strong>{probe ? `${probe.cpu_percent.toFixed(1)}%` : '—'}</strong></div><svg viewBox="0 0 300 42" preserveAspectRatio="none" aria-label="CPU history"><polyline points={history.map((v,i)=>`${i*300/(history.length-1)},${40-Math.min(100,v)*.38}`).join(' ')} /></svg></section>{/if}
  {#if id==='memory'&&sectionVisible(id)}<section class="card"><div class="row"><span>MEMORY</span><strong>{probe ? `${gb(probe.memory_used)} / ${gb(probe.memory_total)}` : '—'}</strong></div><div class="bar"><i style={`width:${probe?.memory_total ? probe.memory_used/probe.memory_total*100 : 0}%`}></i></div></section>{/if}
  {#if id==='drives'&&sectionVisible(id)}
  <section class="card drives-card">
    {#if probe && probe.drives.length === 0}<div class="empty-state">No drives detected</div>{:else if probe && !probe.drives.some(d=>driveVisible(d.name))}<div class="empty-state">No drives selected</div>{/if}
    {#each probe?.drives ?? [] as drive}{#if driveVisible(drive.name)}<div class="drive"><div class="row"><span>{drive.name}</span></div><div class="bar slim"><i style={`width:${drive.total ? (drive.total-drive.available)/drive.total*100 : 0}%`}></i></div></div>{/if}{/each}
  </section>{/if}
  {#if id==='controls'&&sectionVisible(id)}<section class="card integrations">
     <div class="integration media-line">{#if probe?.media.available}<button class="media-title media-link" title="Open media application" onclick={()=>void openMediaSource()} disabled={!probe.media.source}>{mediaLabel(probe.media)}</button>{:else}<span class="media-title">{probe?.media.message ?? 'Checking media…'}</span>{/if}</div>
    <div class="integration audio-line"><div class="inline-controls"><button class="icon-button" aria-label="Play or pause" title="Play or pause" disabled={!probe?.media.available} onclick={() => media('toggle')}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5v14l11-7L8 5zM4 5v14" /></svg></button><button class="icon-button" aria-label="Next track" title="Next track" disabled={!probe?.media.available} onclick={() => media('next')}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 5l11 7-11 7V5zM19 5v14" /></svg></button><input aria-label="Master volume" type="range" min="0" max="100" value={Math.round((probe?.audio.volume ?? 0) * 100)} disabled={!probe?.audio.available} oninput={changeVolume} /><button class="icon-button" aria-label={probe?.audio.muted ? 'Unmute' : 'Mute'} title={probe?.audio.muted ? 'Unmute' : 'Mute'} onclick={toggleMute} disabled={!probe?.audio.available}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 9v6h4l5 4V5L7 9H3z" />{#if probe?.audio.muted}<path d="m16 9 5 6m0-6-5 6" />{:else}<path d="M16 9a5 5 0 0 1 0 6m2-9a9 9 0 0 1 0 12" />{/if}</svg></button></div></div>
    <div class="integration bin-line"><span>Recycle bin · {probe?.recycle_bin.message ?? 'Checking…'}</span><div class="inline-controls"><button class="icon-button" aria-label="Open recycle bin" title="Open recycle bin" onclick={openBin}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h16l-1 14H5L4 7zm3 0V4h10v3M9 11v6m6-6v6" /><path d="m14 3 3-2m-3 0 3 2" /></svg></button><button class="icon-button" aria-label="Empty recycle bin" title="Empty recycle bin" onclick={emptyBin} disabled={!probe?.recycle_bin.available || !probe.recycle_bin.items}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h16l-1 14H5L4 7zm3 0V4h10v3M9 11v6m6-6v6" /></svg></button></div></div>
  </section>{/if}
  {/each}
  {/if}
  {#if error || probeError}<p class="error" role="alert"><span>{error || `Status update failed: ${probeError}`}</span><button class="dismiss-error" aria-label="Dismiss error" onclick={dismissErrors}>×</button></p>{/if}
  {#if emptyConfirmOpen}<div class="confirm-backdrop" role="presentation" onclick={e=>{if(e.target===e.currentTarget)void cancelEmptyBin();}}><div class="confirm-dialog" role="alertdialog" aria-modal="true" aria-labelledby="empty-title" aria-describedby="empty-description"><h2 id="empty-title">Empty Recycle Bin?</h2><p id="empty-description">Permanently delete {emptyConfirmCount} item(s)? This cannot be undone.</p><div class="confirm-actions"><button class="dialog-cancel" bind:this={cancelEmptyButton} onclick={cancelEmptyBin}>Cancel</button><button class="dialog-confirm" bind:this={confirmEmptyButton} onclick={confirmEmptyBin}>Empty bin</button></div></div></div>{/if}
  <footer>Updates every second</footer>
</main>

<style>
  :global(*){box-sizing:border-box} :global(html){background:transparent!important} :global(body){position:relative;isolation:isolate;margin:0;color:#eef1f5;font:13px/1.45 "Segoe UI",Inter,system-ui,sans-serif;background:transparent!important}  main{position:relative;z-index:1;width:520px;transform:scale(var(--panel-fit,1));transform-origin:top left;margin:0;padding:22px 20px 16px;background:linear-gradient(145deg,rgba(27,30,36,var(--panel-alpha)),rgba(20,22,27,var(--panel-alpha)));min-height:100vh;border:1px solid #ffffff12;border-radius:18px;box-shadow:none;overflow:hidden}main.minimal{width:370px;min-height:0;padding:8px}main.minimal header{justify-content:flex-end;margin:0 0 2px}main.minimal .eyebrow,main.minimal h1,main.minimal footer{display:none}main.minimal .card{padding:7px 9px;margin:4px 0;border-radius:9px}main.minimal .row{font-size:11px}main.minimal svg{height:24px;margin-top:3px}main.minimal .bar{height:5px;margin-top:5px}main.minimal .drive{margin-top:6px}main.minimal .drive .row{font-size:10px}main.minimal .slim{height:3px;margin-top:3px}main.minimal .integration{margin-top:5px;font-size:10px;gap:6px}main.minimal .integration span:last-child{max-width:68%}main.minimal button{padding:5px 5px;font-size:11px}.headright{display:flex;align-items:center;gap:9px}.mode{flex:0 0 auto;padding:5px 9px;font-size:11px}header,.row{display:flex;justify-content:space-between;align-items:center}header{margin:0 0 18px}.drag-handle{flex:1;cursor:grab;touch-action:none;user-select:none;-webkit-user-select:none}.drag-handle:active{cursor:grabbing}.eyebrow,footer{font-size:10px;letter-spacing:.12em;color:#9099a8}h1{font-size:21px;margin:2px 0 0;font-weight:600} .card{padding:13px 14px;background:#ffffff08;border:1px solid #ffffff0b;border-radius:12px;margin:9px 0}.row{gap:12px;color:#aab2bf;font-size:12px}.row strong{color:#eef1f5;font-weight:500;font-variant-numeric:tabular-nums}svg{width:100%;height:40px;margin-top:7px;overflow:visible}polyline{fill:none;stroke:var(--tint);stroke-width:2.4;vector-effect:non-scaling-stroke;stroke-linejoin:round;stroke-linecap:round}.bar{height:7px;background:#343943;border-radius:8px;margin-top:11px;overflow:hidden}.bar i{display:block;height:100%;background:linear-gradient(90deg,var(--tint),color-mix(in srgb,var(--tint),white 30%));border-radius:8px;transition:width .3s}.drive{margin-top:13px}.drive .row{font-size:11px}.slim{height:4px;margin-top:6px}.slim i{background:var(--tint)}.empty-state{margin-top:8px;color:#9099a8;font-size:11px}.integration{display:flex;justify-content:space-between;gap:12px;margin-top:12px;color:#aab2bf;font-size:11px}.integration span:last-child{color:#dbe2ec;text-align:right;max-width:60%}button{flex:1;border:1px solid #ffffff18;background:#ffffff0c;color:#e8edf5;border-radius:8px;padding:8px 7px;font:inherit;cursor:pointer}button:hover{border-color:var(--tint);color:color-mix(in srgb,var(--tint),white 25%)}button:disabled{opacity:.42;cursor:default}button:disabled:hover{border-color:#ffffff18;color:#e8edf5}.settings{max-height:65vh;overflow:auto}.setting-title{font-size:10px;letter-spacing:.1em;color:#9da8b7;margin:12px 0 4px}.setting-row{display:flex;align-items:center;justify-content:space-between;gap:10px;padding:4px 0;color:#dbe2ec;font-size:11px}.setting-row label{display:flex;align-items:center;gap:7px}.small{padding:2px 8px;flex:none}.reset{margin-top:10px}.error{display:flex;align-items:center;gap:8px;color:#ff9c9c;font-size:11px;margin:6px 10px}.dismiss-error{flex:0 0 auto;padding:2px 7px;color:inherit;border:0;background:transparent;font-size:16px}.dismiss-error:hover{color:#fff;border:0}footer{text-align:center;margin-top:15px;letter-spacing:.02em}
  main.minimal .icon-button{min-height:28px}main.minimal .icon-button svg{width:16px;height:16px;margin:0}.icon-button{display:inline-flex;align-items:center;justify-content:center;min-height:34px}.icon-button svg{width:18px;height:18px;margin:0;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}
  :global(html),:global(body){overflow:hidden}main.minimal{padding:6px 8px}main.minimal header{margin-bottom:0}main.minimal .card{padding:6px 8px;margin:3px 0}main.minimal .cpu svg{height:19px;margin-top:2px}main.minimal .bar{margin-top:4px}main.minimal .drive{margin-top:4px}main.minimal .slim{margin-top:2px}main.minimal .integrations{padding:5px 7px}main.minimal .integration{margin-top:3px;gap:6px}main.minimal .media-line .media-title{flex:1;min-width:0;max-width:none;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;text-align:left;color:#dbe2ec}main.minimal .inline-controls{display:flex;align-items:center;gap:4px;flex:0 0 auto;margin:0}main.minimal .inline-controls button{flex:none;width:31px;padding:3px}main.minimal .inline-controls input[type=range]{width:116px;min-width:60px;margin:0}main.minimal .bin-line>span{flex:1;min-width:0;max-width:none;color:#aab2bf;text-align:left;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  main:not(.minimal){min-height:0;padding:10px 14px}main:not(.minimal) header{margin-bottom:6px}main:not(.minimal) .card{padding:7px 9px;margin:5px 0}main:not(.minimal) .cpu svg{height:25px;margin-top:2px}main:not(.minimal) .bar{margin-top:5px}main:not(.minimal) .drive{margin-top:5px}main:not(.minimal) .slim{margin-top:3px}main:not(.minimal) .integration{margin-top:5px}.settings{max-height:none;overflow:visible}.headright{gap:4px}.headright .settings-toggle,.headright .head-mode{flex:0 0 32px;width:32px;height:30px;min-height:30px;padding:4px}.headright .mode{height:30px;min-height:30px;display:inline-flex;align-items:center;justify-content:center;padding:4px 8px}.headright .icon-button svg{width:16px;height:16px}.head-mode.active{border-color:var(--tint);color:var(--tint);background:color-mix(in srgb,var(--tint),transparent 88%)}.audio-line{display:flex;align-items:center;min-width:0}.audio-line .inline-controls{display:flex;align-items:center;gap:4px;min-width:0;width:100%;flex:1 1 auto;flex-wrap:nowrap}.audio-line .inline-controls input[type=range]{flex:1 1 auto;width:auto;min-width:38px;margin:0}.audio-line .inline-controls button{flex:0 0 31px;width:31px;min-height:30px;padding:3px}main.minimal .audio-line .inline-controls{flex:1 1 auto;width:100%}.media-line .media-title{flex:1;min-width:0;max-width:none;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;text-align:left;color:#dbe2ec}.setting-row.drive-setting{padding-left:10px}.confirm-backdrop{position:fixed;inset:0;z-index:1000;display:grid;place-items:center;padding:12px;background:rgba(0,0,0,.64);isolation:isolate}.confirm-dialog{position:relative;margin:0;width:min(100%,320px);max-height:calc(100% - 24px);overflow:auto;padding:16px;background:#282c34;border:1px solid #ffffff24;border-radius:12px;box-shadow:0 12px 40px #0009;color:#eef1f5}.confirm-dialog h2{margin:0 0 8px;color:#f1f4f8;font-size:15px;font-weight:600}.confirm-dialog p{margin:0;color:#c5ccd6;font-size:12px;line-height:1.5}.confirm-actions{display:flex;justify-content:flex-end;gap:8px;margin-top:16px}.confirm-actions button{flex:0 0 auto;min-width:80px;padding:7px 10px}.confirm-actions .dialog-confirm{background:#852f37;border-color:#c0545c}.confirm-actions .dialog-confirm:hover{border-color:#ff7781;color:#fff}
  .drag-handle{cursor:default}.drag-handle.draggable{cursor:grab}.drag-handle.draggable:active{cursor:grabbing}
  main.minimal .drag-handle{min-height:30px;align-self:stretch}
  button:focus-visible,input:focus-visible{outline:2px solid var(--tint);outline-offset:2px}
   .shortcut-row{display:flex;gap:6px}.shortcut-row input{min-width:0;flex:1;background:#ffffff0c;border:1px solid #ffffff24;border-radius:6px;padding:6px;color:#eef1f5;font:inherit}.shortcut-row button{flex:0 0 auto}.shortcut-help,.shortcut-status{font-size:10px;color:#aab2bf;margin-top:4px}.shortcut-status{color:#dbe2ec;overflow-wrap:anywhere}
   .audio-setting select{max-width:220px;min-width:0;background:#282c34;border:1px solid #ffffff24;border-radius:6px;padding:5px;color:#eef1f5;color-scheme:dark;font:inherit}.audio-setting select option{background:#282c34;color:#eef1f5}.setting-help{font-size:10px;color:#aab2bf;margin:3px 0 6px}.error-text{color:#ff9f9f}.mixer-row{display:flex;align-items:center;gap:6px;margin:5px 0}.mixer-name{width:110px;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:#dbe2ec}.mixer-row input[type=range]{flex:1;min-width:45px}.mixer-row .small{flex:0 0 auto;padding:4px 6px;font-size:10px}.update-row{display:flex;align-items:center;gap:8px;margin-top:6px}.update-row a{color:var(--tint);font-size:11px}.update-available{color:#9fe3b0;font-size:11px}.media-link{display:block;width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;text-align:left;color:#dbe2ec;cursor:pointer}.media-link:hover:not(:disabled){color:var(--tint);text-decoration:underline}.media-link:disabled{cursor:default;opacity:1}
   input[type="range"],input[type="checkbox"]{accent-color:var(--tint)}
  input[type="color"]{color-scheme:dark;border:1px solid color-mix(in srgb,var(--tint),white 24%);border-radius:5px;background:#ffffff10;padding:2px}
</style>
