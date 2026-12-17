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
    @Test public void bulkContentWizardCountsFilteredSongsBeyondTheVisiblePageAndCancels()throws Exception{
        Context target=InstrumentationRegistry.getInstrumentation().getTargetContext();
        androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        try(androidx.test.core.app.ActivityScenario<MainActivity> screen=androidx.test.core.app.ActivityScenario.launch(new Intent(target,MainActivity.class))){
            screen.onActivity(activity->{try{
                java.lang.reflect.Field limit=MainActivity.class.getDeclaredField("queueLimit");limit.setAccessible(true);limit.setInt(activity,1);
                java.lang.reflect.Field tab=MainActivity.class.getDeclaredField("libraryTab");tab.setAccessible(true);tab.set(activity,"Songs");
                List<MediaItem> songs=new ArrayList<>();
                for(String title:new String[]{"Bulk match one","Bulk match two","Other song"})songs.add(new MediaItem.Builder().setMediaId(title).setUri("file:///bulk-fixture/"+title).setMediaMetadata(new MediaMetadata.Builder().setTitle(title).build()).build());
                android.widget.LinearLayout rows=new android.widget.LinearLayout(activity);rows.setOrientation(android.widget.LinearLayout.VERTICAL);activity.setContentView(rows);
                java.lang.reflect.Method draw=MainActivity.class.getDeclaredMethod("drawMusicRows",android.widget.LinearLayout.class,List.class,boolean.class,boolean.class,String.class);draw.setAccessible(true);draw.invoke(activity,rows,songs,false,true,"bulk match");
                android.widget.Button mark=rows.findViewWithTag("library-mark-content");assertNotNull(mark);assertTrue(mark.getText().toString().contains("2 matching songs"));mark.performClick();
            }catch(Exception error){throw new AssertionError(error);}});
            assertTrue(device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("All 2 matching songs")),3000));device.findObject(androidx.test.uiautomator.By.text("All 2 matching songs")).click();
            assertTrue(device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("Explicit")),3000));device.findObject(androidx.test.uiautomator.By.text("Explicit")).click();
            assertTrue(device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("Mark 2 songs Explicit?")),3000));
            device.findObject(androidx.test.uiautomator.By.text(java.util.regex.Pattern.compile("(?i)Cancel"))).click();InstrumentationRegistry.getInstrumentation().waitForIdleSync();
            assertFalse(device.hasObject(androidx.test.uiautomator.By.text("Mark 2 songs Explicit?")));
        }
    }
    @Test public void bulkContentReviewUsesVerifiedFieldEditsAndReportsChangedAudio()throws Exception{
        Context target=InstrumentationRegistry.getInstrumentation().getTargetContext();
        File sandbox=new File(target.getCacheDir(),"bulk-content-"+UUID.randomUUID());assertTrue(sandbox.mkdir());
        Context isolated=new ContextWrapper(target){@Override public File getFilesDir(){return sandbox;}};
        List<File> files=new ArrayList<>();
        try{
            JSONArray rows=new JSONArray();
            for(int i=0;i<3;i++){
                File audio=new File(target.getFilesDir(),"updates/bulk-content-"+UUID.randomUUID()+".mp3");files.add(audio);
                assertTrue(audio.getParentFile().isDirectory()||audio.getParentFile().mkdirs());
                byte[] bytes={(byte)i,3,5,7};java.nio.file.Files.write(audio.toPath(),bytes);
                StringBuilder hash=new StringBuilder();for(byte value:java.security.MessageDigest.getInstance("SHA-256").digest(bytes))hash.append(String.format(Locale.ROOT,"%02x",value&255));
                JSONObject prep=new JSONObject().put("source_sha256",hash.toString()).put("cue_in",4+i).put("bpm",128).put("content_advisory","Unknown");
                android.net.Uri uri=androidx.core.content.FileProvider.getUriForFile(target,target.getPackageName()+".updates",audio);
                rows.put(new JSONObject().put("uri",uri.toString()).put("id","batch-song-"+i).put("preparation",prep.toString()).put("future-field","keep"));
            }
            CatalogStore.put(isolated,"library",rows.toString());CatalogStore.put(isolated,"playlists","untouched-playlist-fixture");
            List<MediaItem> selected=LibraryStore.read(isolated);
            java.nio.file.Files.write(files.get(1).toPath(),new byte[]{9,9});
            java.util.concurrent.atomic.AtomicReference<ContentReviewBatch.Progress> finished=new java.util.concurrent.atomic.AtomicReference<>();
            java.util.concurrent.CountDownLatch done=new java.util.concurrent.CountDownLatch(1);
            ContentReviewBatch batch=new ContentReviewBatch(selected.size(),index->ContentReviewProtocol.capture(isolated,selected.get(index)).save("Explicit"),progress->{if(progress.finished){finished.set(progress);done.countDown();}});
            batch.start();assertTrue("Batch completion",done.await(10,java.util.concurrent.TimeUnit.SECONDS));
            assertEquals(2,finished.get().saved);assertEquals(1,finished.get().failed);assertTrue(finished.get().firstError.contains("audio changed"));
            JSONArray saved=new JSONArray(CatalogStore.get(isolated,"library"));
            for(int i=0;i<3;i++){
                JSONObject before=new JSONObject(rows.getJSONObject(i).getString("preparation"));
                if(i!=1)before.put("content_advisory","Explicit");
                assertEquals(before.toString(),saved.getJSONObject(i).getString("preparation"));
                assertEquals("keep",saved.getJSONObject(i).getString("future-field"));
                assertArrayEquals(i==1?new byte[]{9,9}:new byte[]{(byte)i,3,5,7},java.nio.file.Files.readAllBytes(files.get(i).toPath()));
            }
            assertEquals("untouched-playlist-fixture",CatalogStore.get(isolated,"playlists"));
        }finally{for(File file:files)file.delete();try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(sandbox.toPath())){paths.sorted(Comparator.reverseOrder()).forEach(path->path.toFile().delete());}}
    }
    @Test public void localContentReviewVerifiesBytesAndNeverWritesAudio()throws Exception{
        Context target=InstrumentationRegistry.getInstrumentation().getTargetContext();File sandbox=new File(target.getCacheDir(),"local-content-bytes-"+UUID.randomUUID());assertTrue(sandbox.mkdir());
        Context isolated=new ContextWrapper(target){@Override public File getFilesDir(){return sandbox;}};
        File audio=new File(target.getFilesDir(),"updates/content-review-"+UUID.randomUUID()+".mp3");assertTrue(audio.getParentFile().isDirectory()||audio.getParentFile().mkdirs());
        try{
            byte[] bytes={1,3,5,7,9};java.nio.file.Files.write(audio.toPath(),bytes);StringBuilder hash=new StringBuilder();for(byte value:java.security.MessageDigest.getInstance("SHA-256").digest(bytes))hash.append(String.format(Locale.ROOT,"%02x",value&255));
            android.net.Uri uri=androidx.core.content.FileProvider.getUriForFile(target,target.getPackageName()+".updates",audio);
            JSONObject prep=new JSONObject().put("source_sha256",hash.toString()).put("cue_in",4);JSONArray rows=new JSONArray().put(new JSONObject().put("uri",uri.toString()).put("id","local-byte-song").put("preparation",prep.toString()));CatalogStore.put(isolated,"library",rows.toString());
            MediaItem loaded=LibraryStore.read(isolated).get(0);ContentReviewProtocol.SavedReview saved=ContentReviewProtocol.capture(isolated,loaded).save("Clean");assertEquals("in the phone Library",saved.destination());assertEquals("Clean",AdvisoryMediaItem.manual(saved.adopt(loaded)));assertArrayEquals(bytes,java.nio.file.Files.readAllBytes(audio.toPath()));assertEquals(4,DjEngine.preparation(LibraryStore.read(isolated).get(0)).getInt("cue_in"));
            MediaItem current=LibraryStore.read(isolated).get(0);ContentReviewProtocol.Review stale=ContentReviewProtocol.capture(isolated,current);String before=CatalogStore.get(isolated,"library");java.nio.file.Files.write(audio.toPath(),new byte[]{2,4,6});
            try{stale.save("Explicit");fail("Replaced audio cannot inherit the marking");}catch(IOException expected){assertTrue(expected.getMessage().contains("audio changed since analysis"));}assertEquals(before,CatalogStore.get(isolated,"library"));
        }finally{audio.delete();try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(sandbox.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(path->path.toFile().delete());}}
    }
    @Test public void localContentFieldEditKeepsNewerCuesAndUnknownLibraryFields()throws Exception{
        Context target=InstrumentationRegistry.getInstrumentation().getTargetContext();File sandbox=new File(target.getCacheDir(),"local-content-field-"+UUID.randomUUID());assertTrue(sandbox.mkdir());
        Context isolated=new ContextWrapper(target){@Override public File getFilesDir(){return sandbox;}};
        try{
            String hash=String.join("",Collections.nCopies(64,"a"));
            JSONObject prep=new JSONObject().put("source_sha256",hash).put("cue_in",4).put("content_advisory","Unknown").put("loudness_gain",-3);
            JSONArray rows=new JSONArray().put(new JSONObject().put("uri","content://fixture/song").put("id","song").put("title","Local song").put("future-field","keep me").put("preparation",prep.toString()));
            CatalogStore.put(isolated,"library",rows.toString());
            MediaItem loaded=LibraryStore.read(isolated).get(0);LibraryStore.ContentEdit edit=LibraryStore.captureContent(isolated,loaded);LibraryStore.Snapshot structural=LibraryStore.snapshot(isolated);
            rows.getJSONObject(0).put("preparation",new JSONObject(prep.toString()).put("cue_in",9).toString());rows.put(new JSONObject().put("uri","content://fixture/other").put("id","other").put("future-field",42));CatalogStore.put(isolated,"library",rows.toString());
            edit.save(isolated,"Clean");JSONArray saved=new JSONArray(CatalogStore.get(isolated,"library"));JSONObject marked=new JSONObject(saved.getJSONObject(0).getString("preparation"));
            assertEquals(2,saved.length());assertEquals("keep me",saved.getJSONObject(0).getString("future-field"));assertEquals(42,saved.getJSONObject(1).getInt("future-field"));assertEquals(9,marked.getInt("cue_in"));assertEquals(-3,marked.getInt("loudness_gain"));assertEquals("Clean",marked.getString("content_advisory"));assertEquals(hash,marked.getString("source_sha256"));
            assertEquals(loaded.localConfiguration,edit.adopt(loaded,"Clean").localConfiguration);assertEquals(4,DjEngine.preparation(edit.adopt(loaded,"Clean")).getInt("cue_in"));assertNull(edit.adopt(AdvisoryMediaItem.withManual(loaded,"Explicit"),"Clean"));
            try{edit.save(isolated,"Explicit");fail("Another marking must not be replaced");}catch(IOException expected){assertTrue(expected.getMessage().contains("Newer edits were kept"));}
            try{LibraryStore.write(isolated,structural,structural.items);fail("A structural save must not erase the field edit");}catch(IOException expected){assertTrue(expected.getMessage().contains("newer edits were kept"));}
            assertEquals(saved.toString(),CatalogStore.get(isolated,"library"));
        }finally{try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(sandbox.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(path->path.toFile().delete());}}
    }
    @Test public void localContentFieldEditRejectsChangedSourceAndWrongLibrary()throws Exception{
        Context target=InstrumentationRegistry.getInstrumentation().getTargetContext();File sandbox=new File(target.getCacheDir(),"local-content-source-"+UUID.randomUUID());assertTrue(sandbox.mkdir());
        Context isolated=new ContextWrapper(target){@Override public File getFilesDir(){return sandbox;}};
        try{
            JSONObject prep=new JSONObject().put("source_sha256",String.join("",Collections.nCopies(64,"a")));
            JSONArray rows=new JSONArray().put(new JSONObject().put("uri","content://fixture/song").put("id","song").put("preparation",prep.toString()));CatalogStore.put(isolated,"library",rows.toString());
            MediaItem loaded=LibraryStore.read(isolated).get(0);LibraryStore.ContentEdit edit=LibraryStore.captureContent(isolated,loaded);
            Context other=new ContextWrapper(target){@Override public File getFilesDir(){return new File(sandbox,"other");}};
            try{edit.save(other,"Clean");fail("Wrong Library");}catch(IOException expected){assertTrue(expected.getMessage().contains("another Library"));}assertFalse(CatalogStore.file(other).exists());
            rows.getJSONObject(0).put("preparation",new JSONObject(prep.toString()).put("source_sha256",String.join("",Collections.nCopies(64,"b"))).toString());CatalogStore.put(isolated,"library",rows.toString());
            try{edit.save(isolated,"Clean");fail("Changed audio");}catch(IOException expected){assertTrue(expected.getMessage().contains("song or its content marking changed"));}assertEquals(rows.toString(),CatalogStore.get(isolated,"library"));
            try{LibraryStore.captureContent(isolated,loaded);fail("Stale loaded source");}catch(IOException expected){assertTrue(expected.getMessage().contains("song changed in Library"));}
            rows.getJSONObject(0).put("preparation",prep.toString());rows.put(new JSONObject(rows.getJSONObject(0).toString()));CatalogStore.put(isolated,"library",rows.toString());
            try{LibraryStore.captureContent(isolated,loaded);fail("Ambiguous reference");}catch(IOException expected){assertTrue(expected.getMessage().contains("ambiguous"));}
            JSONObject legacyPrep=new JSONObject(prep.toString()).put("extensions",new JSONObject().put("content_advisory","Unknown"));
            rows=new JSONArray().put(new JSONObject().put("uri","content://fixture/song").put("id","song").put("preparation",legacyPrep.toString()));CatalogStore.put(isolated,"library",rows.toString());
            MediaItem legacyLoaded=LibraryStore.read(isolated).get(0);LibraryStore.ContentEdit legacyEdit=LibraryStore.captureContent(isolated,legacyLoaded);
            legacyPrep.getJSONObject("extensions").put("content_advisory","Explicit");rows.getJSONObject(0).put("preparation",legacyPrep.toString());CatalogStore.put(isolated,"library",rows.toString());
            try{legacyEdit.save(isolated,"Clean");fail("A nested legacy marking must not be masked by a stale root marking");}catch(IOException expected){assertTrue(expected.getMessage().contains("Newer edits were kept"));}
            assertEquals(rows.toString(),CatalogStore.get(isolated,"library"));assertNull(legacyEdit.adopt(LibraryStore.read(isolated).get(0),"Clean"));
        }finally{try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(sandbox.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(path->path.toFile().delete());}}
    }
    @Test public void newlyArrivingLegacyIndexesCannotBeShadowedByAnOlderSnapshot()throws Exception{
        Context target=InstrumentationRegistry.getInstrumentation().getTargetContext();File sandbox=new File(target.getCacheDir(),"legacy-arrival-owner-"+UUID.randomUUID());assertTrue(sandbox.mkdir());
        Context isolated=new ContextWrapper(target){@Override public File getFilesDir(){return sandbox;}};
        try{
            LibraryStore.Snapshot empty=LibraryStore.snapshot(isolated);File fallback=new File(sandbox,"library.json");String old="[{\"uri\":\"content://fixture/first\",\"id\":\"first\"}]";java.nio.file.Files.write(fallback.toPath(),old.getBytes(java.nio.charset.StandardCharsets.UTF_8));
            try{LibraryStore.write(isolated,empty,empty.items);fail("An arriving legacy index must not be hidden by a stale empty save");}catch(IOException expected){assertTrue(expected.getMessage().contains("newer edits were kept"));}assertNull(CatalogStore.get(isolated,"library"));
            LibraryStore.Snapshot fromFallback=LibraryStore.snapshot(isolated);File preferred=new File(sandbox,"ampdj/library.json");assertTrue(preferred.getParentFile().mkdirs());String newer=old.replace("first","second");java.nio.file.Files.write(preferred.toPath(),newer.getBytes(java.nio.charset.StandardCharsets.UTF_8));
            try{LibraryStore.write(isolated,fromFallback,fromFallback.items);fail("A newer preferred index must not be hidden by the fallback snapshot");}catch(IOException expected){assertTrue(expected.getMessage().contains("newer edits were kept"));}assertNull(CatalogStore.get(isolated,"library"));assertEquals("second",LibraryStore.read(isolated).get(0).mediaId);
        }finally{try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(sandbox.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(path->path.toFile().delete());}}
    }
    @Test public void localLibraryWriteRejectsStaleSnapshotsAndKeepsNewerPreparation()throws Exception{
        Context target=InstrumentationRegistry.getInstrumentation().getTargetContext();File sandbox=new File(target.getCacheDir(),"local-review-owner-"+UUID.randomUUID());assertTrue(sandbox.mkdir());
        Context isolated=new ContextWrapper(target){@Override public File getFilesDir(){return sandbox;}};
        try{
            androidx.media3.common.MediaItem first=new androidx.media3.common.MediaItem.Builder().setMediaId("first").setUri("content://fixture/first").setMediaMetadata(new MediaMetadata.Builder().setTitle("First").setExtras(DjEngine.preparedExtras("{\"cue_in\":4,\"content_advisory\":\"Unknown\"}" )).build()).build();
            androidx.media3.common.MediaItem second=new androidx.media3.common.MediaItem.Builder().setMediaId("second").setUri("content://fixture/second").build();
            LibraryStore.write(isolated,LibraryStore.snapshot(isolated),new ArrayList<>(Collections.singletonList(first)));
            LibraryStore.Snapshot stale=LibraryStore.snapshot(isolated);String original=CatalogStore.get(isolated,"library");JSONArray edited=new JSONArray(original);JSONObject row=edited.getJSONObject(0);row.put("preparation",new JSONObject(row.getString("preparation")).put("content_advisory","Clean").toString());String reviewed=edited.toString();
            assertTrue(CatalogStore.putIfUnchanged(CatalogStore.file(isolated),"library",original,reviewed));stale.items.add(second);
            try{LibraryStore.write(isolated,stale,stale.items);fail("A stale import must not erase a newer field review");}catch(IOException expected){assertTrue(expected.getMessage().contains("newer edits were kept"));}
            assertEquals(reviewed,CatalogStore.get(isolated,"library"));assertEquals(1,LibraryStore.read(isolated).size());
            LibraryStore.Snapshot fresh=LibraryStore.snapshot(isolated);fresh.items.add(second);LibraryStore.write(isolated,fresh,fresh.items);
            List<androidx.media3.common.MediaItem> saved=LibraryStore.read(isolated);assertEquals(2,saved.size());JSONObject preparation=new JSONObject(saved.get(0).mediaMetadata.extras.getString("amp-preparation"));assertEquals(4,preparation.getInt("cue_in"));assertEquals("Clean",preparation.getString("content_advisory"));assertEquals(first.localConfiguration,saved.get(0).localConfiguration);
            Context other=new ContextWrapper(target){@Override public File getFilesDir(){return new File(sandbox,"other-library");}};
            try{LibraryStore.write(other,LibraryStore.snapshot(isolated),Collections.emptyList());fail("A snapshot cannot be applied to another Library");}catch(IOException expected){assertTrue(expected.getMessage().contains("another Library"));}assertFalse(CatalogStore.file(other).exists());
        }finally{try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(sandbox.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(path->path.toFile().delete());}}
    }
    @Test public void localLibrarySnapshotKeepsAChangedLegacyIndex()throws Exception{
        Context target=InstrumentationRegistry.getInstrumentation().getTargetContext();File sandbox=new File(target.getCacheDir(),"legacy-review-owner-"+UUID.randomUUID());assertTrue(sandbox.mkdir());
        Context isolated=new ContextWrapper(target){@Override public File getFilesDir(){return sandbox;}};
        try{
            File legacy=new File(sandbox,"library.json");String original="[{\"uri\":\"content://fixture/first\",\"id\":\"first\",\"title\":\"Original\"}]";
            java.nio.file.Files.write(legacy.toPath(),original.getBytes(java.nio.charset.StandardCharsets.UTF_8));LibraryStore.Snapshot snapshot=LibraryStore.snapshot(isolated);String newer=original.replace("Original","Newer title");java.nio.file.Files.write(legacy.toPath(),newer.getBytes(java.nio.charset.StandardCharsets.UTF_8));
            try{LibraryStore.write(isolated,snapshot,snapshot.items);fail("Legacy edits must not disappear during conversion");}catch(IOException expected){assertTrue(expected.getMessage().contains("newer edits were kept"));}
            assertNull(CatalogStore.get(isolated,"library"));assertEquals(newer,new String(java.nio.file.Files.readAllBytes(legacy.toPath()),java.nio.charset.StandardCharsets.UTF_8));
        }finally{try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(sandbox.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(path->path.toFile().delete());}}
    }
    @Test public void offlinePruneKeepsAnEditPublishedWhileTheAudioRetirementIsWaiting()throws Exception{
        Context target=InstrumentationRegistry.getInstrumentation().getTargetContext();File sandbox=new File(target.getCacheDir(),"prune-edit-race-"+UUID.randomUUID());assertTrue(sandbox.mkdir());
        Context isolated=new ContextWrapper(target){@Override public File getFilesDir(){return sandbox;}@Override public Context getApplicationContext(){return this;}};
        String binding="race-"+UUID.randomUUID(),id="normal-race",key=PlaylistSync.hash(binding+"\n"+id),removeKey=PlaylistSyncModel.trackKey("remove.mp3"),keepKey=PlaylistSyncModel.trackKey("keep.mp3");
        File folder=new File(sandbox,"radio-offline/library-"+key+"-"+UUID.randomUUID());assertTrue(folder.mkdirs());File catalog=new File(folder,"ampdj/catalog.ampdb"),removed=new File(folder,"track-"+removeKey.substring(5)+".mp3"),kept=new File(folder,"track-"+keepKey.substring(5)+".mp3");
        java.util.concurrent.CountDownLatch entered=new java.util.concurrent.CountDownLatch(1),release=new java.util.concurrent.CountDownLatch(1);
        java.lang.reflect.Field field=LibraryOffline.class.getDeclaredField("WORK");field.setAccessible(true);java.util.concurrent.ExecutorService work=(java.util.concurrent.ExecutorService)field.get(null);
        try{
            work.submit(()->{}).get(10,java.util.concurrent.TimeUnit.SECONDS);
            java.nio.file.Files.write(removed.toPath(),new byte[]{1});java.nio.file.Files.write(kept.toPath(),new byte[]{2});
            JSONArray items=new JSONArray();for(String path:new String[]{"remove.mp3","keep.mp3"}){String track=PlaylistSyncModel.trackKey(path);items.put(new JSONObject().put("track_key",track).put("file","track-"+track.substring(5)+".mp3").put("bytes",1).put("analysis_available",true).put("preparation",new JSONObject().put("cue_in",2)));}
            JSONObject album=new JSONObject().put("source",new JSONObject().put("server_id","server-race").put("library_id","library-race")).put("playlist",new JSONObject().put("id",id).put("tracks",new JSONArray().put("remove.mp3").put("keep.mp3"))).put("items",items);
            CatalogStore.put(catalog,"offline-playlist",album.toString());File index=new File(sandbox,"library-offline-index/"+key+".json");assertTrue(index.getParentFile().mkdirs());java.nio.file.Files.write(index.toPath(),new JSONObject().put("folder",folder.getName()).put("count",2).put("bytes",2).toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
            JSONObject envelope=new JSONObject().put("kind","normal").put("revision","revision-2").put("document",new JSONObject().put("tracks",new JSONArray().put(new JSONObject().put("track_key",keepKey))));
            envelope.getJSONObject("document").getJSONArray("tracks")
                    .put(new JSONObject().put("track_key", PlaylistSyncModel.trackKey("added.mp3")));
            JSONObject state=new JSONObject().put("server_id","server-race").put("library_id","library-race").put("documents",new JSONObject().put(id,new JSONObject().put("baseline",envelope)));
            new android.os.Handler(android.os.Looper.getMainLooper()).post(()->{entered.countDown();try{release.await(10,java.util.concurrent.TimeUnit.SECONDS);}catch(InterruptedException error){Thread.currentThread().interrupt();}});
            assertTrue(entered.await(5,java.util.concurrent.TimeUnit.SECONDS));LibraryOffline.synchronize(isolated,binding,state);
            String planned=null;long deadline=System.nanoTime()+java.util.concurrent.TimeUnit.SECONDS.toNanos(5);
            while(System.nanoTime()<deadline){String value=CatalogStore.get(catalog,"offline-playlist");if(new JSONObject(value).optJSONArray("pending_removals")!=null){planned=value;break;}Thread.sleep(10);}
            assertNotNull("Cleanup must publish its durable plan before retiring audio",planned);assertTrue(removed.isFile());
            JSONObject edited=new JSONObject(planned);edited.getJSONArray("items").getJSONObject(0).getJSONObject("preparation").put("content_advisory","Clean").put("cue_in",6);
            String reviewed=edited.toString();assertTrue(CatalogStore.putIfUnchanged(catalog,"offline-playlist",planned,reviewed));release.countDown();work.submit(()->{}).get(10,java.util.concurrent.TimeUnit.SECONDS);
            assertFalse("Only the confirmed excluded downloaded copy is retired",removed.exists());assertTrue(kept.isFile());assertEquals("Finishing cleanup must not erase the later field review",reviewed,CatalogStore.get(catalog,"offline-playlist"));
            LibraryOffline.synchronize(isolated,binding,state);work.submit(()->{}).get(10,java.util.concurrent.TimeUnit.SECONDS);
            JSONObject finished=RadioOffline.album(folder),preparation=finished.getJSONArray("items").getJSONObject(0).getJSONObject("preparation");assertEquals("Clean",preparation.getString("content_advisory"));assertEquals(6,preparation.getInt("cue_in"));assertEquals(0,finished.getJSONArray("pending_removals").length());assertEquals(1,new JSONObject(new String(java.nio.file.Files.readAllBytes(index.toPath()),java.nio.charset.StandardCharsets.UTF_8)).getInt("count"));
            JSONObject summary = new JSONObject(new String(java.nio.file.Files.readAllBytes(index.toPath()),
                    java.nio.charset.StandardCharsets.UTF_8));
            assertEquals(removeKey, summary.getJSONArray("removed_keys").getString(0));
            assertEquals("Cleanup must leave additions visible until they download", 1,
                    LibraryOffline.newOnServer(new JSONObject().put("_sync_envelope", envelope), summary));
        }finally{release.countDown();work.submit(()->{}).get(10,java.util.concurrent.TimeUnit.SECONDS);try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(sandbox.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(path->path.toFile().delete());}}
    }
    @Test public void concurrentCatalogEditsHaveOneWinnerAndNeverOverwriteAFreshRecord()throws Exception{
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();File folder=new File(context.getCacheDir(),"catalog-race-"+UUID.randomUUID());assertTrue(folder.mkdir());File db=new File(folder,"ampdj/catalog.ampdb");
        java.util.concurrent.ExecutorService workers=java.util.concurrent.Executors.newFixedThreadPool(2);java.util.concurrent.CountDownLatch ready=new java.util.concurrent.CountDownLatch(2),start=new java.util.concurrent.CountDownLatch(1);
        try{
            String original="{\"cue_in\":4,\"content_advisory\":\"Unknown\"}";assertTrue(CatalogStore.putIfUnchanged(db,"track",null,original));assertFalse(CatalogStore.putIfUnchanged(db,"track",null,"overwrite"));
            java.util.List<java.util.concurrent.Future<Boolean>> results=new ArrayList<>();
            for(String label:new String[]{"Clean","Explicit"})results.add(workers.submit(()->{ready.countDown();assertTrue(start.await(5,java.util.concurrent.TimeUnit.SECONDS));return CatalogStore.putIfUnchanged(db,"track",original,new JSONObject(original).put("content_advisory",label).toString());}));
            assertTrue(ready.await(5,java.util.concurrent.TimeUnit.SECONDS));start.countDown();int winners=0;for(java.util.concurrent.Future<Boolean> result:results)if(result.get(10,java.util.concurrent.TimeUnit.SECONDS))winners++;assertEquals(1,winners);
            String current=CatalogStore.get(db,"track");assertEquals(4,new JSONObject(current).getInt("cue_in"));assertFalse("A stale cue edit cannot erase the winning content review",CatalogStore.putIfUnchanged(db,"track",original,"{\"cue_in\":9}"));assertEquals(current,CatalogStore.get(db,"track"));assertNull(CatalogStore.get(db,"unrelated"));
        }finally{start.countDown();workers.shutdownNow();assertTrue(workers.awaitTermination(10,java.util.concurrent.TimeUnit.SECONDS));try(java.util.stream.Stream<java.nio.file.Path> paths=java.nio.file.Files.walk(folder.toPath())){paths.sorted(java.util.Comparator.reverseOrder()).forEach(p->p.toFile().delete());}}
    }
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
            String amended=document.substring(0,document.length()-1)+",\"review_revision\":2}";
            assertTrue(CatalogStore.putIfUnchanged(db,"offline-playlist",document,amended));assertFalse(CatalogStore.putIfUnchanged(db,"offline-playlist",document,"stale"));assertEquals(amended,CatalogStore.get(db,"offline-playlist"));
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
