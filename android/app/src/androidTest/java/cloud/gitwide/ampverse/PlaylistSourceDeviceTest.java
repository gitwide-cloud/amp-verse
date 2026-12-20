package cloud.gitwide.ampverse;

import android.content.*;
import android.net.Uri;
import androidx.media3.common.*;
import androidx.test.platform.app.InstrumentationRegistry;
import org.json.*;
import org.junit.Test;
import java.util.*;
import static org.junit.Assert.*;

/** Disposable emulator data only: source slots never alter audio or preparation. */
public class PlaylistSourceDeviceTest {
 @Test public void sourceFollowsTheCurrentSongInAMixedQueue() {
  assertEquals("Saved on this phone", MainActivity.playbackSource(MediaItem.fromUri("content://media/audio/1")));
  assertEquals("Streaming from server", MainActivity.playbackSource(new MediaItem.Builder()
    .setMediaId("amp-private:test:1").setUri("http://fixture/api/player/audio").build()));
  assertEquals("Downloaded on this phone", MainActivity.playbackSource(MediaItem.fromUri("file:///radio-offline/demo/song.mp3")));
  assertEquals("Network stream", MainActivity.playbackSource(MediaItem.fromUri("https://fixture/audio")));
 }
 MediaItem song(String id,String artist,String title){return new MediaItem.Builder().setMediaId(id).setUri(Uri.parse("content://fixture/audio/"+id)).setMediaMetadata(new MediaMetadata.Builder().setArtist(artist).setTitle(title).build()).build();}
 JSONObject metadata()throws Exception{return new JSONObject().put("import_id","source-"+UUID.randomUUID()).put("source","https://example.invalid/playlist").put("title","Fixture playlist").put("items",new JSONArray().put(new JSONObject().put("id","a").put("artist","Artist").put("title","Owned")).put(new JSONObject().put("id","b").put("artist","Other").put("title","Missing")).put(new JSONObject().put("id","c").put("artist","Artist").put("title","Owned")));}
 @Test public void exactCompletionKeepsMiddlePositionAndRepeatsAcrossReload()throws Exception {
  Context c=InstrumentationRegistry.getInstrumentation().getTargetContext();String before=CatalogStore.get(c,"library");SharedPreferences prefs=c.getSharedPreferences("phone-playlists",0);String prior=prefs.getString("lists",null);
  try{LibraryStore.write(c,LibraryStore.snapshot(c),Collections.singletonList(song("owned","Artist","Owned")));JSONObject meta=metadata();JSONObject list=PhoneSourcePlaylists.create(c,meta,"Fixture",PhoneSourcePlaylists.stamp(LibraryStore.snapshot(c)));assertEquals("[\"owned\",\"owned\"]",list.getJSONArray("songs").toString());PhoneSourcePlaylists.fill(c,meta.getString("import_id"),"b",song("download","Unrecognized","Different saved name"));JSONObject restored=PhonePlaylists.local(c).getJSONObject(PhonePlaylists.local(c).length()-1);assertEquals("[\"owned\",\"download\",\"owned\"]",restored.getJSONArray("songs").toString());assertEquals(3,restored.getJSONObject(PhoneSourcePlaylists.FIELD).getJSONArray("entries").length());
   try{PhoneSourcePlaylists.fill(c,meta.getString("import_id"),"b",song("replacement","Other","Missing"));fail("filled slot must not be silently replaced");}catch(IllegalStateException expected){assertTrue(expected.getMessage().contains("already filled"));}
  }finally{CatalogStore.put(c,"library",before==null?"[]":before);SharedPreferences.Editor editor=prefs.edit();if(prior==null)editor.remove("lists");else editor.putString("lists",prior);assertTrue(editor.commit());}
 }
 @Test public void changedLibraryRefusesStalePreviewAndManualListEditsFreezeFilling()throws Exception {
  Context c=InstrumentationRegistry.getInstrumentation().getTargetContext();String before=CatalogStore.get(c,"library");SharedPreferences prefs=c.getSharedPreferences("phone-playlists",0);String prior=prefs.getString("lists",null);
  try{LibraryStore.write(c,LibraryStore.snapshot(c),Collections.singletonList(song("one","Artist","Owned")));String stamp=PhoneSourcePlaylists.stamp(LibraryStore.snapshot(c));LibraryStore.write(c,LibraryStore.snapshot(c),Arrays.asList(song("one","Artist","Owned"),song("two","Next","Song")));
   try{PhoneSourcePlaylists.create(c,metadata(),"Fixture",stamp);fail("stale preview");}catch(IllegalStateException expected){assertTrue(expected.getMessage().contains("Library changed"));}
   JSONObject meta=metadata(),list=PhoneSourcePlaylists.create(c,meta,"Fixture",PhoneSourcePlaylists.stamp(LibraryStore.snapshot(c)));list.put("songs",new JSONArray().put("two"));PhonePlaylists.save(c,list);PhoneSourcePlaylists.reconcile(c);JSONObject restored=PhonePlaylists.local(c).getJSONObject(PhonePlaylists.local(c).length()-1);assertEquals("[\"two\"]",restored.getJSONArray("songs").toString());assertFalse(restored.getJSONObject(PhoneSourcePlaylists.FIELD).getBoolean("auto_fill"));
  }finally{CatalogStore.put(c,"library",before==null?"[]":before);SharedPreferences.Editor editor=prefs.edit();if(prior==null)editor.remove("lists");else editor.putString("lists",prior);assertTrue(editor.commit());}
 }
 @Test public void officialMetadataParsersKeepUnavailablePositionsAndRejectLookalikeHosts()throws Exception {
  assertEquals("youtube",PlaylistService.source("https://music.youtube.com/playlist?list=PLabc")[0]);try{PlaylistService.source("https://youtube.com.evil.invalid/playlist?list=x");fail("lookalike host");}catch(java.io.IOException expected){}
  JSONArray rows=new JSONArray();PlaylistService.youtubePage(new JSONObject("{\"items\":[{\"snippet\":{\"title\":\"Artist - Song (Official Video)\",\"resourceId\":{\"videoId\":\"abc\"}}},{\"snippet\":{\"title\":\"Private video\"}}]}"),rows);assertEquals(2,rows.length());assertEquals("Song",rows.getJSONObject(0).getString("title"));assertFalse(rows.getJSONObject(1).getBoolean("available"));
  rows=new JSONArray();PlaylistService.spotifyPage(new JSONObject("{\"items\":[{\"item\":{\"name\":\"Song\",\"artists\":[{\"name\":\"Artist\"}],\"duration_ms\":180000}}]}"),rows);assertFalse(rows.getJSONObject(0).getBoolean("available"));assertEquals(180,rows.getJSONObject(0).getDouble("duration"),0.001);
 }
 @Test public void separateDownloaderEntryAndHostSourceSetupAreReachableWithoutPlayback()throws Exception{
  Context c=InstrumentationRegistry.getInstrumentation().getTargetContext();androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());String owner=PlaybackService.owner();
  Intent downloader=c.getPackageManager().getLaunchIntentForPackage("cloud.gitwide.ampverse.downloader");assertNotNull("Actual Downloader companion must be installed",downloader);c.startActivity(downloader.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));assertTrue(device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("ϟ AMP VERSE · Downloader")),10000));
  androidx.test.uiautomator.BySelector importer=androidx.test.uiautomator.By.desc("Open Playlist importer");
  assertTrue("Downloader exposes Playlist importer",device.wait(androidx.test.uiautomator.Until.hasObject(importer),5000));
  device.findObject(importer).click();
  assertTrue("Playlist importer opened",device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("Import playlist")),5000));
  assertTrue("Playlist importer shows To find",device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("To find")),5000));
  CardScreenshots.capture("playlist-importer-phone.png");
  androidx.test.uiautomator.BySelector toFind=androidx.test.uiautomator.By.desc("Open To find");
  assertTrue("To find action is available",device.wait(androidx.test.uiautomator.Until.hasObject(toFind),5000));
  device.findObject(toFind).click();
  assertTrue("To find opens the missing songs list",device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("Copy all remaining songs")),5000));
  CardScreenshots.capture("playlist-to-find-phone.png");
  device.pressBack();
  c.startActivity(new Intent(c,PlaylistServiceActivity.class).putExtra("url","https://www.youtube.com/playlist?list=PLfixture").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));assertTrue(device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("YouTube Data API key")),5000));CardScreenshots.capture("playlist-source-access-phone.png");device.pressBack();assertEquals(owner,PlaybackService.owner());
 }

}
