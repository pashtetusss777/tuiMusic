// JavaScript for Automation (osascript). Avoid launching Spotify when closed.
function run() {
  ObjC.import('AppKit');
  const apps = ObjC.unwrap($.NSRunningApplication.runningApplicationsWithBundleIdentifier('com.spotify.client'));
  if (!apps.length) return JSON.stringify({pid:0,track:null});
  const pid = Number(apps[0].processIdentifier);
  const app = Application(pid);
  for (let attempt=0; attempt<2; attempt++) {
    const state = app.playerState();
    if (state === 'stopped') return JSON.stringify({pid,track:null});
    const item = app.currentTrack;
    const key = item.id();
    const track = {
      source:'spotify', title:item.name(), artist:item.artist() || '',
      cover:item.artworkUrl() || '', position:app.playerPosition() || 0,
      duration:item.duration()/1000 || 0, rate:1, playing:state === 'playing'
    };
    if (track.title && key && key === app.currentTrack.id())
      return JSON.stringify({pid,track});
  }
  // The track changed mid-read. The next poll will retry.
  return 'null';
}
