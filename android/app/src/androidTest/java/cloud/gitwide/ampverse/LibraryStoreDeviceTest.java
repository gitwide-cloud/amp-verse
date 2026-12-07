package cloud.gitwide.ampverse;
import android.content.Context;
import android.net.Uri;
import androidx.media3.common.*;
import androidx.test.platform.app.InstrumentationRegistry;
import java.io.*;
import java.util.*;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;
public class LibraryStoreDeviceTest {
 @Test public void missingTitlesHaveStableFallbacksAndKeepSavedMetadata()throws Exception{
  Context c=InstrumentationRegistry.getInstrumentation().getTargetContext();String previous=CatalogStore.get(c,"library");File directory=new File(c.getFilesDir(),"audio");directory.mkdirs();File file=new File(directory,"library-title-fixture.wav");assertFalse(file.exists());
  try{
   java.nio.file.Files.write(file.toPath(),new byte[]{1,2,3});
   String prep="{\"cue_in\":1.25}";MediaItem source=new MediaItem.Builder().setMediaId("source").setUri(Uri.fromFile(file)).setMediaMetadata(new MediaMetadata.Builder().setArtist("Fixture artist").setAlbumTitle("Fixture album").setExtras(DjEngine.preparedExtras(prep)).build()).build();
   LibraryStore.write(c,LibraryStore.snapshot(c),Collections.singletonList(source));MediaItem restored=LibraryStore.read(c).get(0);
   assertEquals(file.getName(),restored.mediaMetadata.title.toString());assertEquals("Fixture artist",restored.mediaMetadata.artist.toString());assertEquals("Fixture album",restored.mediaMetadata.albumTitle.toString());assertEquals(prep,restored.mediaMetadata.extras.getString("amp-preparation"));
   JSONObject legacy=new JSONObject().put("file","audio/"+file.getName()).put("artist","Legacy artist");CatalogStore.put(c,"library",new JSONArray().put(legacy).toString());restored=LibraryStore.read(c).get(0);assertEquals(file.getName(),restored.mediaMetadata.title.toString());assertEquals("Legacy artist",restored.mediaMetadata.artist.toString());
   CatalogStore.put(c,"library",new JSONArray().put(new JSONObject().put("uri","content://media/external/audio/media/123").put("id","legacy-content").put("artist","Content artist")).toString());restored=LibraryStore.read(c).get(0);assertEquals("Audio track",restored.mediaMetadata.title.toString());assertEquals("Content artist",restored.mediaMetadata.artist.toString());assertEquals("legacy-content",restored.mediaId);
  }finally{CatalogStore.put(c,"library",previous==null?"[]":previous);file.delete();}
 }
 @Test public void localPlaylistTenSavedFilesKeepTheirSongIdentitiesAfterReload()throws Exception{
  Context c=InstrumentationRegistry.getInstrumentation().getTargetContext();String previous=CatalogStore.get(c,"library");java.util.List<File> files=new ArrayList<>();
  try{
   File audio=new File(c.getFilesDir(),"audio");audio.mkdirs();List<MediaItem> items=new ArrayList<>();JSONArray ids=new JSONArray();
   for(int n=0;n<10;n++){File file=new File(audio,"playlist-identity-fixture-"+n+".wav");assertFalse(file.exists());files.add(file);java.nio.file.Files.write(file.toPath(),new byte[]{1,2,3});String id="imported-song-"+n;ids.put(id);items.add(new MediaItem.Builder().setMediaId(id).setUri(Uri.fromFile(file)).build());}
   LibraryStore.write(c,LibraryStore.snapshot(c),items);JSONObject playlist=new JSONObject().put("id","ten-songs").put("songs",ids);
   assertEquals("A card with ten saved references must resolve its ten existing songs",10,PhonePlaylists.tracks(c,playlist).size());
   assertEquals("imported-song-0",LibraryStore.read(c).get(0).mediaId);
  }finally{CatalogStore.put(c,"library",previous==null?"[]":previous);for(File file:files)file.delete();}
 }
}
