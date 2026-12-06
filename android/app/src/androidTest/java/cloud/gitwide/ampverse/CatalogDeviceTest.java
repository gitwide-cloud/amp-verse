package cloud.gitwide.ampverse;
import android.content.*;
import androidx.test.platform.app.InstrumentationRegistry;
import androidx.media3.common.*;
import org.json.*;
import org.junit.Test;
import java.io.*;
import java.util.*;
import static org.junit.Assert.*;
public class CatalogDeviceTest {
    @Test public void largeOfflinePlaylistKeepsAllSongsAndAnalysisWithoutCursorWindowLimit()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        File folder=new File(context.getCacheDir(),"large-offline-"+UUID.randomUUID());assertTrue(folder.mkdir());
        File audio=new File(folder,"kept.wav");java.nio.file.Files.write(audio.toPath(),new byte[]{1,2,3,4});
        char[] waveform=new char[6144];Arrays.fill(waveform,'x');String data=new String(waveform)+" 🎧 Música 日本語";
        JSONArray entries=new JSONArray();
        for(int i=0;i<497;i++)entries.put(new JSONObject().put("file","kept.wav").put("media_id","song-"+i).put("title","Track "+i).put("preparation",new JSONObject().put("waveform",data).put("cue_in",i)));
        String document=new JSONObject().put("items",entries).toString();assertTrue(document.length()>3_000_000);
        File db=new File(folder,"ampdj/catalog.ampdb");
        try {
            CatalogStore.put(db,"offline-playlist",document);
            assertEquals(document,CatalogStore.get(db,"offline-playlist"));
            assertNull(CatalogStore.get(db,"absent"));
            List<MediaItem> songs=RadioOffline.items(folder);assertEquals(497,songs.size());
            assertEquals("song-496",songs.get(496).mediaId);
            assertEquals(-14,songs.get(496).mediaMetadata.extras.getDouble(PlaybackLoudness.EXTRA),0);
            assertEquals(data,new JSONObject(songs.get(496).mediaMetadata.extras.getString("amp-preparation")).getString("waveform"));
            assertArrayEquals(new byte[]{1,2,3,4},java.nio.file.Files.readAllBytes(audio.toPath()));
            CatalogStore.put(db,"empty","");assertEquals("",CatalogStore.get(db,"empty"));
        } finally {try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(folder.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(p->p.toFile().delete());}}
    }
    @Test public void offlineSourceTargetSurvivesCatalogRead()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        File folder=new File(context.getCacheDir(),"offline-level-"+UUID.randomUUID());assertTrue(folder.mkdir());
        File audio=new File(folder,"kept.wav");java.nio.file.Files.write(audio.toPath(),new byte[]{1,2,3,4});
        try {
            JSONObject source=new JSONObject().put("playback",new JSONObject().put("version",1).put("target_lufs",-16));
            JSONObject document=new JSONObject().put("source",source).put("items",new JSONArray().put(new JSONObject().put("file","kept.wav").put("title","Saved song")));
            CatalogStore.put(new File(folder,"ampdj/catalog.ampdb"),"offline-playlist",document.toString());
            List<MediaItem> songs=RadioOffline.items(folder);assertEquals(1,songs.size());
            assertEquals(-16,songs.get(0).mediaMetadata.extras.getDouble(PlaybackLoudness.EXTRA),0);
            assertArrayEquals(new byte[]{1,2,3,4},java.nio.file.Files.readAllBytes(audio.toPath()));
        } finally {try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(folder.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(p->p.toFile().delete());}}
    }
    @Test public void oldJsonIsRetiredOnlyAfterVerifiedLocalCopy()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        File folder=new File(context.getCacheDir(),"migration-"+UUID.randomUUID());File track=new File(folder,"ampdj/tracks/song.wav.json");track.getParentFile().mkdirs();
        java.nio.file.Files.write(track.toPath(),"{\"cue_in\":3.5,\"manual_override\":true}".getBytes(java.nio.charset.StandardCharsets.UTF_8));
        try{CatalogStore.migrateFolder(folder,false);assertFalse(track.exists());assertEquals(3.5,new JSONObject(CatalogStore.get(new File(folder,"ampdj/catalog.ampdb"),"tracks/song.wav.json")).getDouble("cue_in"),0);}
        finally{try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(folder.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(p->p.toFile().delete());}}
    }
    @Test public void embeddedCatalogAndPreparedCuesWorkWithoutServer()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        File file=File.createTempFile("amp-catalog-test-",".ampdb",context.getCacheDir());file.delete();
        try {
            CatalogStore.put(file,"tracks/song.wav.json","{\"cue_in\":2.5,\"cue_out\":12,\"bpm\":128,\"manual_cues\":[{\"number\":1,\"seconds\":3}]}");
            JSONObject prep=new JSONObject(CatalogStore.get(file,"tracks/song.wav.json"));
            assertEquals(128,prep.getInt("bpm"));
            MediaItem item=new MediaItem.Builder().setMediaId("test").setMediaMetadata(new MediaMetadata.Builder().setExtras(DjEngine.preparedExtras(prep.toString())).build()).build();
            assertEquals(2500,DjEngine.cueIn(item));assertEquals(12000,DjEngine.cueOut(item,20000));
            CatalogStore.put(file,"tracks/song.wav.json","{\"cue_in\":4}");
            assertEquals(4,new JSONObject(CatalogStore.get(file,"tracks/song.wav.json")).getInt("cue_in"));
        } finally {file.delete();}
    }
    @Test public void freshInstallContainsOnlyDemo()throws Exception {
        Context target=InstrumentationRegistry.getInstrumentation().getTargetContext();String token="demo-test-"+UUID.randomUUID();File sandbox=new File(target.getCacheDir(),token);assertTrue(sandbox.mkdir());String syncStatus=PlaylistSync.status;
        Context isolated=new ContextWrapper(target){@Override public File getFilesDir(){return sandbox;}@Override public File getNoBackupFilesDir(){return new File(sandbox,"no-backup");}@Override public SharedPreferences getSharedPreferences(String name,int mode){return target.getSharedPreferences(token+name,mode);}};
        try {JSONArray lists=PhonePlaylists.read(isolated);assertEquals(1,lists.length());assertEquals("Demo",lists.getJSONObject(0).getString("name"));assertEquals(0,lists.getJSONObject(0).getJSONArray("songs").length());}
        finally{PlaylistSync.status=syncStatus;target.deleteSharedPreferences(token+"phone-playlists");try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(sandbox.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(p->p.toFile().delete());}}
    }
}
