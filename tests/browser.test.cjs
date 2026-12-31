const test = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const vm = require('node:vm');

function player(host, artwork='', detached=false) {
  const events={}, button={}, timers={}, requests=[];
  let time=0;
  class Media {
    play() { this.paused=false; return Promise.resolve(); }
    addEventListener() {}
  }
  const el=Object.assign(new Media(),{tagName:'AUDIO',currentTime:7,duration:90,paused:false,
    ended:false,volume:1,readyState:4,playbackRate:1});
  const context={
    URL,crypto:require('node:crypto'),performance:{now:()=>time},
    location:new URL(`https://${host}/watch?v=abcdefghijk`),
    unsafeWindow:{HTMLMediaElement:Media},window:{addEventListener(){}},
    document:{
      createElement:()=>({style:{},addEventListener:(type,fn)=>button[type]=fn}),
      addEventListener:(type,fn)=>events[type]=fn,
      querySelector:s=>s==='#movie_player video.html5-main-video'?el:null,
      querySelectorAll:()=>detached?[]:[el],
    },
    navigator:{mediaSession:{metadata:{title:'Track',artist:'Artist',artwork:[{src:artwork}]}}},
    setInterval:(fn,delay)=>timers[delay]=fn, GM_xmlhttpRequest:r=>requests.push(r),
  };
  vm.runInNewContext(readFileSync('tuiMusic.user.js','utf8'),context);
  return {el,requests,context,
    tick:()=>{time+=800;timers[50]()},
    emit:type=>events[type]({type,target:el}),
    approve:()=>button.click({isTrusted:true}),
    finish:()=>requests.at(-1).onload({status:204}),
    last:()=>JSON.parse(requests.at(-1).data)};
}

test('YouTube approval expires on ended before the URL changes, even during a POST',()=>{
  const p=player('www.youtube.com');
  p.tick();
  assert.equal(p.requests.length,0);
  p.approve();
  assert.equal(p.last().track.title,'Track');
  p.el.ended=true;
  p.emit('ended');
  p.finish();
  p.el.ended=false;
  p.emit('playing');
  p.tick();
  assert.equal(p.requests.length,2);
  assert.equal(p.last().track,null);
});

test('buffering preserves priority; a pause/resume during a POST changes it once',()=>{
  const p=player('music.youtube.com');
  p.tick();
  p.finish();
  p.el.readyState=1;
  p.tick();
  assert.equal(p.last().track.playing,true);
  assert.equal(p.last().resumes,0);
  p.el.readyState=4;
  p.el.paused=true; p.emit('pause');
  p.el.paused=false; p.emit('playing');
  p.finish(); p.tick();
  assert.equal(p.last().resumes,1);
  p.finish(); p.tick();
  assert.equal(p.last().resumes,1);
});

for (const [host,site,cover] of [
  ['soundcloud.com','soundcloud','https://i1.sndcdn.com/a.jpg'],
  ['music.yandex.ru','yandex','https://avatars.yandex.net/get-music-content/abc/400x400']
]) {
  test(`${site}: detached player, metadata, clock and pause`,()=>{
    const p=player(host,cover,true);
    p.el.play();
    p.tick();
    assert.deepEqual(p.last().track,{source:site,title:'Track',artist:'Artist',cover,
      position:7,duration:90,rate:1,playing:true});
    assert.equal(p.last().bars,null);
    p.finish();
    p.el.paused=true;
    p.emit('pause');
    assert.equal(p.last().track.playing,false);
  });
}

test('idle clears old artwork and invalidates a delayed image load',()=>{
  const html=readFileSync('src/widget.html','utf8'),images=[],queue=[];
  const context={performance:{now:()=>1},root:{style:{removeProperty(){}},classList:{toggle(){}}},
    art:{append:i=>images.push(i),querySelectorAll:()=>images.slice()},
    Image:class {constructor(){queue.push(this)} animate(){return {}} remove(){images.splice(images.indexOf(this),1)}},
    requestAnimationFrame(){},$:()=>({style:{},getAnimations:()=>[],offsetWidth:0,parentElement:{clientWidth:462}})};
  vm.runInNewContext(html.slice(html.indexOf('let coverKey='),html.indexOf('let events,timeout;')),context);
  const frame=title=>({track:title?{title,cover:title+'.jpg',playing:true,duration:120}:null,bars:[]});
  context.update(frame('A'));
  queue[0].crossOrigin=null;queue[0].onload();
  context.update(frame('B'));
  context.update(frame(null));
  queue[1].crossOrigin=null;queue[1].onload();
  context.update(frame('C'));
  assert.equal(images.length,0);
});

test('macOS retries when Spotify changes track during a snapshot',()=>{
  let index=0;
  const item={id:()=>String(index),name:()=>`Track ${index}`,artist:()=>{index=1;return 'Artist 1'},
    artworkUrl:()=>'',duration:()=>120000};
  const apps=[];
  const context={ObjC:{import(){},unwrap:value=>value.js},$:{NSRunningApplication:{runningApplicationsWithBundleIdentifier:
    ()=>({js:apps})}},
    Application:()=>({playerState:()=>'playing',currentTrack:item,playerPosition:()=>7})};
  vm.runInNewContext(readFileSync('src/media/spotify.js','utf8'),context);
  assert.deepEqual(JSON.parse(context.run()),{pid:0,track:null});
  apps.push({processIdentifier:42});
  const {pid,track}=JSON.parse(context.run());
  assert.equal(pid,42);
  assert.equal(track.title,'Track 1');
  assert.equal(track.artist,'Artist 1');
});
