// ==UserScript==
// @name         tuiMusic — YouTube → OBS
// @namespace    https://github.com/pashtetusss777/tuiMusic
// @version      3.1.0
// @description  SoundCloud, Яндекс Музыка и YouTube Music автоматически. YouTube — только выбранный ролик.
// @match        https://www.youtube.com/*
// @match        https://music.youtube.com/*
// @match        https://soundcloud.com/*
// @match        https://www.soundcloud.com/*
// @match        https://music.yandex.ru/*
// @match        https://music.yandex.com/*
// @match        https://music.yandex.kz/*
// @match        https://music.yandex.by/*
// @match        https://music.yandex.uz/*
// @noframes
// @inject-into  auto
// @grant        unsafeWindow
// @grant        GM_xmlhttpRequest
// @connect      127.0.0.1
// @run-at       document-start
// ==/UserScript==

(() => {
  'use strict';
  const host = location.hostname;
  const site = host==='www.youtube.com' ? 'youtube' : host==='music.youtube.com' ? 'ytmusic' :
    host.endsWith('soundcloud.com') ? 'soundcloud' : 'yandex';
  const manual = site==='youtube';
  const external = site==='soundcloud' || site==='yandex';
  const id = crypto.randomUUID();
  const $ = selector => document.querySelector(selector);
  const text = selector => $(selector)?.textContent.trim();
  const videoId = () => {
    const url = new URL(location.href);
    const key = url.pathname === '/watch' ? url.searchParams.get('v') : url.pathname.match(/^\/live\/([^/]+)/)?.[1];
    return /^[\w-]{11}$/.test(key) ? key : '';
  };
  let allowed = '', sequence = 0, sending = false, published = false, resumes = 0;
  let currentAudio, paused = false;
  let nextSend = 0, nextInfo = 0, info, lastVideo, audio, stream, analyser, source, bins;
  const button = document.createElement('button');
  button.type = 'button';
  button.style.cssText = 'background:#20272b;color:#90f6d5;border:1px solid #6fae9c;border-radius:18px;' +
    'padding:8px 14px;cursor:pointer;font:600 14px system-ui;white-space:nowrap;margin:5px 8px 5px 0';

  function showButton() {
    if (!manual) return;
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
      data:JSON.stringify({id, sequence:n, resumes, track, bars}),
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
    paused = false;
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
  function externalInfo(media) {
    const sc = site==='soundcloud';
    const bar = sc ? '.playbackSoundBadge' :
      ':is([data-test-id="PLAYERBAR_DESKTOP"],[class*="PlayerBarDesktop_root"],.player-controls)';
    const name = sc ? '.playbackSoundBadge__titleLink' :
      ':is([data-test-id="PLAYERBAR_DESKTOP_TRACK_NAME"],[class*="Meta_title"],.track__title)';
    const by = sc ? '.playbackSoundBadge__lightLink' :
      ':is(a[href*="/artist/"],.track__artists)';
    const title = media?.title || $(`${bar} ${name}`)?.title || text(`${bar} ${name} span[aria-hidden="true"]`) || text(`${bar} ${name}`);
    const artist = media?.artist || text(`${bar} ${by}`);
    const image = $(`${bar} img`);
    const bg = $(`${bar} .sc-artwork`)?.style.backgroundImage;
    const cover = media?.artwork?.at(-1)?.src || image?.currentSrc || image?.src || bg?.match(/url\(["']?([^"')]+)/)?.[1] || '';
    const allowedArt = sc ? /^https:\/\/i[12]\.sndcdn\.com\// :
      /^https:\/\/avatars\.(?:mds\.yandex\.net|yandex\.(?:net|ru))\//;
    return {source:site, title:title?.slice(0,512), artist:(artist||'').slice(0,512),
      cover:cover.length<=2048 && allowedArt.test(cover) ? cover : ''};
  }
  function metadata(key) {
    const media = navigator.mediaSession?.metadata;
    if (external) return externalInfo(media);
    const music = !manual;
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
  // Both music sites can play through new Audio() without inserting it in the DOM.
  function observeAudio(el) {
    if (el.tagName!=='AUDIO' || currentAudio===el) return;
    currentAudio = el;
    nextSend = nextInfo = 0;
    if (!el.isConnected) {
      for (const event of ['pause','playing','ended']) el.addEventListener(event,onMedia);
    }
  }
  if (external) {
    try {
      const proto = unsafeWindow.HTMLMediaElement.prototype;
      const play = proto.play;
      const wrapped = function(...args) {
        const result = Reflect.apply(play,this,args);
        try { observeAudio(this); } catch {}
        return result;
      };
      proto.play = typeof exportFunction==='function' ? exportFunction(wrapped,unsafeWindow) : wrapped;
    } catch { /* The DOM player and Media Session remain available. */ }
  }
  function element() {
    if (!external) return $('#movie_player video.html5-main-video') || $('ytmusic-player video');
    if (currentAudio && !currentAudio.paused && !currentAudio.ended) return currentAudio;
    return [...document.querySelectorAll('audio')].find(el=>!el.paused && !el.ended) || currentAudio;
  }
  // Fallback for Web Audio players without an accessible media element.
  function controls() {
    const sc = site==='soundcloud';
    const state = navigator.mediaSession?.playbackState;
    const button = $('.playControls .playControl');
    const playing = sc && button ? button.classList.contains('playing') :
      state==='playing' || !!$('[data-test-id="PAUSE_BUTTON"],.player-controls__btn_pause');
    if (!playing && !published) return null;
    const time = selector => (text(selector)||'0').split(':').reduce((n,v)=>n*60+Number(v),0) || 0;
    const slider = $('[class*="PlayerBar"] input[type="range"][aria-label*="еремот"],[class*="ProgressBar"] input[type="range"]');
    const position = sc ? time('.playbackTimeline__timePassed span[aria-hidden="true"]') :
      Number(slider?.value) || time('[class*="Timecode_start"],.progress__left');
    const duration = sc ? time('.playbackTimeline__duration span[aria-hidden="true"]') :
      Number(slider?.max) || time('[class*="Timecode_end"],.progress__right');
    return {position,duration,playing,rate:1};
  }
  function tick() {
    if (manual && !allowed) return;
    const key = external ? '' : videoId();
    if (manual) {
      const current = $('ytd-watch-flexy[video-id]')?.getAttribute('video-id');
      if (key!==allowed || (current && current!==allowed)) { clear(); return; }
    }
    const video = element();
    const ad = !external && $('#movie_player.ad-showing');
    if (manual && video?.ended && !ad) { clear(); return; }
    const now = performance.now();
    if (sending || now<nextSend) return;
    const fallback = !video && external ? controls() : null;
    if ((!video && !fallback) || video?.ended || ad) {
      if (published) send(null,null);
      if (lastVideo) detach();
      return;
    }
    // Keep the approved video's metadata fixed while YouTube loads the next page.
    if (!info?.title || (!manual && now>=nextInfo)) {
      nextInfo = now+450;
      info = metadata(key);
    }
    if (!info?.title || (!published && video && (video.paused || video.readyState<2))) return;
    const playback = fallback || {position:Math.max(0,video.currentTime||0),
      duration:(!external && $('#movie_player.ytp-live')) || !Number.isFinite(video.duration) ? 0 : video.duration,
      rate:video.playbackRate||1, playing:!video.paused};
    if (paused && playback.playing) resumes++;
    paused = !playback.playing;
    nextSend = now+(playback.playing ? (fallback ? 300 : 45) : 750);
    send({...info,...playback},playback.playing && video?.readyState>=2 ? spectrum(video) : null);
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
    if (manual && allowed && videoId()!==allowed) clear();
    nextInfo = 0;
    showButton();
  });
  function onMedia(e) {
    if (external && e.type==='playing') observeAudio(e.target);
    if (e.target!==element()) return;
    if (manual && e.type==='ended' && !$('#movie_player.ad-showing')) { clear(); return; }
    if (e.type==='pause' && published) paused = true;
    nextSend=nextInfo=0;
    tick();
  }
  for (const event of ['playing','pause','ended']) document.addEventListener(event,onMedia,true);
  window.addEventListener('pagehide',clear);
  showButton();
  setInterval(showButton,1200);
  setInterval(tick,50);
})();
