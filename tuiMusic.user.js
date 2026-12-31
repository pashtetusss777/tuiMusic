// ==UserScript==
// @name         tuiMusic — YouTube → OBS
// @namespace    https://github.com/pashtetusss777/tuiMusic
// @version      3.0.0
// @description  YouTube Music автоматически. Обычный YouTube — только выбранный ролик.
// @match        https://www.youtube.com/*
// @match        https://music.youtube.com/*
// @noframes
// @inject-into  content
// @grant        GM_xmlhttpRequest
// @connect      127.0.0.1
// @run-at       document-idle
// ==/UserScript==

(() => {
  'use strict';
  const music = location.hostname === 'music.youtube.com';
  const id = crypto.randomUUID();
  const $ = selector => document.querySelector(selector);
  const text = selector => $(selector)?.textContent.trim();
  const videoId = () => {
    const url = new URL(location.href);
    const key = url.pathname === '/watch' ? url.searchParams.get('v') : url.pathname.match(/^\/live\/([^/]+)/)?.[1];
    return /^[\w-]{11}$/.test(key) ? key : '';
  };
  let allowed = '', sequence = 0, sending = false, published = false;
  let nextSend = 0, nextInfo = 0, info, lastVideo, audio, stream, analyser, source, bins;
  const button = document.createElement('button');
  button.type = 'button';
  button.style.cssText = 'background:#20272b;color:#90f6d5;border:1px solid #6fae9c;border-radius:18px;' +
    'padding:8px 14px;cursor:pointer;font:600 14px system-ui;white-space:nowrap;margin:5px 8px 5px 0';

  function showButton() {
    if (music) return;
    if (!videoId()) { button.remove(); return; }
    const parent = $('#above-the-fold #top-row') || $('ytd-watch-metadata #title') || $('#below');
    if (parent && button.parentNode !== parent) parent.prepend(button);
    const label = allowed ? '● В OBS · убрать' : 'В OBS';
    if (button.textContent !== label) button.textContent = label;
    button.style.background = allowed ? '#174937' : '#20272b';
  }

  function send(track, bars) {
    const n = ++sequence;
    const finish = failed => {
      if (sequence !== n) return;
      sending = false;
      if (failed) nextSend = performance.now() + 1800;
    };
    sending = true;
    published = !!track;
    GM_xmlhttpRequest({
      method:'POST', url:'http://127.0.0.1:17834/zen', anonymous:true, timeout:1600,
      headers:{'Content-Type':'application/json','X-Music-Widget':'zen'},
      data:JSON.stringify({id, sequence:n, track, bars}),
      onload:r=>finish(r.status!==204), onerror:()=>finish(true),
      ontimeout:()=>finish(true), onabort:()=>finish(true)
    });
  }

  function detach() {
    source?.disconnect();
    analyser?.disconnect();
    stream?.getTracks().forEach(t=>t.stop());
    stream = source = analyser = lastVideo = bins = null;
  }
  function clear() {
    allowed = '';
    if (published) send(null,null);
    detach();
    info = null;
    nextSend = nextInfo = 0;
    showButton();
  }
  function attach(video) {
    detach();
    lastVideo = video;
    try {
      audio ??= new AudioContext();
      if (audio.state==='suspended') audio.resume().catch(()=>{});
      const capture = video.captureStream || video.mozCaptureStream;
      if (!capture) return;
      stream = capture.call(video);
      const connect = () => {
        const track = stream?.getAudioTracks().find(t=>t.readyState==='live');
        if (!track || source?.mediaStream.getAudioTracks()[0]===track) return;
        source?.disconnect();
        source = audio.createMediaStreamSource(new MediaStream([track]));
        analyser = audio.createAnalyser();
        analyser.fftSize = 2048;
        analyser.smoothingTimeConstant = .56;
        bins = new Float32Array(analyser.frequencyBinCount);
        source.connect(analyser);
      };
      stream.addEventListener('addtrack',connect);
      stream.addEventListener('removetrack',connect);
      connect();
    } catch { /* Some media elements allow playback but no analysis. */ }
  }
  function spectrum(video) {
    if (video !== lastVideo) attach(video);
    if (!analyser || audio.state !== 'running' || video.muted || !video.volume) return null;
    analyser.getFloatFrequencyData(bins);
    const bars = [];
    let low = 2;
    for (let j=0; j<56; j++) {
      const high = Math.max(low+1,Math.round(2*Math.pow(370,(j+1)/56)));
      let db = -Infinity;
      for (let i=low; i<high; i++) db = Math.max(db,bins[i]);
      bars.push(Math.round(Math.min(100,Math.max(0,(db+72+.24*j)*1.75))));
      low = high;
    }
    return bars;
  }
  function metadata(key) {
    const media = navigator.mediaSession?.metadata;
    const bar = 'ytmusic-player-bar ';
    const title = music ? text(bar+'.title') || media?.title :
      text('ytd-watch-metadata h1') || text('#above-the-fold h1') || media?.title;
    const artist = music ? text(bar+'.byline a') || media?.artist :
      text('ytd-video-owner-renderer #channel-name a') || media?.artist;
    let cover = '';
    if (music) {
      const thumb = media?.artwork?.at(-1)?.src || $(bar+'img.image')?.src || '';
      if (/^https:\/\/(lh3\.googleusercontent\.com|lh3\.ggpht\.com|i1?\.ytimg\.com)\//.test(thumb))
        cover = thumb;
    }
    if (!cover && key) cover = `https://i.ytimg.com/vi/${key}/hqdefault.jpg`;
    return {source:music?'ytmusic':'youtube',title:title?.slice(0,512),
      artist:(artist||'').slice(0,512),cover:cover.slice(0,2048)};
  }
  function tick() {
    if (!music && !allowed) return;
    const key = videoId();
    if (!music) {
      const current = $('ytd-watch-flexy[video-id]')?.getAttribute('video-id');
      if (key!==allowed || (current && current!==allowed)) { clear(); return; }
    }
    const now = performance.now();
    if (sending || now<nextSend) return;
    const video = $('#movie_player video.html5-main-video') || $('ytmusic-player video');
    if (!video || video.ended || $('#movie_player.ad-showing')) {
      if (published) send(null,null);
      if (lastVideo) detach();
      return;
    }
    // Keep the approved video's metadata fixed while YouTube loads the next page.
    if (!info?.title || (music && now>=nextInfo)) {
      nextInfo = now+450;
      info = metadata(key);
    }
    if (!info?.title || (!published && video.paused)) return;
    const playing = !video.paused && video.readyState>=2;
    const live = $('#movie_player.ytp-live') || !Number.isFinite(video.duration);
    const track = {...info,position:Math.max(0,video.currentTime||0),duration:live?0:video.duration,
      rate:video.playbackRate||1,playing};
    nextSend = now+(playing?45:750);
    send(track,playing?spectrum(video):null);
  }

  button.addEventListener('click',e=>{
    if (!e.isTrusted) return;
    if (allowed) { clear(); return; }
    allowed = videoId();
    info = null;
    nextSend = nextInfo = 0;
    showButton();
    tick();
    audio?.resume().catch(()=>{});
  });
  for (const event of ['pointerdown','keydown'])
    document.addEventListener(event,()=>audio?.resume().catch(()=>{}),true);
  document.addEventListener('yt-navigate-finish',()=>{
    if (!music && allowed && videoId()!==allowed) clear();
    nextInfo = 0;
    showButton();
  });
  document.addEventListener('playing',()=>{nextSend=nextInfo=0; tick()},true);
  document.addEventListener('pause',()=>{nextSend=0; tick()},true);
  window.addEventListener('pagehide',clear);
  showButton();
  setInterval(showButton,1200);
  setInterval(tick,50);
})();
