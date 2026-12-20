package cloud.gitwide.ampverse;

import android.content.*;
import android.view.*;
import android.widget.*;
import androidx.media3.common.*;
import androidx.test.core.app.*;
import androidx.test.platform.app.InstrumentationRegistry;
import org.junit.Test;
import org.json.*;
import java.io.*;
import java.net.*;
import java.nio.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import static org.junit.Assert.*;

/** Generated WAVs and a local authority exercise actual Library downloads; no external media/device install. */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
public class LibrarySyncCardsDeviceTest {
    private static final class Fixture implements AutoCloseable {
        final ServerSocket server=new ServerSocket(0,16,CastTestAddress.privateAddress());
        final ExecutorService clients=Executors.newCachedThreadPool();final Thread accept;
        final String identity="library-cards-"+UUID.randomUUID(),library="library-"+UUID.randomUUID();
        final List<String> requests=Collections.synchronizedList(new ArrayList<>());
        final Map<String,JSONObject> published=new ConcurrentHashMap<>();
        final CountDownLatch eventsClosed=new CountDownLatch(1);
        final CountDownLatch pairStarted=new CountDownLatch(1), releasePair=new CountDownLatch(1);
        final AtomicBoolean holdPair=new AtomicBoolean();
        final List<String> pairedNames=new CopyOnWriteArrayList<>();
        final List<BlockingQueue<JSONObject>> subscribers=new CopyOnWriteArrayList<>();final AtomicLong revision=new AtomicLong(1);
        final AtomicReference<Throwable> failure=new AtomicReference<>();
        final AtomicBoolean conflictNextEdit=new AtomicBoolean();
        volatile JSONObject newerOffice;
        volatile boolean showForeignPlaylist;
        final byte[] wave;volatile boolean slowSecond,failSecond,onlyCues;volatile int failAfter=-1;final AtomicInteger audioReads=new AtomicInteger();volatile CountDownLatch blocked=new CountDownLatch(1),release=new CountDownLatch(1);
        Fixture()throws Exception{this(1);}
        Fixture(int seconds)throws Exception{
            ByteBuffer bytes=ByteBuffer.allocate(44+44100*2*seconds).order(ByteOrder.LITTLE_ENDIAN);bytes.put("RIFF".getBytes(StandardCharsets.US_ASCII)).putInt(36+44100*2*seconds).put("WAVEfmt ".getBytes(StandardCharsets.US_ASCII)).putInt(16).putShort((short)1).putShort((short)1).putInt(44100).putInt(88200).putShort((short)2).putShort((short)16).put("data".getBytes(StandardCharsets.US_ASCII)).putInt(88200*seconds);wave=bytes.array();
            accept=new Thread(()->{while(!server.isClosed())try{Socket socket=server.accept();clients.execute(()->serve(socket));}catch(Exception error){if(!server.isClosed())failure.compareAndSet(null,error);}},"library-download-fixture");accept.start();
        }
        String base(){return "http://"+server.getInetAddress().getHostAddress()+":"+server.getLocalPort();}
        final Map<String,byte[]> audioVariants=new HashMap<>();
        synchronized byte[] audio(String path){
            // Distinct fixture songs must contain distinct PCM now that repeat
            // detection compares audio rather than just their different paths.
            return audioVariants.computeIfAbsent(path,key->{byte[] data=wave.clone();double frequency=220+110*audioVariants.size();ByteBuffer pcm=ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN);for(int n=44;n+1<data.length;n+=2)pcm.putShort(n,(short)(500*Math.sin(2*Math.PI*frequency*((n-44)/2)/44100.)));return data;});
        }
        JSONObject ref(String path)throws Exception{return new JSONObject().put("track_key",PlaylistSyncModel.trackKey(path)).put("relative_path",path).put("library_id",library);}
        JSONObject envelope(String id,boolean smart,String name)throws Exception{return new JSONObject().put("document_id",id).put("kind",smart?"smart":"normal").put("document_version",smart?2:1).put("revision","revision-1").put("document",smart?new JSONObject().put("name",name).put("id",id).put("style","steady"):new JSONObject().put("name",name).put("version",1).put("tracks",new JSONArray().put(ref("a.wav")).put(ref("b.wav")).put(ref("a.wav"))));}
        JSONObject status()throws Exception{return new JSONObject().put("server_id",identity).put("library_id",library).put("station_id","fixture-station").put("station_name","Office computer").put("password_required",true).put("running",false).put("capabilities",new JSONObject().put("player_queue",1).put("player_track_refs","library_path_v1").put("private_audio","library_path_v1").put("playlist_snapshot","library_path_v1").put("playlist_contents",1));}
        JSONArray documents()throws Exception{
            JSONObject office=newerOffice;
            JSONArray docs=new JSONArray().put(envelope("smart_rb",true,"R&B"))
                .put(office==null?envelope("normal_office",false,"Office mix"):office)
                .put(envelope("smart_edm",true,"edm"));
            if(showForeignPlaylist)docs.put(envelope("smart_guest",true,"Guest set")
                .put("owner_device","guest-device").put("owner_name","Guest phone"));
            for(JSONObject entry:published.values())docs.put(entry);
            return docs;
        }
        void serve(Socket socket){try(socket){socket.setSoTimeout(4000);BufferedReader input=new BufferedReader(new InputStreamReader(socket.getInputStream(),StandardCharsets.US_ASCII));String first=input.readLine();if(first==null)return;String line;Map<String,String> headers=new HashMap<>();while((line=input.readLine())!=null&&!line.isEmpty()){int split=line.indexOf(':');if(split>0)headers.put(line.substring(0,split).toLowerCase(Locale.ROOT),line.substring(split+1).trim());}requests.add(first);String path=first.split(" ")[1];JSONObject body=null;byte[] audio=null;int code=200;
            if(path.equals("/api/library/events")){
                assertEquals(identity,headers.get("x-amp-server"));assertEquals(library,headers.get("x-amp-library"));assertNull("Reads never send the password",headers.get("x-amp-password"));
                JSONObject event=new JSONObject().put("version",1).put("server_id",identity).put("library_id",library).put("watch_state","ready").put("epoch","fixture").put("revision",1).put("changes",new JSONObject().put("playlists",0).put("catalog",0).put("preparation",0).put("analysis",0).put("library",0));
                OutputStream out=socket.getOutputStream();out.write(("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\nevent: ready\ndata: "+event+"\n\n").getBytes(StandardCharsets.UTF_8));BlockingQueue<JSONObject> queue=new LinkedBlockingQueue<>();subscribers.add(queue);try{out.flush();while(true){JSONObject update=queue.take();if(!update.has("version"))break;out.write(("event: changed\ndata: "+update+"\n\n").getBytes(StandardCharsets.UTF_8));out.flush();}}finally{subscribers.remove(queue);}return;
            }
            else if(path.equals("/api/status"))body=status();
            else if(path.equals("/api/sync/v1/playlists"))body=new JSONObject().put("protocol",1).put("server_id",identity).put("library_id",library).put("smart_document_version",2).put("max_smart_document_version",5).put("smart_revision","smart-r1").put("documents",documents());
            else if(path.equals("/api/devices/pair")){
                // The phone pairs itself with a signed request; the fixture accepts it.
                assertTrue(first.startsWith("POST "));assertNotNull("Pairing is signed",headers.get("x-amp-device-signature"));
                int length=Integer.parseInt(headers.getOrDefault("content-length","0"));if(length<1||length>65536)throw new AssertionError("Invalid fixture pairing size");
                StringBuilder encoded=new StringBuilder();
                for(int n=0;n<length;n++){int ch=input.read();if(ch<0)throw new EOFException();encoded.append((char)ch);}
                pairedNames.add(new JSONObject(encoded.toString()).getString("name"));
                if(holdPair.getAndSet(false)){
                    pairStarted.countDown();
                    assertTrue(releasePair.await(6,TimeUnit.SECONDS));
                }
                body=new JSONObject().put("status","paired").put("devices",new JSONArray());
            }
            else if(path.equals("/api/sync/v1/playlist-operations")){
                assertTrue(first.startsWith("POST "));assertEquals(identity,headers.get("x-amp-server"));assertEquals(library,headers.get("x-amp-library"));
                int length=Integer.parseInt(headers.getOrDefault("content-length","0"));if(length<1||length>65536)throw new AssertionError("Invalid fixture operation size");StringBuilder encoded=new StringBuilder();for(int n=0;n<length;n++){int ch=input.read();if(ch<0)throw new EOFException();encoded.append((char)ch);}
                JSONObject operation=new JSONObject(encoded.toString());
                if("normal_office".equals(operation.optString("document_id"))&&conflictNextEdit.getAndSet(false)){
                    newerOffice=envelope("normal_office",false,"Computer edit").put("revision","fixture-revision-2");
                    code=409;
                    body=new JSONObject().put("status","fixture_conflict");
                    changed();
                }else{
                    JSONObject canonical=new JSONObject().put("document_id",operation.getString("document_id")).put("kind",operation.getString("kind")).put("document_version",operation.getInt("document_version")).put("revision",new JSONObject().put("library_id",library).put("revision",revision.incrementAndGet())).put("document",operation.getJSONObject("document"));
                    published.put(canonical.getString("document_id"),canonical);
                    body=new JSONObject().put("protocol",1).put("server_id",identity).put("library_id",library).put("status","applied").put("operation_id",operation.getString("operation_id")).put("canonical",canonical);
                }
            }
            else if(path.startsWith("/api/studio/tracks?"))body=new JSONObject().put("total",2).put("offset",0).put("tracks",new JSONArray().put(new JSONObject().put("path","a.wav").put("title","Generated A")).put(new JSONObject().put("path","b.wav").put("title","Generated B")));
            else if(path.startsWith("/api/player/playlist/contents?")){
                assertNull("Membership browsing never sends a control password",headers.get("x-amp-password"));
                String id=android.net.Uri.parse(base()+path).getQueryParameter("playlist_id");boolean smart=id.startsWith("smart_");JSONArray rows=new JSONArray();
                for(String name:new String[]{"a","b"})rows.put(new JSONObject().put("reference",ref(name+".wav")).put("title","Generated "+name.toUpperCase(Locale.ROOT)).put("artist","Fixture artist").put("duration",1).put("included",true));
                body=new JSONObject().put("contents_version",1).put("selection_mode","playlist_contents").put("server_id",identity).put("library_id",library).put("playlist_id",id).put("kind",smart?"smart":"normal").put("unavailable",0).put("tracks",rows);
            }
            else if(path.startsWith("/api/player/playlist?")){String id=android.net.Uri.parse(base()+path).getQueryParameter("playlist_id");JSONArray ordered=new JSONArray().put(new JSONObject().put("path","a.wav").put("title","Generated A")).put(new JSONObject().put("path","b.wav").put("title","Generated B"));if(id.equals("normal_wifi")){
                    ordered = new JSONArray();
                    JSONArray refs = published.get(id).getJSONObject("document").getJSONArray("tracks");
                    for (int i = 0; i < refs.length(); i++) {
                        String name = refs.getJSONObject(i).getString("relative_path");
                        ordered.put(new JSONObject().put("path", name).put("title", name));
                    }
                }else if(id.equals("smart_dislike")){ordered=new JSONArray();for(String name:new String[]{"live","reject","far","fit"})ordered.put(new JSONObject().put("path","unseen-"+name+".wav").put("title",name).put("preparation",new JSONObject().put("bpm",name.equals("far")?90:128).put("harmonic_key",name.equals("far")?"1B":"8A").put("energy",name.equals("far")?.1:.7)));}else if(id.equals("normal_offline_selection")){for(int n=2;n<141;n++)ordered.put(new JSONObject().put("path","a.wav").put("title","Generated A repeated"));}else if(id.equals("normal_six")){ordered=new JSONArray();for(int n=0;n<6;n++)ordered.put(new JSONObject().put("path","song"+n+".wav").put("title","Generated "+n));}else if(id.startsWith("normal_"))ordered.put(new JSONObject().put("path","a.wav").put("title","Generated A repeated"));body=new JSONObject().put("library_id",library).put("playlist_id",id).put("selection_mode",id.startsWith("smart_")?"eligible_snapshot":"ordered").put("unavailable",0).put("tracks",ordered);}
            else if(path.startsWith("/api/player/metadata?")){
                assertEquals(identity,headers.get("x-amp-server"));assertEquals(library,headers.get("x-amp-library"));assertNull("Reads never send the password",headers.get("x-amp-password"));
                String song=android.net.Uri.parse(base()+path).getQueryParameter("path");
                body=new JSONObject().put("server_id",identity).put("library_id",library).put("path",song).put("track_key",PlaylistSyncModel.trackKey(song))
                    .put("bytes",wave.length).put("sha256",AppUpdate.hex(java.security.MessageDigest.getInstance("SHA-256").digest(audio(song))))
                    .put("preparation_available",failAfter < 0).put("preparation_current",true).put("revision","fixture-analysis")
                    .put("preparation",new JSONObject().put("bpm",128).put("key","8A").put("cues",new JSONArray()));
                if (onlyCues) body.getJSONObject("preparation").put("analysis", JSONObject.NULL);
                // Simulate a replacement that really requires a fresh transfer during the failure test.
                if (failSecond && "b.wav".equals(song)) {
                    body.put("sha256", AppUpdate.hex(java.security.MessageDigest.getInstance("SHA-256").digest(new byte[]{1})));
                }
            }
            else if(path.startsWith("/api/player/audio?")){
                if(first.startsWith("GET ")&&failAfter>=0&&audioReads.getAndIncrement()>=failAfter)return;
                assertEquals(identity,headers.get("x-amp-server"));assertEquals(library,headers.get("x-amp-library"));assertNull("Reads never send the password",headers.get("x-amp-password"));
                String song=android.net.Uri.parse(base()+path).getQueryParameter("path");boolean second="b.wav".equals(song);if(second&&failSecond){code=503;body=new JSONObject().put("error","Fixture song unavailable");}else{audio=audio(song);if(second&&slowSecond){OutputStream out=socket.getOutputStream();out.write(("HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: "+audio.length+"\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));out.flush();blocked.countDown();release.await(12,TimeUnit.SECONDS);try{out.write(audio);out.flush();}catch(IOException cancelled){}return;}}
            }
            // Every phone, an empty one too, shares its song list and reads the device counts.
            else if(first.startsWith("PUT /api/library/devices/catalog ")){body=new JSONObject().put("songs",0);}
            else if(first.startsWith("GET /api/library/devices ")){body=new JSONObject().put("devices",new JSONArray());}
            else{failure.compareAndSet(null,new AssertionError("Unexpected request "+first));code=404;body=new JSONObject();}
            byte[] payload=audio!=null?audio:body.toString().getBytes(StandardCharsets.UTF_8);OutputStream out=socket.getOutputStream();out.write(("HTTP/1.1 "+code+" OK\r\nContent-Type: "+(audio==null?"application/json":"audio/wav")+"\r\nContent-Length: "+payload.length+"\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));if(!first.startsWith("HEAD "))out.write(payload);out.flush();
        }catch(Throwable error){if(!server.isClosed())failure.compareAndSet(null,error);}}
        void changed()throws Exception{long next=revision.incrementAndGet();JSONObject event=new JSONObject().put("version",1).put("server_id",identity).put("library_id",library).put("watch_state","ready").put("epoch","fixture").put("revision",next).put("changes",new JSONObject().put("playlists",next-1).put("catalog",0).put("preparation",0).put("analysis",0).put("library",0));for(BlockingQueue<JSONObject> queue:subscribers)queue.add(event);}
        void slow(){failSecond=false;slowSecond=true;blocked=new CountDownLatch(1);release=new CountDownLatch(1);}
        void normal(){slowSecond=false;failSecond=false;release.countDown();}
        public void close()throws Exception{for(BlockingQueue<JSONObject> queue:subscribers)queue.add(new JSONObject());eventsClosed.countDown();release.countDown();releasePair.countDown();server.close();accept.join(3000);clients.shutdownNow();clients.awaitTermination(3,TimeUnit.SECONDS);}
    }
    private interface Check {boolean ready()throws Exception;}
    private static void await(Check check)throws Exception{long end=System.nanoTime()+TimeUnit.SECONDS.toNanos(15);while(System.nanoTime()<end){InstrumentationRegistry.getInstrumentation().waitForIdleSync();if(check.ready())return;Thread.sleep(25);}fail("Library operation did not finish");}
    private static String viewText(View view){StringBuilder text=new StringBuilder();if(view instanceof TextView)text.append(((TextView)view).getText()).append(" | ");if(view instanceof ViewGroup){ViewGroup group=(ViewGroup)view;for(int n=0;n<group.getChildCount();n++)text.append(viewText(group.getChildAt(n)));}return text.toString();}
    private static View described(View view,String text){if(text.contentEquals(view.getContentDescription()==null?"":view.getContentDescription()))return view;if(view instanceof ViewGroup){ViewGroup group=(ViewGroup)view;for(int n=0;n<group.getChildCount();n++){View found=described(group.getChildAt(n),text);if(found!=null)return found;}}return null;}
    private static TextView text(View view,String text){if(view instanceof TextView&&text.contentEquals(((TextView)view).getText()))return (TextView)view;if(view instanceof ViewGroup){ViewGroup group=(ViewGroup)view;for(int n=0;n<group.getChildCount();n++){TextView found=text(group.getChildAt(n),text);if(found!=null)return found;}}return null;}
    private static JSONObject list(Context c,String name)throws Exception{JSONArray lists=PlaylistSync.lists(c);for(int n=0;n<lists.length();n++)if(name.equals(lists.getJSONObject(n).optString("name")))return lists.getJSONObject(n);throw new AssertionError("Missing synced playlist "+name);}
    private static void click(ActivityScenario<MainActivity> screen,String description){screen.onActivity(a->{View found=described(a.getWindow().getDecorView(),description);assertNotNull(description,found);found.performClick();});}
    private static void finish(Context c,JSONObject list)throws Exception{await(()->{LibraryOffline.Job job=LibraryOffline.job(list);return job!=null&&job.done;});}
    @Test public void aGuestsPlaylistCanBePlayedDownloadedOrCopiedButNotEdited() throws Exception {
        Context context=ApplicationProvider.getApplicationContext();
        SharedPreferences selection=context.getSharedPreferences("playlist-sync-selection",0);
        String previous=selection.getString("active","");
        androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        try(Fixture fixture=new Fixture()){
            fixture.showForeignPlaylist=true;
            PlaylistSync.enable(context,fixture.base(),"fixture-secret",fixture.identity,fixture.library);
            JSONObject guest=list(context,"Guest set");
            JSONObject document=guest.getJSONObject("_sync_envelope").getJSONObject("document");
            assertThrows(IOException.class,()->PlaylistSync.saved(context,guest,
                new JSONObject(document.toString()).put("name","Changed by someone else")));
            assertThrows(IOException.class,()->PlaylistSync.deleteFromServer(context,guest));
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(MainActivity.class)){
                screen.onActivity(activity->PlaylistContentsUi.show(activity,new Appearance(activity),guest,new PlaylistContentsUi.Actions(){
                    public void play(JSONObject playlist,boolean dj){fail("Browsing does not start playback");}
                    public void edit(JSONObject playlist){fail("A guest playlist is read-only");}
                    public void manage(JSONObject playlist){}
                }));
                assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(
                    androidx.test.uiautomator.By.textStartsWith("Generated A\n")),5000));
                assertTrue(device.hasObject(androidx.test.uiautomator.By.text("Play")));
                assertTrue(device.hasObject(androidx.test.uiautomator.By.text("Choose offline songs")));
                assertFalse(device.hasObject(androidx.test.uiautomator.By.text("Edit")));
                assertFalse(device.hasObject(androidx.test.uiautomator.By.desc("Include Generated A in this playlist")));
                device.findObject(androidx.test.uiautomator.By.text("Copy to my playlists")).click();
                await(()->fixture.published.values().stream().anyMatch(copy->
                    "Guest set (copied from Guest phone)".equals(copy.optJSONObject("document").optString("name"))));
            }
            assertEquals(document.toString(),PlaylistSync.current(context,guest).getJSONObject("_sync_envelope").getJSONObject("document").toString());
        }finally{
            PlaylistSync.pause(context);
            selection.edit().putString("active",previous).commit();
        }
    }
    @Test public void anInFlightPairingDoesNotHideALaterPhoneName() throws Exception {
        Context context=ApplicationProvider.getApplicationContext();
        SharedPreferences settings=context.getSharedPreferences("device-identity",0);
        String previous=settings.getString("name",null);
        ExecutorService pairing=Executors.newSingleThreadExecutor();
        try(Fixture fixture=new Fixture()){
            DeviceKey.rename(context,"Before rename");
            fixture.holdPair.set(true);
            Future<Boolean> first=pairing.submit(()->DeviceKey.ensurePaired(context,fixture.base(),fixture.identity));
            assertTrue("The first connection must be in progress",fixture.pairStarted.await(5,TimeUnit.SECONDS));
            DeviceKey.rename(context,"After rename");
            fixture.releasePair.countDown();
            assertTrue(first.get(5,TimeUnit.SECONDS));
            assertTrue(DeviceKey.ensurePaired(context,fixture.base(),fixture.identity));
            assertEquals(Arrays.asList("Before rename","After rename"),fixture.pairedNames);
        }finally{
            pairing.shutdownNow();
            SharedPreferences.Editor restore=settings.edit();
            if(previous==null)restore.remove("name");else restore.putString("name",previous);
            assertTrue(restore.commit());
        }
    }
    @Test public void sharedPlaylistLinkOpensInLibraryForConfirmation() {
        Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
        String link = "ampverse://playlist/" + UUID.randomUUID();
        Intent intent = new Intent(Intent.ACTION_VIEW, android.net.Uri.parse(link))
            .addCategory(Intent.CATEGORY_BROWSABLE).setPackage(context.getPackageName());
        ComponentName target = intent.resolveActivity(context.getPackageManager());
        assertNotNull(target);
        assertEquals(MainActivity.class.getName(), target.getClassName());
        androidx.test.uiautomator.UiDevice device =
            androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        try (ActivityScenario<MainActivity> screen = ActivityScenario.launch(intent)) {
            assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(
                androidx.test.uiautomator.By.text("Open playlist link")), 5000));
            assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(
                androidx.test.uiautomator.By.text(link)), 5000));
            device.pressBack();
        }
    }
    @Test public void aServerConflictShowsBothVersionsAndKeepsTheChosenOne()throws Exception {
        Context context=ApplicationProvider.getApplicationContext();
        SharedPreferences selection=context.getSharedPreferences("playlist-sync-selection",0);
        String previous=selection.getString("active","");
        androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        try(Fixture fixture=new Fixture()){
            PlaylistSync.enable(context,fixture.base(),"fixture-secret",fixture.identity,fixture.library);
            JSONObject original=list(context,"Office mix");
            await(()->PlaylistSync.connectionLabel(context).equals("Connected")&&!fixture.subscribers.isEmpty());
            fixture.conflictNextEdit.set(true);
            JSONObject edit=PlaylistSyncModel.copy(original.getJSONObject("_sync_envelope").getJSONObject("document")).put("name","Phone edit");
            PlaylistSync.saved(context,original,edit);
            await(()->{
                JSONObject entry=PlaylistSync.stateFor(context,original).getJSONObject("documents").getJSONObject("normal_office");
                return entry.has("blocked")&&"Computer edit".equals(entry.getJSONObject("current").getJSONObject("document").getString("name"));
            });
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(MainActivity.class)){
                screen.onActivity(activity->PlaylistSyncUi.review(activity,original));
                assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(
                    androidx.test.uiautomator.By.textContains("Your version\nPhone edit")),5000));
                assertTrue(device.hasObject(androidx.test.uiautomator.By.textContains("Computer edit")));
                assertTrue(device.hasObject(androidx.test.uiautomator.By.text(java.util.regex.Pattern.compile("(?i)^Keep both$"))));
                device.findObject(androidx.test.uiautomator.By.text(java.util.regex.Pattern.compile("(?i)^Use theirs$"))).click();
                await(()->"Computer edit".equals(PlaylistSync.current(context,original).getString("name")));
            }
            assertFalse(PlaylistSync.current(context,original).optBoolean("_sync_blocked"));
        }finally{
            PlaylistSync.pause(context);
            selection.edit().putString("active",previous).commit();
        }
    }
    @Test public void newPlaylistRemembersVisibilityOnlyAfterSaving()throws Exception {
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        SharedPreferences settings=context.getSharedPreferences("phone-playlists",0);
        String previous=settings.getString("default_visibility",null);
        assertTrue(settings.edit().remove("default_visibility").commit());
        String privateLabel="Private · hidden from other devices";
        String unlistedLabel="Unlisted · others can see the name";
        String publicLabel="Public · paired devices can open it";
        androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        List<String> saved=new CopyOnWriteArrayList<>();
        try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(MainActivity.class)){
            String[] defaults={unlistedLabel,publicLabel,privateLabel};
            String[] picks={publicLabel,privateLabel};
            for(int n=0;n<defaults.length;n++){
                screen.onActivity(a->PlaylistSyncUi.newPlaylist(a,false,(name,visibility)->saved.add(visibility)));
                assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text(defaults[n])),5000));
                if(n==picks.length){device.pressBack();break;}
                device.findObject(new androidx.test.uiautomator.UiSelector().className("android.widget.EditText")).setText("Fixture playlist");
                device.findObject(new androidx.test.uiautomator.UiSelector().className("android.widget.Spinner")).click();
                androidx.test.uiautomator.UiObject2 choice=device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text(picks[n])),5000);
                assertNotNull(choice);
                choice.click();
                androidx.test.uiautomator.UiObject2 create=device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text(java.util.regex.Pattern.compile("(?i)^create$"))),5000);
                assertNotNull(create);
                create.click();
                int count=n+1;
                await(()->saved.size()==count);
            }
            assertEquals(Arrays.asList("public","private"),saved);
        }finally{
            SharedPreferences.Editor restore=settings.edit();
            if(previous==null)restore.remove("default_visibility");else restore.putString("default_visibility",previous);
            assertTrue(restore.commit());
        }
    }

    @Test public void serverSmartEditorExposesGenresAndFiltersWithoutChangingSavedSourcesOnCancel()throws Exception{
        Context c=ApplicationProvider.getApplicationContext();
        JSONObject document=new JSONObject().put("id","editor-fixture").put("name","EDM editor fixture").put("style","hype").put("target_energy",8).put("folders",new JSONArray().put("Dance")).put("restrict_folders",true).put("excluded",new JSONArray().put("server-exception"));
        JSONObject list=new JSONObject().put("_sync_envelope",new JSONObject().put("kind","smart").put("document",document));
        String before=list.toString();
        androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP Library"))){
            screen.onActivity(a->PlaylistSyncUi.edit(a,list,()->fail("Editing must not play")));
            androidx.test.uiautomator.UiObject2 options=device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Genres & filters")),5000);
            assertNotNull("Server Smart Playlists need editable rules on mobile",options);options.click();
            assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Choose genres")),3000));
            assertNotNull(device.findObject(androidx.test.uiautomator.By.text("+ Add filter")));
            assertNull("Never offer phone-only song IDs in server rules",device.findObject(androidx.test.uiautomator.By.textStartsWith("Exclude songs (")));
            device.findObject(androidx.test.uiautomator.By.res("android:id/button2")).click();
            assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Edit server playlist")),3000));
            device.findObject(androidx.test.uiautomator.By.res("android:id/button2")).click();
            assertEquals("Cancelling both editors must preserve the saved playlist",before,list.toString());
        }
    }
    @Test public void openingPlaylistIsSilentAndOfflineCheckboxEditsSurviveReopen()throws Exception{
        Context c=ApplicationProvider.getApplicationContext();SharedPreferences selection=c.getSharedPreferences("playlist-sync-selection",0);String previous=selection.getString("active","");JSONObject downloaded=null;
        androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        try(Fixture fixture=new Fixture()){
            PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);downloaded=list(c,"edm");LibraryOffline.start(c,downloaded);finish(c,downloaded);assertTrue(LibraryOffline.job(downloaded).error,LibraryOffline.job(downloaded).error.isEmpty());
            final JSONObject target=downloaded;AtomicInteger plays=new AtomicInteger();
            JSONObject alias=new JSONObject(target.toString()).put("id","qa-local-projection");assertEquals(target.getJSONObject("_sync_envelope").getString("document_id"),PlaylistSync.current(c,alias).getJSONObject("_sync_envelope").getString("document_id"));
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP Library"))){
                screen.onActivity(a->{PhoneLibraryPanel panel=new PhoneLibraryPanel(a,new Appearance(a),new PhoneLibraryPanel.Host(){public void play(List<MediaItem> items){plays.incrementAndGet();}public void dj(List<MediaItem> items,JSONObject rules){plays.incrementAndGet();}});a.setContentView(panel);});
                click(screen,"Open playlist edm");
                assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.desc("Include Generated A in this playlist")),5000));
                await(()->fixture.requests.stream().anyMatch(x->x.contains("/api/player/playlist/contents?")));assertEquals("Opening must not play in either engine",0,plays.get());
                CardScreenshots.capture("library-playlist-smart-contents.png");PlaylistSync.pause(c);fixture.server.close();
                device.findObject(new androidx.test.uiautomator.UiSelector().description("Include Generated A in this playlist")).click();
                await(()->LibraryOffline.items(c,target).size()==1);assertEquals(0,plays.get());assertTrue(device.hasObject(androidx.test.uiautomator.By.textContains("Generated A")));assertFalse(device.findObject(new androidx.test.uiautomator.UiSelector().description("Include Generated A in this playlist")).isChecked());
                device.findObject(androidx.test.uiautomator.By.text("Close")).click();click(screen,"Open playlist edm");
                assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.desc("Include Generated A in this playlist")),5000));assertFalse("Unchecked songs remain visible after reopening offline",device.findObject(new androidx.test.uiautomator.UiSelector().description("Include Generated A in this playlist")).isChecked());
                device.findObject(new androidx.test.uiautomator.UiSelector().description("Include Generated A in this playlist")).click();await(()->LibraryOffline.items(c,target).size()==2);assertEquals(0,plays.get());
                CardScreenshots.capture("library-playlist-offline-checkboxes.png");
                device.findObject(androidx.test.uiautomator.By.text("Close")).click();
                AtomicReference<MainActivity> portraitOwner=new AtomicReference<>();screen.onActivity(portraitOwner::set);
                try{
                    device.setOrientationLeft();await(()->device.getDisplayWidth()>device.getDisplayHeight());
                    await(()->{AtomicBoolean recreated=new AtomicBoolean();screen.onActivity(a->recreated.set(a!=portraitOwner.get()));return recreated.get();});
                    screen.onActivity(a->{try{PlaylistContentsUi.show(a,new Appearance(a),PlaylistSync.current(c,target),new PlaylistContentsUi.Actions(){public void play(JSONObject list,boolean dj){fail("Opening in landscape must not play");}public void edit(JSONObject list){}public void manage(JSONObject list){}});}catch(Exception error){throw new AssertionError(error);}});
                    new androidx.test.uiautomator.UiScrollable(new androidx.test.uiautomator.UiSelector().className("android.widget.ListView")).scrollIntoView(new androidx.test.uiautomator.UiSelector().description("Include Generated A in this playlist"));
                    assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.desc("Include Generated A in this playlist")),5000));CardScreenshots.capture("library-playlist-contents-landscape.png");device.findObject(androidx.test.uiautomator.By.text("Close")).click();
                }finally{device.setOrientationNatural();device.unfreezeRotation();}
            }
            assertTrue("Browsing and checkboxes never start server audio",fixture.requests.stream().noneMatch(x->x.startsWith("POST /api/player/play")||x.startsWith("POST /api/start")));
        }finally{PlaylistSync.pause(c);if(downloaded!=null)LibraryOffline.remove(c,downloaded);selection.edit().putString("active",previous).commit();}
    }
    @Test public void openSongMenuRejectsAnEntryThatMovedDuringAnotherEdit()throws Exception {
        Context c=ApplicationProvider.getApplicationContext();SharedPreferences selection=c.getSharedPreferences("playlist-sync-selection",0);String previous=selection.getString("active","");
        androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        try(Fixture fixture=new Fixture()){
            PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);JSONObject original=list(c,"Office mix");PlaylistSync.pause(c);
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP Library"))){
                screen.onActivity(a->PlaylistContentsUi.show(a,new Appearance(a),original,new PlaylistContentsUi.Actions(){public void play(JSONObject list,boolean dj){fail("Browsing must not play");}public void edit(JSONObject list){}public void manage(JSONObject list){}}));
                androidx.test.uiautomator.UiObject2 b=device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.textStartsWith("Generated B\n")),5000);assertNotNull(b);device.findObject(new androidx.test.uiautomator.UiSelector().textStartsWith("Generated B\n")).click();
                assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Remove from playlist")),3000));
                JSONObject before=original.getJSONObject("_sync_envelope").getJSONObject("document"),changed=new JSONObject(before.toString());JSONArray refs=new JSONArray().put(fixture.ref("new-first.wav"));for(int index=0;index<before.getJSONArray("tracks").length();index++)refs.put(before.getJSONArray("tracks").get(index));changed.put("tracks",refs);PlaylistSync.saved(c,original,changed);
                InstrumentationRegistry.getInstrumentation().waitForIdleSync();device.findObject(androidx.test.uiautomator.By.text("Remove from playlist")).click();
                JSONObject retained=PlaylistSync.current(c,original).getJSONObject("_sync_envelope").getJSONObject("document");assertEquals(changed.toString(),retained.toString());assertEquals(4,retained.getJSONArray("tracks").length());
                // ActivityScenario closes the dialog with its owner; do not race a transient UI refresh for cleanup.
            }
        }finally{PlaylistSync.pause(c);selection.edit().putString("active",previous).commit();}
    }
    @Test public void localEditorRefreshesVisibleSongsAndExplicitPlayUsesItsSavedDocument()throws Exception {
        Context c=ApplicationProvider.getApplicationContext();String oldLibrary=CatalogStore.get(c,"library");SharedPreferences drafts=c.getSharedPreferences("phone-playlists",0);String previous=drafts.getString("lists",null);
        File input=OwnedMixerSettingsDeviceTest.input(c),audio=new File(c.getFilesDir(),"audio");audio.mkdirs();File first=File.createTempFile("qa-contents-a-",".wav",audio),second=File.createTempFile("qa-contents-b-",".wav",audio);java.nio.file.Files.copy(input.toPath(),first.toPath(),java.nio.file.StandardCopyOption.REPLACE_EXISTING);java.nio.file.Files.copy(input.toPath(),second.toPath(),java.nio.file.StandardCopyOption.REPLACE_EXISTING);
        MediaItem a=LibraryStore.item(first,"QA contents first"),b=LibraryStore.item(second,"QA contents second");LibraryStore.write(c,LibraryStore.snapshot(c),Arrays.asList(a,b));
        JSONObject source=new JSONObject().put("id","contents-local-"+UUID.randomUUID()).put("name","Local contents fixture").put("smart",false).put("songs",new JSONArray().put(a.mediaId));PhonePlaylists.save(c,source);AtomicReference<JSONObject> played=new AtomicReference<>();
        androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
        try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP Library"))){
            screen.onActivity(activity->PlaylistContentsUi.show(activity,new Appearance(activity),source,new PlaylistContentsUi.Actions(){
                public void play(JSONObject list,boolean dj){played.set(list);}
                public void edit(JSONObject list){try{PhonePlaylists.save(c,new JSONObject(list.toString()).put("songs",new JSONArray().put(b.mediaId)));}catch(Exception error){throw new AssertionError(error);}}
                public void manage(JSONObject list){}
            }));
            assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.textStartsWith("QA contents first\n")),5000));device.findObject(androidx.test.uiautomator.By.text("Edit")).click();
            assertNotNull("Saved edit must refresh the visible song",device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.textStartsWith("QA contents second\n")),5000));
            device.findObject(androidx.test.uiautomator.By.text("Play")).click();
            await(()->played.get()!=null);
            assertEquals("Explicit Play must use the saved edit",b.mediaId,played.get().getJSONArray("songs").getString(0));
            JSONObject repeated=new JSONObject(source.toString()).put("songs",new JSONArray().put(a.mediaId).put(b.mediaId).put(a.mediaId));PhonePlaylists.save(c,PlaylistContentsEdits.remove(repeated,0));
            try{PlaylistPlaybackSource.bind(c,Arrays.asList(a,b,a),repeated);fail("Removing a repeated occurrence during preparation must require reopening");}catch(java.io.IOException expected){assertTrue(expected.getMessage().contains("order changed"));}
            PhonePlaylists.save(c,PlaylistContentsEdits.move(repeated,0,1));
            try{PlaylistPlaybackSource.bind(c,Arrays.asList(a,b,a),repeated);fail("Reordering during preparation must require reopening");}catch(java.io.IOException expected){assertTrue(expected.getMessage().contains("order changed"));}
            screen.recreate();PhonePlaylists.save(c,source);InstrumentationRegistry.getInstrumentation().waitForIdleSync();
        }finally{CatalogStore.put(c,"library",oldLibrary==null?"[]":oldLibrary);if(previous==null)drafts.edit().remove("lists").commit();else drafts.edit().putString("lists",previous).commit();first.delete();second.delete();input.delete();}
    }
    @Test public void savedMembershipUpdatesPreparedDjChoicesWithoutRestartingPlayback()throws Exception {
        Context c=ApplicationProvider.getApplicationContext();SharedPreferences selection=c.getSharedPreferences("playlist-sync-selection",0);String previous=selection.getString("active","");JSONObject downloaded=null;
        try(Fixture fixture=new Fixture()){
            PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);downloaded=list(c,"edm");LibraryOffline.start(c,downloaded);finish(c,downloaded);assertTrue(LibraryOffline.job(downloaded).error,LibraryOffline.job(downloaded).error.isEmpty());PlaylistSync.pause(c);
            final JSONObject target=downloaded;List<MediaItem> items=LibraryOffline.items(c,target);java.lang.reflect.Method allowed=DjEngine.class.getDeclaredMethod("contentAllowed",MediaItem.class);allowed.setAccessible(true);
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP Library"))){
                await(()->{AtomicBoolean ready=new AtomicBoolean();screen.onActivity(a->ready.set(PlaybackService.dj()!=null));return ready.get();});
                screen.onActivity(a->{assertTrue(PlaybackService.dj().queue(items,target));assertFalse(PlaybackService.dj().auto);});
                String key=PhonePlaylistDislike.serverKey(items.get(0));JSONObject before=target.getJSONObject("_sync_envelope").getJSONObject("document");PlaylistSync.saved(c,target,PlaylistContentsEdits.include(before,key,false));
                await(()->{AtomicBoolean rejected=new AtomicBoolean();screen.onActivity(a->{try{rejected.set(!(Boolean)allowed.invoke(PlaybackService.dj(),items.get(0)));assertFalse(PlaybackService.dj().auto);assertEquals(2,PlaybackService.dj().autoQueue.size());}catch(Exception error){throw new AssertionError(error);}});return rejected.get();});
                JSONObject current=PlaylistSync.current(c,target);PlaylistSync.saved(c,current,PlaylistContentsEdits.include(current.getJSONObject("_sync_envelope").getJSONObject("document"),key,true));
                await(()->{AtomicBoolean restored=new AtomicBoolean();screen.onActivity(a->{try{restored.set((Boolean)allowed.invoke(PlaybackService.dj(),items.get(0)));}catch(Exception error){throw new AssertionError(error);}});return restored.get();});
                screen.onActivity(a->{PlaybackService.dj().queue(Collections.emptyList());});
            }
        }finally{PlaylistSync.pause(c);if(downloaded!=null)LibraryOffline.remove(c,downloaded);selection.edit().putString("active",previous).commit();}
    }
    @Test public void savedExclusionRemovesUpcomingPlayerSongWithoutRestartingCurrentSong()throws Exception {
        Context c=ApplicationProvider.getApplicationContext();SharedPreferences selection=c.getSharedPreferences("playlist-sync-selection",0);String previous=selection.getString("active","");JSONObject downloaded=null;
        try(Fixture fixture=new Fixture()){
            PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);downloaded=list(c,"edm");LibraryOffline.start(c,downloaded);finish(c,downloaded);assertTrue(LibraryOffline.job(downloaded).error,LibraryOffline.job(downloaded).error.isEmpty());PlaylistSync.pause(c);
            final JSONObject target=downloaded;List<MediaItem> items=LibraryOffline.items(c,target);
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP Library"))){
                await(()->{AtomicBoolean ready=new AtomicBoolean();screen.onActivity(a->ready.set(PlaybackService.player()!=null));return ready.get();});
                screen.onActivity(a->{try{Player player=PlaybackService.player();player.pause();player.setMediaItems(PlaylistPlaybackSource.bind(c,items,target));assertEquals(2,player.getMediaItemCount());}catch(Exception error){throw new AssertionError(error);}});
                JSONObject before=target.getJSONObject("_sync_envelope").getJSONObject("document");PlaylistSync.saved(c,target,PlaylistContentsEdits.include(before,PhonePlaylistDislike.serverKey(items.get(1)),false));
                await(()->{AtomicBoolean applied=new AtomicBoolean();screen.onActivity(a->{Player player=PlaybackService.player();applied.set(player.getMediaItemCount()==1);assertEquals(items.get(0).mediaId,player.getCurrentMediaItem().mediaId);assertFalse(player.getPlayWhenReady());});return applied.get();});
                screen.onActivity(a->{try{Player player=PlaybackService.player();player.clearMediaItems();player.setMediaItems(PlaylistPlaybackSource.bind(c,items,target));assertEquals("A prepared copy must be rechecked even after the change event already fired",1,player.getMediaItemCount());assertEquals(items.get(0).mediaId,player.getCurrentMediaItem().mediaId);player.clearMediaItems();}catch(Exception error){throw new AssertionError(error);}});
            }
        }finally{PlaylistSync.pause(c);InstrumentationRegistry.getInstrumentation().runOnMainSync(()->{if(PlaybackService.player()!=null){PlaybackService.player().pause();PlaybackService.player().clearMediaItems();}});if(downloaded!=null)LibraryOffline.remove(c,downloaded);selection.edit().putString("active",previous).commit();}
    }
    @Test public void localPlaylistSavesReachTheSelectedLibraryWithoutAnotherPush() throws Exception {
        Context c = ApplicationProvider.getApplicationContext();
        SharedPreferences prefs = c.getSharedPreferences("phone-playlists", 0);
        String original = prefs.getString("lists", null);
        assertTrue(prefs.edit().putString("lists", "[]").commit());
        try (Fixture fixture = new Fixture()) {
            PlaylistSync.enable(c, fixture.base(), "fixture-secret", fixture.identity, fixture.library);
            await(() -> PlaylistSync.summary(c).contains("Last sync complete"));
            String id = UUID.randomUUID().toString();
            JSONObject local = new JSONObject().put("id", id).put("smart", false)
                    .put("name", "First name").put("songs", new JSONArray());
            PhonePlaylists.save(c, local);
            await(() -> fixture.published.values().stream().anyMatch(row ->
                    "First name".equals(row.optJSONObject("document").optString("name"))));
            String copy = fixture.published.keySet().iterator().next();
            PhonePlaylists.save(c, local.put("name", "Second name"));
            await(() -> "Second name".equals(fixture.published.get(copy).getJSONObject("document").getString("name")));
            assertEquals(1, fixture.published.size());

            PlaylistSync.pause(c);
            PhonePlaylists.save(c, local.put("name", "Edited offline"));
            assertEquals("Second name", fixture.published.get(copy).getJSONObject("document").getString("name"));
            PlaylistSync.resume(c);
            await(() -> "Edited offline".equals(fixture.published.get(copy).getJSONObject("document").getString("name")));
            assertEquals(1, fixture.published.size());
        } finally {
            if (PlaylistSync.hasBinding(c)) PlaylistSync.pause(c);
            prefs.edit().putString("lists", original).commit();
        }
    }
    @Test public void selectedDownloadSkipsAudioAndKeepsTheCompleteServerPlaylist() throws Exception {
        Context c=ApplicationProvider.getApplicationContext();
        SharedPreferences selection=c.getSharedPreferences("playlist-sync-selection",0);
        String previous=selection.getString("active","");
        JSONObject downloaded=null;
        try(Fixture fixture=new Fixture()){
            JSONObject envelope=fixture.envelope("normal_offline_selection",false,"Offline selection fixture");
            JSONArray refs=new JSONArray().put(fixture.ref("a.wav")).put(fixture.ref("b.wav"));
            for(int index=2;index<141;index++)refs.put(fixture.ref("a.wav"));
            envelope.getJSONObject("document").put("tracks",refs);
            fixture.published.put("normal_offline_selection",envelope);
            PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);
            downloaded=list(c,"Offline selection fixture");
            String before=downloaded.getJSONObject("_sync_envelope").getJSONObject("document").toString();
            String skippedKey=PlaylistSyncModel.trackKey("b.wav");
            LibraryOffline.startSelected(c,downloaded,Collections.singleton(skippedKey));
            finish(c,downloaded);
            assertTrue(LibraryOffline.job(downloaded).error,LibraryOffline.job(downloaded).error.isEmpty());
            assertTrue(LibraryOffline.saved(c,downloaded).getBoolean("selected_songs_only"));
            assertEquals(140,LibraryOffline.saved(c,downloaded).getInt("count"));
            assertEquals(140,LibraryOffline.items(c,downloaded).size());
            assertTrue(LibraryOffline.items(c,downloaded).stream().noneMatch(
                    song->skippedKey.equals(PhonePlaylistDislike.serverKey(song))));
            assertTrue(fixture.requests.stream().noneMatch(request->request.startsWith("GET /api/player/audio?")
                    &&"b.wav".equals(android.net.Uri.parse(fixture.base()+request.split(" ")[1]).getQueryParameter("path"))));
            assertEquals(before,PlaylistSync.current(c,downloaded).getJSONObject("_sync_envelope")
                    .getJSONObject("document").toString());
            assertEquals(141,PlaylistSync.downloadPlan(c,downloaded,()->true).snapshot.paths.length());
        }finally{
            if(downloaded!=null){
                LibraryOffline.remove(c,downloaded);
                c.getSharedPreferences("library-offline-selection",0).edit().remove(LibraryOffline.key(downloaded)).commit();
            }
            PlaylistSync.pause(c);
            selection.edit().putString("active",previous).commit();
        }
    }
    @Test public void selectedLibraryReadsWithoutTheManagementPassword() throws Exception {
        Context c = ApplicationProvider.getApplicationContext();
        try (Fixture fixture = new Fixture()) {
            LibraryDiscovery.Host host = LibraryDiscovery.probe(fixture.base());
            assertTrue(host.passwordRequired);
            PlaylistSync.enable(c, host.base, "", host.server, host.library);
            JSONObject edm = list(c, "edm");
            assertEquals("", PlaylistSync.rememberedAccess(c, host.base, host.server, host.library).getString("password"));
            LibraryOffline.start(c, edm);
            finish(c, edm);
            assertEquals("", LibraryOffline.job(edm).error);
            assertEquals(2, LibraryOffline.items(c, edm).size());
            LibraryOffline.remove(c, edm);
        } finally {
            if (PlaylistSync.hasBinding(c)) PlaylistSync.pause(c);
        }
    }
    @Test public void offlineAnalysisChangeIsAHintUntilExplicitRefresh() throws Exception {
        Context c = ApplicationProvider.getApplicationContext();
        SharedPreferences selection = c.getSharedPreferences("playlist-sync-selection", 0);
        String previous = selection.getString("active", "");
        try (Fixture fixture = new Fixture()) {
            PlaylistSync.enable(c, fixture.base(), "fixture-secret", fixture.identity, fixture.library);
            JSONObject edm = list(c, "edm");
            await(() -> PlaylistSync.analysisStamp(edm) != null);
            fixture.onlyCues = true;
            LibraryOffline.start(c, edm);
            finish(c, edm);
            JSONObject saved = LibraryOffline.saved(c, edm);
            assertEquals(0, saved.getInt("analysis_count"));
            assertFalse(OfflineAnalysis.changed(saved, PlaylistSync.analysisStamp(edm)));

            fixture.onlyCues = false;
            JSONObject event = new JSONObject().put("version", 1).put("server_id", fixture.identity)
                    .put("library_id", fixture.library).put("watch_state", "ready").put("epoch", "fixture")
                    .put("revision", fixture.revision.incrementAndGet()).put("changes", new JSONObject()
                            .put("playlists", 0).put("catalog", 0).put("preparation", 0)
                            .put("analysis", 1).put("library", 0));
            for (BlockingQueue<JSONObject> queue : fixture.subscribers) queue.add(event);
            await(() -> OfflineAnalysis.changed(saved, PlaylistSync.analysisStamp(edm)));
            assertEquals(0, LibraryOffline.saved(c, edm).getInt("analysis_count"));
            LibraryOffline.start(c, edm);
            finish(c, edm);
            JSONObject updated = LibraryOffline.saved(c, edm);
            assertEquals(2, updated.getInt("analysis_count"));
            assertFalse(OfflineAnalysis.changed(updated, PlaylistSync.analysisStamp(edm)));
            LibraryOffline.remove(c, edm);
        } finally {
            PlaylistSync.pause(c);
            selection.edit().putString("active", previous).commit();
        }
    }
    @Test public void interruptedDownloadKeepsFourSongsAndResumesWithoutDownloadingThemAgain()throws Exception{
        Context c=ApplicationProvider.getApplicationContext();SharedPreferences selection=c.getSharedPreferences("playlist-sync-selection",0);String previous=selection.getString("active","");
        try(Fixture fixture=new Fixture()){
            // Six distinct sources; break the transport only after four complete files.
            JSONObject envelope=fixture.envelope("normal_six",false,"Six-song resume");JSONArray refs=new JSONArray();for(int n=0;n<6;n++)refs.put(fixture.ref("song"+n+".wav"));envelope.getJSONObject("document").put("tracks",refs);fixture.published.put("normal_six",envelope);
            PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);JSONObject list=list(c,"Six-song resume");fixture.failAfter=4;
            LibraryOffline.start(c,list);finish(c,list);assertEquals(4,LibraryOffline.job(list).completed);assertFalse(LibraryOffline.job(list).error.isEmpty());assertNull("A partial playlist must not appear fully downloaded",LibraryOffline.saved(c,list));
            fixture.failAfter=-1;LibraryOffline.start(c,list);finish(c,list);assertTrue(LibraryOffline.job(list).error,LibraryOffline.job(list).error.isEmpty());assertEquals(6,LibraryOffline.saved(c,list).getInt("count"));
            for(int n=0;n<4;n++){final String path="song"+n+".wav";assertEquals("Resume must reuse the verified completed song "+path,1,fixture.requests.stream().filter(x->x.startsWith("GET /api/player/audio?")&&path.equals(android.net.Uri.parse(fixture.base()+x.split(" ")[1]).getQueryParameter("path"))).count());}
            assertEquals(6,LibraryOffline.items(c,list).size());
            assertEquals("Analysis finished during the interruption", 6,
                    LibraryOffline.saved(c, list).getInt("analysis_count"));
            long reads = fixture.requests.stream().filter(x -> x.startsWith("GET /api/player/audio?")).count();
            LibraryOffline.start(c, list);
            finish(c, list);
            assertEquals("", LibraryOffline.job(list).error);
            assertEquals("Refreshing the saved playlist should only fetch metadata", reads,
                    fixture.requests.stream().filter(x -> x.startsWith("GET /api/player/audio?")).count());
            LibraryOffline.remove(c,list);
        }finally{PlaylistSync.pause(c);selection.edit().putString("active",previous).commit();}
    }
    @Test public void castPlaylistCanBeSentOnlyToDjAndPrivateDeckAudioActuallyAdvances()throws Exception{
        Context c=ApplicationProvider.getApplicationContext();
        // A one-second fixture can consume/refill the entire queue during the
        // three-second automatic handoff before the UI assertion observes it.
        // Keep the playback long enough to observe the initial two-song queue.
        try(Fixture fixture=new Fixture(30);ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP Cast"))){
            await(()->{AtomicBoolean ready=new AtomicBoolean();screen.onActivity(a->ready.set(PlaybackService.player()!=null&&PlaybackService.dj()!=null));return ready.get();});
            CastClient client=new CastClient(fixture.base(),"fixture-secret");JSONObject identity=client.connect();AtomicReference<CastLibraryView> view=new AtomicReference<>();
            screen.onActivity(a->{try{PlaybackService.dj().auto(false);PlaybackService.dj().pauseAll();PlaybackService.dj().queue(Collections.emptyList());PlaybackService.player().stop();PlaybackService.player().setMediaItem(new MediaItem.Builder().setMediaId("unchanged-player-queue").setUri("file:///not-started.wav").build());java.lang.reflect.Field f=MainActivity.class.getDeclaredField("appearance");f.setAccessible(true);CastLibraryView panel=new CastLibraryView(a,(Appearance)f.get(a),new CastPanel.Listener(){public void listen(String url,String name){throw new AssertionError("Must not start station listening");}public void stopListening(){}},()->client,id->{});a.setContentView(panel);view.set(panel);panel.bind(client,identity);}catch(Exception e){throw new AssertionError(e);}});
            await(()->{AtomicBoolean ready=new AtomicBoolean();screen.onActivity(a->ready.set(described(a.getWindow().getDecorView(),"Stream R&B to DJ")!=null));return ready.get();});click(screen,"Stream R&B to DJ");
            try{await(()->{AtomicBoolean ready=new AtomicBoolean();screen.onActivity(a->{DjEngine dj=PlaybackService.dj();ready.set(dj!=null&&dj.autoQueue.size()==2);});return ready.get();});}
            catch(AssertionError stalled){AtomicReference<String> details=new AtomicReference<>("");screen.onActivity(a->{DjEngine dj=PlaybackService.dj();details.set("DJ: "+(dj==null?"unavailable":dj.message+"; queued="+dj.autoQueue.size())+"; UI: "+viewText(a.getWindow().getDecorView()));});CardScreenshots.capture("stream-to-dj-timeout.png");throw new AssertionError(stalled.getMessage()+"; "+details.get()+"; fixture requests="+fixture.requests,stalled);}
            screen.onActivity(a->{assertEquals("unchanged-player-queue",PlaybackService.player().getCurrentMediaItem().mediaId);assertFalse(PlaybackService.player().getPlayWhenReady());DjEngine dj=PlaybackService.dj();assertNotNull(PrivateLibraryPlayback.binding(dj.autoQueue.get(0)));assertNotNull(PrivateLibraryPlayback.binding(dj.autoQueue.get(1)));assertTrue("Streaming a playlist to DJ must start Auto Mix without another action",dj.auto);});
            await(()->{AtomicBoolean advanced=new AtomicBoolean();screen.onActivity(a->{Player deck=PlaybackService.dj().decks[0];assertNull(deck.getPlayerError());advanced.set(deck.getDuration()>0&&(deck.getCurrentPosition()>0||deck.getPlaybackState()==Player.STATE_ENDED));});return advanced.get();});
            screen.onActivity(a->{PlaybackService.dj().auto(false);PlaybackService.dj().pauseAll();PlaybackService.dj().queue(Collections.emptyList());PlaybackService.player().clearMediaItems();view.get().close();});
            assertTrue("DJ streaming must not start a server radio: "+fixture.requests,fixture.requests.stream().noneMatch(x->x.startsWith("POST /api/station/play/")||x.startsWith("POST /api/player/play ")||x.startsWith("POST /api/start ")));
        }
    }
    @Test public void streamedDislikeReplacesWaitingDeckAndMixesLiveWithoutLocalCatalogEntry()throws Exception{
        Context c=ApplicationProvider.getApplicationContext();SharedPreferences selection=c.getSharedPreferences("playlist-sync-selection",0),local=c.getSharedPreferences("phone-playlists",0);String previous=selection.getString("active",""),previousDrafts=local.getString("lists",null);local.edit().putString("lists","[]").commit();
        try(Fixture fixture=new Fixture(30)){
            JSONObject envelope=fixture.envelope("smart_dislike",true,"Replacement radio");envelope.put("document_version",5);envelope.getJSONObject("document").put("filters",new JSONArray().put(new JSONObject().put("type","Flag").put("field","AvoidExplicit").put("value",true)));fixture.published.put("smart_dislike",envelope);
            PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);JSONObject source=list(c,"Replacement radio");
            String rejected=PlaylistSyncModel.trackKey("unseen-reject.wav"),live=PlaylistSyncModel.trackKey("unseen-live.wav");
            assertFalse("Streamed songs need not be in the phone lookup table",PlaylistSync.stateFor(c,source).getJSONObject("catalog").has(rejected));
            JSONObject prepared=PrivateLibraryPlayback.prepareSaved(c,new JSONObject().put("base",fixture.base()).put("password","fixture-secret").put("server_id",fixture.identity).put("library_id",fixture.library).put("playlist_id","smart_dislike").put("revision","revision-1"));
            List<MediaItem> songs=PrivateLibraryPlayback.take(prepared.getString("token"));JSONObject rules=prepared.getJSONObject("rules");
            assertEquals(envelope.getJSONObject("document").getJSONArray("filters").toString(),rules.getJSONArray("filters").toString());assertTrue(PhoneSmartRules.requiresContent(rules));assertFalse(PhoneSmartRules.allowsContent(new JSONObject().put("content_advisory","Explicit"),rules));
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP DJ"))){
                try{await(()->PlaylistSync.connectionLabel(c).equals("Connected")&&!fixture.subscribers.isEmpty());}catch(AssertionError error){throw new AssertionError("Dislike connection: "+PlaylistSync.summary(c)+" / "+PlaylistSync.status+" / requests="+fixture.requests+" / fixture="+fixture.failure.get(),error);}
                screen.onActivity(a->{try{DjEngine e=PlaybackService.dj();e.pauseAll();assertTrue(e.startPlaylist(songs,rules));assertEquals("Replacement radio",e.playlistName());assertTrue(e.playlistStreamed());e.load(1,songs.get(1),0);DjPanel panel=new DjPanel(a,new Appearance(a),e,new DjPanel.Host(){public void effect(int side,int pad){}public void beforeMainPlay(){}public void equalizer(){}});a.setContentView(panel);TextView title=panel.findViewWithTag("dj-choose-playlist");assertTrue(title.getText().toString().contains("Replacement radio"));assertEquals(DjPanel.STREAM_BLUE,title.getCurrentTextColor());e.auto(false);panel.refresh();assertTrue(title.getText().toString().contains("Replacement radio"));e.auto(true);panel.refresh();assertEquals(DjPanel.STREAM_BLUE,title.getCurrentTextColor());
                    MediaItem forged=songs.get(1).buildUpon().setUri(android.net.Uri.parse(fixture.base()+"/api/player/audio?library_id="+fixture.library+"&path=other.wav")).build();try{PrivateLibraryPlayback.reference(forged);fail("A copied ID with another URL must not authorize a playlist edit");}catch(IllegalStateException expected){}
                    View dislike=panel.findViewWithTag("deck-dislike-1");if(dislike==null){View select=panel.findViewWithTag("deck-select-b");assertNotNull(select);select.performClick();dislike=panel.findViewWithTag("deck-dislike-1");}assertNotNull(dislike);dislike.performClick();assertEquals(e.message,songs.get(3).mediaId,e.decks[1].getCurrentMediaItem().mediaId);assertFalse("Waiting replacement must stay paused",e.active(1));assertTrue("Live A keeps playing",e.active(0));assertEquals(0f,e.fader,0f);
                }catch(Exception error){throw new AssertionError(error);}});
                InstrumentationRegistry.getInstrumentation().waitForIdleSync();CardScreenshots.capture("dj-current-streamed-playlist.png");
                try{await(()->{JSONObject saved=fixture.published.get("smart_dislike");return PhoneSmartRules.contains(saved.getJSONObject("document").optJSONArray("excluded"),rejected);});}catch(AssertionError error){throw new AssertionError("Dislike publication: "+PlaylistSync.summary(c)+" / "+PlaylistSync.status+" / requests="+fixture.requests+" / fixture="+fixture.failure.get()+" / state="+PlaylistSync.stateFor(c,source),error);}
                screen.onActivity(a->{DjEngine e=PlaybackService.dj();e.dislike(0);assertTrue(e.message,e.mixing());assertTrue(e.active(0));assertTrue(e.active(1));});
                await(()->{AtomicBoolean done=new AtomicBoolean();screen.onActivity(a->{DjEngine e=PlaybackService.dj();done.set(!e.mixing()&&e.fader>.99&&e.active(1)&&!e.active(0));});return done.get();});
                await(()->{JSONObject saved=fixture.published.get("smart_dislike");JSONArray excluded=saved.getJSONObject("document").optJSONArray("excluded");return PhoneSmartRules.contains(excluded,rejected)&&PhoneSmartRules.contains(excluded,live);});
                screen.onActivity(a->{DjEngine e=PlaybackService.dj();assertEquals(songs.get(3).mediaId,e.decks[1].getCurrentMediaItem().mediaId);e.mixNext();assertTrue(e.mixing());e.dislike(1);assertTrue("Dislike must work during an active crossfade: "+e.message,e.mixing());});
                await(()->{AtomicBoolean done=new AtomicBoolean();screen.onActivity(a->{DjEngine e=PlaybackService.dj();done.set(!e.mixing()&&e.fader<.01&&e.active(0)&&!e.active(1));});return done.get();});
                await(()->PhoneSmartRules.contains(fixture.published.get("smart_dislike").getJSONObject("document").optJSONArray("excluded"),PhonePlaylistDislike.serverKey(songs.get(3))));
                screen.onActivity(a->{DjEngine e=PlaybackService.dj();assertEquals(songs.get(2).mediaId,e.decks[0].getCurrentMediaItem().mediaId);assertEquals("Replacement radio",e.playlistName());assertTrue(e.playlistStreamed());e.pauseAll();for(androidx.media3.exoplayer.ExoPlayer deck:e.decks){deck.stop();deck.clearMediaItems();}});
            }
            assertTrue(fixture.requests.stream().noneMatch(request->request.startsWith("DELETE ")));
        }finally{PlaylistSync.pause(c);selection.edit().putString("active",previous).commit();if(previousDrafts==null)local.edit().remove("lists").commit();else local.edit().putString("lists",previousDrafts).commit();}
    }
    @Test public void offlineDislikeRemovesOnlyDownloadedCopyOnNextSyncAndDefersPlayingFile()throws Exception{
        Context c=ApplicationProvider.getApplicationContext();SharedPreferences locals=c.getSharedPreferences("phone-playlists",0);String drafts=locals.getString("lists",null);locals.edit().putString("lists","[]").commit();
        JSONObject[] lists=new JSONObject[2];File original=new File(c.getCacheDir(),"qa-original-kept.wav");
        try(Fixture fixture=new Fixture(30)){
            assertFalse("Fixture songs represent distinct audio",Arrays.equals(fixture.audio("a.wav"),fixture.audio("b.wav")));
            try(FileOutputStream out=new FileOutputStream(original)){out.write(fixture.wave);}
            PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);lists[0]=list(c,"Office mix");lists[1]=list(c,"edm");
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP DJ"))){
                await(()->PlaylistSync.connectionLabel(c).equals("Connected")&&!fixture.subscribers.isEmpty());
                for(JSONObject selected:lists){screen.onActivity(a->{try{LibraryOffline.start(a,selected);}catch(Exception error){throw new AssertionError(error);}});finish(c,selected);assertTrue(LibraryOffline.job(selected).error,LibraryOffline.job(selected).error.isEmpty());}
                List<MediaItem> office=LibraryOffline.items(c,lists[0]),edm=LibraryOffline.items(c,lists[1]);File rejected=new File(office.get(0).localConfiguration.uri.getPath()),shared=new File(edm.get(0).localConfiguration.uri.getPath());
                PlaylistSync.pause(c);
                screen.onActivity(a->{DjEngine e=PlaybackService.dj();e.pauseAll();for(androidx.media3.exoplayer.ExoPlayer deck:e.decks){deck.stop();deck.clearMediaItems();}assertTrue(e.queue(office,lists[0]));e.load(1,office.get(0),0);e.dislike(1);assertFalse(e.message,e.decks[1].getCurrentMediaItem().mediaId.equals(office.get(0).mediaId));});
                assertTrue("Dislike must wait for sync before deleting audio",rejected.isFile());assertEquals(3,LibraryOffline.saved(c,lists[0]).getInt("count"));
                PlaylistSync.resume(c);await(()->LibraryOffline.saved(c,lists[0]).getInt("count")==1&&!rejected.exists());
                assertTrue("Another offline playlist keeps its own copy",shared.isFile());assertEquals(2,LibraryOffline.items(c,lists[1]).size());assertTrue("Phone original kept",original.isFile());
                screen.onActivity(a->{try{LibraryOffline.requireCurrent(c,office);fail("Removed offline selections must not load deleted files");}catch(IOException expected){}DjEngine e=PlaybackService.dj();e.pauseAll();for(androidx.media3.exoplayer.ExoPlayer deck:e.decks){deck.stop();deck.clearMediaItems();}Player player=PlaybackService.player();player.setMediaItem(edm.get(0));player.prepare();player.play();});
                await(()->{AtomicBoolean playing=new AtomicBoolean();screen.onActivity(a->playing.set(PlaybackService.player().isPlaying()));return playing.get();});
                PlaylistSync.pause(c);PhonePlaylistDislike.save(c,lists[1],edm.get(0));assertTrue(shared.isFile());PlaylistSync.resume(c);
                await(()->LibraryOffline.saved(c,lists[1]).getInt("count")==1);assertTrue("A currently playing file waits for a later sync",shared.isFile());
                screen.onActivity(a->{Player player=PlaybackService.player();player.pause();player.clearMediaItems();});PlaylistSync.checkNow(c);await(()->!shared.exists());assertTrue(original.isFile());assertEquals(1,LibraryOffline.items(c,lists[0]).size());
                screen.onActivity(a->{DjEngine e=PlaybackService.dj();e.pauseAll();for(androidx.media3.exoplayer.ExoPlayer deck:e.decks){deck.stop();deck.clearMediaItems();}PlaybackService.player().clearMediaItems();});
            }
        }finally{PlaylistSync.pause(c);InstrumentationRegistry.getInstrumentation().runOnMainSync(()->{DjEngine e=PlaybackService.existingDj();if(e!=null){e.pauseAll();for(androidx.media3.exoplayer.ExoPlayer deck:e.decks){deck.stop();deck.clearMediaItems();}e.queue(Collections.emptyList());}Player player=PlaybackService.player();if(player!=null){player.pause();player.clearMediaItems();}});for(JSONObject selected:lists)if(selected!=null)LibraryOffline.remove(c,selected);if(drafts==null)locals.edit().remove("lists").commit();else locals.edit().putString("lists",drafts).commit();original.delete();}
    }
    @Test public void libraryDownloadsRealAudioShowsProgressCancelsKeepsOldCopyAndPlaysOffline()throws Exception{
        Context c=ApplicationProvider.getApplicationContext();SharedPreferences selection=c.getSharedPreferences("playlist-sync-selection",0),locals=c.getSharedPreferences("phone-playlists",0);String previous=selection.getString("active",""),previousLocal=locals.getString("lists",null);
        locals.edit().putString("lists","[]").commit();
        try(Fixture fixture=new Fixture()){
            PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);JSONObject edm=list(c,"edm"),office=list(c,"Office mix");
            PhonePlaylists.save(c,new JSONObject().put("id","gospel-fixture").put("name","Gospel").put("songs",new JSONArray()).put("smart",false));
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP Library"))){
                screen.onActivity(a->{TextView tab=text(a.getWindow().getDecorView(),"Playlists");assertNotNull(tab);tab.performClick();});
                await(()->{AtomicBoolean ready=new AtomicBoolean();screen.onActivity(a->{try{java.lang.reflect.Field f=MainActivity.class.getDeclaredField("player");f.setAccessible(true);ready.set(f.get(a)!=null);}catch(Exception e){throw new AssertionError(e);}});return ready.get();});
                click(screen,"Download offline edm");finish(c,edm);assertTrue(LibraryOffline.job(edm).error,LibraryOffline.job(edm).error.isEmpty());JSONObject saved=LibraryOffline.saved(c,edm);assertEquals(2,saved.getInt("count"));assertEquals(fixture.wave.length*2L,saved.getLong("bytes"));List<MediaItem> oldItems=LibraryOffline.items(c,edm);assertEquals(2,oldItems.size());assertEquals(128.,DjEngine.preparation(oldItems.get(0)).getDouble("bpm"),0.);assertEquals("8A",DjEngine.preparation(oldItems.get(0)).getString("key"));
                fixture.slow();click(screen,"Download offline Office mix");assertTrue(fixture.blocked.await(8,TimeUnit.SECONDS));assertEquals(1,LibraryOffline.job(office).completed);assertNull("Partial audio must not be advertised",LibraryOffline.saved(c,office));assertEquals(1,RadioOffline.albums(c).stream().filter(f->f.getName().startsWith("library-")).count());
                screen.onActivity(a->{text(a.getWindow().getDecorView(),"Music").performClick();});screen.onActivity(a->{text(a.getWindow().getDecorView(),"Playlists").performClick();});assertFalse("Changing tabs must not cancel",LibraryOffline.job(office).done);
                await(()->{AtomicBoolean ready=new AtomicBoolean();screen.onActivity(a->{View card=a.getWindow().getDecorView().findViewWithTag("library-playlist-"+edm.optString("id"));if(card!=null&&card.isLaidOut()&&card.getHeight()>0){card.requestRectangleOnScreen(new android.graphics.Rect(0,0,card.getWidth(),card.getHeight()),true);View cancel=described(a.getWindow().getDecorView(),"Cancel download Office mix"),manage=described(a.getWindow().getDecorView(),"Manage offline edm"),download=described(a.getWindow().getDecorView(),"Download offline R&B");android.graphics.Rect bounds=new android.graphics.Rect();ready.set(cancel!=null&&manage!=null&&download!=null&&cancel.getGlobalVisibleRect(bounds)&&manage.getGlobalVisibleRect(bounds)&&download.getGlobalVisibleRect(bounds));}});return ready.get();});InstrumentationRegistry.getInstrumentation().waitForIdleSync();CardScreenshots.capture("library-sync-playlist-cards.png");
                click(screen,"Cancel download Office mix");finish(c,office);fixture.normal();assertNull(LibraryOffline.saved(c,office));assertEquals(saved.getString("folder"),LibraryOffline.saved(c,edm).getString("folder"));
                long beforeRefresh = fixture.requests.stream().filter(x -> x.startsWith("GET /api/player/audio?")).count();
                fixture.failSecond=true;screen.onActivity(a->{try{LibraryOffline.start(a,edm);}catch(Exception error){throw new AssertionError(error);}});finish(c,edm);assertFalse(LibraryOffline.job(edm).error.isEmpty());assertEquals("Failed refresh keeps playable copy",saved.getString("folder"),LibraryOffline.saved(c,edm).getString("folder"));
                fixture.normal();screen.onActivity(a->{try{LibraryOffline.start(a,edm);}catch(Exception error){throw new AssertionError(error);}});finish(c,edm);assertTrue(LibraryOffline.job(edm).error,LibraryOffline.job(edm).error.isEmpty());assertNotEquals(saved.getString("folder"),LibraryOffline.saved(c,edm).getString("folder"));
                assertEquals("Only the changed recording requested audio during the failed update and retry",
                        beforeRefresh + 1, fixture.requests.stream().filter(x -> x.startsWith("GET /api/player/audio?")).count());
                screen.onActivity(a->{try{LibraryOffline.requireCurrent(a,oldItems);fail("A stale prepared selection must not start playback");}catch(IOException expected){}});
                File pointer=new File(c.getFilesDir(),"library-offline-index/"+LibraryOffline.key(edm)+".json"),backup=new File(pointer.getPath()+".bak");assertTrue(pointer.renameTo(backup));assertNotNull("Interrupted index write must recover backup",LibraryOffline.saved(c,edm));
                PlaylistSync.pause(c);assertFalse("Pausing background sync must not block explicit asset downloads",PlaylistSync.enabled(c));
                long audioBeforeNormal=fixture.requests.stream().filter(x->x.contains("/api/player/audio?")).count();
                screen.onActivity(a->{try{LibraryOffline.start(a,office);}catch(Exception error){throw new AssertionError(error);}});finish(c,office);assertTrue(LibraryOffline.job(office).error,LibraryOffline.job(office).error.isEmpty());assertEquals(3,LibraryOffline.saved(c,office).getInt("count"));assertEquals(fixture.wave.length*2L,LibraryOffline.saved(c,office).getLong("bytes"));List<MediaItem> ordered=LibraryOffline.items(c,office);assertEquals(3,ordered.size());assertEquals("Ordered repeated entries reuse one audio file",ordered.get(0).localConfiguration.uri,ordered.get(2).localConfiguration.uri);assertEquals(ordered.get(0).mediaId,ordered.get(2).mediaId);assertEquals("Only distinct source paths are transferred",2,fixture.requests.stream().filter(x->x.contains("/api/player/audio?")).count()-audioBeforeNormal);File[] audioFiles=new File(c.getFilesDir(),"radio-offline/"+LibraryOffline.saved(c,office).getString("folder")).listFiles((dir,name)->name.startsWith("track-"));assertNotNull(audioFiles);assertEquals(2,audioFiles.length);
                PlaylistSync.StreamedPlaylist streamed=PlaylistSync.stream(c,office,()->true);
                assertEquals(3,streamed.items.size());assertNotEquals("Different streamed songs need different DJ identities",streamed.items.get(0).mediaId,streamed.items.get(1).mediaId);
                assertEquals("Repeated source keeps one streamed song identity",streamed.items.get(0).mediaId,streamed.items.get(2).mediaId);
                assertNotNull(PrivateLibraryPlayback.binding(streamed.items.get(0)));PrivateLibraryPlayback.discard(streamed.token);
                click(screen,"Playlist options for edm");
                androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation()).wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Preview")),3000).click();
                screen.onActivity(a->{assertNotNull("Preview must not replace the main queue",PlaybackService.player());});
                androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());
                assertTrue(device.wait(androidx.test.uiautomator.Until.hasObject(androidx.test.uiautomator.By.text("Send to Player")),5000));
                assertTrue(device.hasObject(androidx.test.uiautomator.By.text("Send to DJ")));
                device.findObject(androidx.test.uiautomator.By.text("Close")).click();
                PlaylistSync.pause(c);fixture.server.close();await(()->{AtomicBoolean correct=new AtomicBoolean();screen.onActivity(a->{android.view.View summary=a.getWindow().getDecorView().findViewWithTag("library-playlists-summary");String value=summary instanceof android.widget.TextView?((android.widget.TextView)summary).getText().toString():"";correct.set(value.contains("2 saved offline")&&value.contains("Sync Paused"));});return correct.get();});click(screen,"Play playlist edm");
                await(()->{AtomicBoolean ready=new AtomicBoolean();screen.onActivity(a->{Player player=PlaybackService.player();ready.set(player!=null&&player.getMediaItemCount()==2&&player.getCurrentMediaItem().localConfiguration.uri.toString().contains("/radio-offline/library-")&&player.getPlaybackState()!=Player.STATE_IDLE);});return ready.get();});
                await(()->{AtomicBoolean advanced=new AtomicBoolean();screen.onActivity(a->{Player player=PlaybackService.player();assertNull(player.getPlayerError());advanced.set(player.getMediaItemCount()==2&&player.getPlayWhenReady()&&player.getDuration()>0&&(player.getCurrentPosition()>0||player.getPlaybackState()==Player.STATE_ENDED));});return advanced.get();});
                screen.onActivity(a->{Player player=PlaybackService.player();for(int n=0;n<player.getMediaItemCount();n++)assertEquals("Downloaded card must queue only local audio", "file",player.getMediaItemAt(n).localConfiguration.uri.getScheme());player.seekTo(1,0);player.play();});
                await(()->{AtomicBoolean advanced=new AtomicBoolean();screen.onActivity(a->{Player player=PlaybackService.player();assertNull(player.getPlayerError());advanced.set(player.getCurrentMediaItemIndex()==1&&player.getCurrentPosition()>0);});return advanced.get();});
                screen.onActivity(a->{Player player=PlaybackService.player();assertNull(player.getPlayerError());try{LibraryOffline.remove(a,edm);fail("Loaded audio must be retained");}catch(Exception expected){}
                    player.pause();
                    PlaybackService.dj().load(2,player.getMediaItemAt(0),0);
                    player.addMediaItem(ordered.get(0));});
                await(()->{AtomicBoolean shown=new AtomicBoolean();screen.onActivity(a->{View card=a.getWindow().getDecorView().findViewWithTag("library-playlist-"+edm.optString("id"));if(card!=null&&card.isLaidOut()){card.requestRectangleOnScreen(new android.graphics.Rect(0,0,card.getWidth(),card.getHeight()),true);android.graphics.Rect bounds=new android.graphics.Rect();shown.set(described(a.getWindow().getDecorView(),"Manage offline edm").getGlobalVisibleRect(bounds));}});return shown.get();});Thread.sleep(2200); // Let the short preparation toast finish before visual evidence.
                CardScreenshots.capture("library-playlist-offline-ready.png");
                for(String choice:new String[]{"Keep","Stop and remove"}){
                    click(screen,"Manage offline edm");
                    device.wait(androidx.test.uiautomator.Until.findObject(androidx.test.uiautomator.By.text("Remove download from phone")),5000).click();
                    // Android themes can capitalise dialog actions. Match the actual
                    // button ID as well as its label, avoiding unrelated playlist rows.
                    String buttonId=choice.equals("Keep")?"button2":"button1";
                    androidx.test.uiautomator.UiObject2 button=device.wait(androidx.test.uiautomator.Until.findObject(
                        androidx.test.uiautomator.By.res("android",buttonId)),5000);
                    assertNotNull("Missing download confirmation action "+choice,button);
                    assertTrue("Unexpected download action "+button.getText(),choice.equalsIgnoreCase(button.getText()));
                    button.click();
                    InstrumentationRegistry.getInstrumentation().waitForIdleSync();
                    if(choice.equals("Keep")){
                        assertNotNull(LibraryOffline.saved(c,edm));
                        screen.onActivity(a->assertEquals(3,PlaybackService.player().getMediaItemCount()));
                    }
                }
                assertNull(LibraryOffline.saved(c,edm));
                assertNotNull(LibraryOffline.saved(c,office));
                screen.onActivity(a->{
                    Player player=PlaybackService.player();
                    assertEquals(1,player.getMediaItemCount());
                    assertEquals(ordered.get(0).localConfiguration.uri,player.getMediaItemAt(0).localConfiguration.uri);
                    assertFalse(player.getPlayWhenReady());
                    assertNull(PlaybackService.dj().decks[2].getCurrentMediaItem());
                    assertFalse(a.getSharedPreferences("dj",0).contains("prepared-uri-2"));
                    player.clearMediaItems();
                });
                LibraryOffline.remove(c,office);
                assertNull(fixture.failure.get());assertTrue("Downloading never starts station audio",fixture.requests.stream().noneMatch(x->x.contains("/api/station/")||x.contains("/api/output/")||x.contains("/api/live/")||(!(x.startsWith("GET ")||x.startsWith("HEAD "))&&!x.startsWith("POST /api/sync/v1/playlist-operations ")&&!x.startsWith("POST /api/devices/pair ")&&!x.startsWith("PUT /api/library/devices/catalog "))));
            }finally{selection.edit().putString("active",previous).commit();if(previousLocal==null)locals.edit().remove("lists").commit();else locals.edit().putString("lists",previousLocal).commit();}
        }
    }
    /** Away from home: a downloaded playlist still goes to the DJ or the Player when the server can't be reached. */
    @Test public void downloadedPlaylistReachesDjAndPlayerWhenServerIsUnreachable()throws Exception{
        Context c=ApplicationProvider.getApplicationContext();SharedPreferences selection=c.getSharedPreferences("playlist-sync-selection",0),locals=c.getSharedPreferences("phone-playlists",0);String previous=selection.getString("active",""),previousLocal=locals.getString("lists",null);
        locals.edit().putString("lists","[]").commit();JSONObject edm=null;
        try{
            Fixture fixture=new Fixture();
            try{
                PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);edm=list(c,"edm");final JSONObject target=edm;
                LibraryOffline.start(c,target);finish(c,target);assertTrue(LibraryOffline.job(target).error,LibraryOffline.job(target).error.isEmpty());assertEquals(2,LibraryOffline.saved(c,target).getInt("count"));
                assertEquals("A fresh download is up to date",0,LibraryOffline.newOnServer(target,LibraryOffline.saved(c,target)));
            }finally{fixture.close();}
            final JSONObject target=edm;List<MediaItem> toDj=new CopyOnWriteArrayList<>(),toPlayer=new CopyOnWriteArrayList<>();AtomicReference<PhoneLibraryPanel> panel=new AtomicReference<>();
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP Library"))){
                screen.onActivity(a->{panel.set(new PhoneLibraryPanel(a,new Appearance(a),new PhoneLibraryPanel.Host(){public void play(List<MediaItem> items){toPlayer.addAll(items);}public void dj(List<MediaItem> items,JSONObject rules){toDj.addAll(items);}}));a.setContentView(panel.get());});
                await(()->{AtomicBoolean attached=new AtomicBoolean();screen.onActivity(a->attached.set(panel.get().isAttachedToWindow()));return attached.get();});
                java.lang.reflect.Method play=PhoneLibraryPanel.class.getDeclaredMethod("play",JSONObject.class,int.class,boolean.class,boolean.class);play.setAccessible(true);
                // "Stream to DJ" asks for the server first; with the server gone it must use the download.
                screen.onActivity(a->{try{play.invoke(panel.get(),target,1,false,true);}catch(Exception e){throw new AssertionError(e);}});
                await(()->toDj.size()==2);
                for(MediaItem song:toDj)assertEquals("Only downloaded audio goes to DJ","file",song.localConfiguration.uri.getScheme());
                assertTrue("DJ request must not reach the Player",toPlayer.isEmpty());
                screen.onActivity(a->{try{play.invoke(panel.get(),target,0,false,true);}catch(Exception e){throw new AssertionError(e);}});
                await(()->toPlayer.size()==2);
                for(MediaItem song:toPlayer)assertEquals("file",song.localConfiguration.uri.getScheme());
                CardScreenshots.capture("library-offline-away-from-home.png");
            }
        }finally{
            if(edm!=null)try{LibraryOffline.remove(c,edm);}catch(Exception ignored){}
            selection.edit().putString("active",previous).commit();if(previousLocal==null)locals.edit().remove("lists").commit();else locals.edit().putString("lists",previousLocal).commit();
        }
    }
    @Test public void idleLibraryDoesNotPollAndReceivesActualPlaylistPush()throws Exception{
        Context c=ApplicationProvider.getApplicationContext();SharedPreferences selected=c.getSharedPreferences("playlist-sync-selection",0),local=c.getSharedPreferences("phone-playlists",0);String old=selected.getString("active",""),drafts=local.getString("lists",null);local.edit().putString("lists","[]").commit();
        try(Fixture fixture=new Fixture()){
            PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP Library"))){
                screen.onActivity(activity -> activity.setContentView(
                        new PhoneLibraryPanel(activity,new Appearance(activity),items->{})));
                await(()->PlaylistSync.connectionLabel(c).equals("Connected")&&!fixture.subscribers.isEmpty());
                Thread.sleep(1000); // Allow the initial lifecycle snapshot to finish.
                long before=fixture.requests.stream().filter(x->x.startsWith("GET /api/sync/v1/playlists ")).count();
                Thread.sleep(31500); // Exceeds the removed thirty-second polling interval.
                assertEquals("Idle Library must not fetch another snapshot",before,fixture.requests.stream().filter(x->x.startsWith("GET /api/sync/v1/playlists ")).count());
                fixture.published.put("normal_push",fixture.envelope("normal_push",false,"Pushed playlist")
                        .put("owner_device","fixture-tablet").put("owner_name","Tablet fixture"));fixture.changed();
                await(()->{JSONArray lists=PlaylistSync.lists(c);for(int n=0;n<lists.length();n++)if(lists.getJSONObject(n).optString("name").equals("Pushed playlist"))return true;return false;});
                await(()->{
                    AtomicBoolean grouped=new AtomicBoolean();
                    screen.onActivity(activity->{
                        ViewGroup root=(ViewGroup)activity.getWindow().getDecorView();
                        for (int n=0;n<root.getChildCount();n++) {
                            if (deviceContainsPlaylist(root.getChildAt(n),"Tablet fixture","Pushed playlist")) {
                                grouped.set(true);
                                break;
                            }
                        }
                    });
                    return grouped.get();
                });
                assertEquals("A real definition push fetches one snapshot",before+1,fixture.requests.stream().filter(x->x.startsWith("GET /api/sync/v1/playlists ")).count());
                assertNull(fixture.failure.get());
            }finally{PlaylistSync.pause(c);}
        }finally{selected.edit().putString("active",old).commit();if(drafts==null)local.edit().remove("lists").commit();else local.edit().putString("lists",drafts).commit();}
    }
    @Test public void narrowCardsKeepTouchTargetsWithLargerText()throws Exception{
        Context c=ApplicationProvider.getApplicationContext();SharedPreferences selected=c.getSharedPreferences("playlist-sync-selection",0);String previous=selected.getString("active","");
        try(Fixture fixture=new Fixture()){
            PlaylistSync.enable(c,fixture.base(),"fixture-secret",fixture.identity,fixture.library);
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(c,MainActivity.class).putExtra("module","AMP Library"))){
                final android.content.res.Configuration[] original=new android.content.res.Configuration[1];final android.app.AlertDialog[] dialog=new android.app.AlertDialog[1];
                try{
                    screen.onActivity(a->{original[0]=new android.content.res.Configuration(a.getResources().getConfiguration());android.content.res.Configuration large=new android.content.res.Configuration(original[0]);large.fontScale=1.3f;large.screenWidthDp=320;a.getResources().updateConfiguration(large,a.getResources().getDisplayMetrics());PhoneLibraryPanel panel=new PhoneLibraryPanel(a,new Appearance(a),items->{});ScrollView scroll=new ScrollView(a);scroll.addView(panel);dialog[0]=new android.app.AlertDialog.Builder(a).setTitle("Library playlists").setView(scroll).setPositiveButton("Done",null).show();int width=Math.round(320*a.getResources().getDisplayMetrics().density);panel.measure(View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY),View.MeasureSpec.makeMeasureSpec(0,View.MeasureSpec.UNSPECIFIED));panel.layout(0,0,width,panel.getMeasuredHeight());touchTargets(panel,Math.round(48*a.getResources().getDisplayMetrics().density));assertNotNull(described(panel,"Download offline edm"));});
                    InstrumentationRegistry.getInstrumentation().waitForIdleSync();CardScreenshots.capture("library-sync-large-text.png");
                }finally{screen.onActivity(a->{if(dialog[0]!=null)dialog[0].dismiss();if(original[0]!=null)a.getResources().updateConfiguration(original[0],a.getResources().getDisplayMetrics());});}
            }
        }finally{selected.edit().putString("active",previous).commit();}
    }
    @Test public void longPlaylistTitleKeepsStatusAndActionsAvailable() throws Exception {
        Context context=ApplicationProvider.getApplicationContext();
        String id="long-title-"+UUID.randomUUID();
        String title="An evening playlist with a very long name for everyone coming to the party after work";
        PhonePlaylists.save(context,new JSONObject().put("id",id).put("name",title)
                .put("songs",new JSONArray()));
        try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(
                new Intent(context,MainActivity.class).putExtra("module","AMP Library"))){
            screen.onActivity(activity->{
                PhoneLibraryPanel panel=new PhoneLibraryPanel(activity,new Appearance(activity),items->{});
                activity.setContentView(panel);
                int width=Math.round(320*activity.getResources().getDisplayMetrics().density);
                panel.measure(View.MeasureSpec.makeMeasureSpec(width,View.MeasureSpec.EXACTLY),
                        View.MeasureSpec.makeMeasureSpec(0,View.MeasureSpec.UNSPECIFIED));
                panel.layout(0,0,width,panel.getMeasuredHeight());
                ViewGroup card=panel.findViewWithTag("library-playlist-"+id);
                assertNotNull(card);
                ViewGroup row=(ViewGroup)card.getChildAt(0);
                ViewGroup titleColumn=(ViewGroup)row.getChildAt(1);
                Button titleButton=(Button)titleColumn.getChildAt(0);
                assertEquals(title,titleButton.getText().toString());
                assertEquals(2,titleButton.getLineCount());
                assertTrue(titleButton.getLayout().getEllipsisCount(1)>0);
                assertEquals("On this phone · 0 songs",((TextView)titleColumn.getChildAt(1)).getText().toString());
                View options=described(row,"Playlist options for "+title);
                assertNotNull(options);
                assertTrue(options.performClick());
            });
            androidx.test.uiautomator.UiDevice device=androidx.test.uiautomator.UiDevice.getInstance(
                    InstrumentationRegistry.getInstrumentation());
            assertNotNull(device.wait(androidx.test.uiautomator.Until.findObject(
                    androidx.test.uiautomator.By.text(title)),5000));
        }finally{
            PhonePlaylists.remove(context,id);
        }
    }

    private static boolean deviceContainsPlaylist(View view,String device,String playlist){
        if(!(view instanceof ViewGroup))return false;
        ViewGroup group=(ViewGroup)view;
        if(group.getChildCount()>1 && group.getChildAt(0) instanceof TextView
                && device.contentEquals(((TextView)group.getChildAt(0)).getText())){
            for(int n=1;n<group.getChildCount();n++){
                Object tag=group.getChildAt(n).getTag();
                if(tag instanceof String && ((String)tag).startsWith("library-playlist-")
                        && described(group.getChildAt(n),"Open playlist "+playlist)!=null)return true;
            }
        }
        for(int n=0;n<group.getChildCount();n++)if(deviceContainsPlaylist(group.getChildAt(n),device,playlist))return true;
        return false;
    }
    private static void touchTargets(View view,int minimum){if(view instanceof Button){assertTrue("Button touch width: "+((Button)view).getText(),view.getMeasuredWidth()>=minimum);assertTrue("Button touch height: "+((Button)view).getText(),view.getMeasuredHeight()>=minimum);}if(view instanceof ViewGroup){ViewGroup group=(ViewGroup)view;for(int n=0;n<group.getChildCount();n++)touchTargets(group.getChildAt(n),minimum);}}

    @Test public void sharedRegistrySurvivesViewReplacementAndReconnectReadsNoAudio()throws Exception{
        Context context=ApplicationProvider.getApplicationContext();
        try(Fixture fixture=new Fixture()){
            JSONObject added=ModuleRpc.call(context,"servers_add",new JSONObject().put("base",fixture.base()));
            JSONObject saved=null;JSONArray servers=added.getJSONArray("servers");for(int i=0;i<servers.length();i++)if(fixture.identity.equals(servers.getJSONObject(i).getString("id")))saved=servers.getJSONObject(i);
            assertNotNull(saved);
            ModuleRpc.call(context,"servers_rename",new JSONObject().put("id",fixture.identity).put("name","Office fixture"));
            ModuleRpc.call(context,"servers_add",new JSONObject().put("base",fixture.base()));
            JSONObject shared=ModuleRpc.call(context,"servers_read",null);int matches=0;
            for(int i=0;i<shared.getJSONArray("servers").length();i++){JSONObject row=shared.getJSONArray("servers").getJSONObject(i);if(fixture.identity.equals(row.getString("id"))){matches++;assertEquals("Office fixture",row.getString("alias"));}}
            assertEquals(1,matches);
            ServerRegistry reopened=new ServerRegistry(new ServerRegistry.Store(){public String read(){return context.getSharedPreferences("server-registry",0).getString("document","");}public void write(String value){fail("Reopening must not rewrite registry");}});
            assertNotNull(reopened.server(fixture.identity));assertEquals("offline",reopened.server(fixture.identity).getString("status"));
            try(ActivityScenario<MainActivity> screen=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Cast"))){
                screen.onActivity(activity->{SavedServersView view=new SavedServersView(activity,new Appearance(activity),"listen",record->fail("Attaching a server list must not select or play"));activity.addContentView(view,new android.view.ViewGroup.LayoutParams(-1,-2));});
            }
            assertEquals(0,fixture.audioReads.get());
            for(String request:fixture.requests)assertFalse("Registry must never issue playback command: "+request,request.startsWith("POST"));
            ModuleRpc.call(context,"servers_remove",new JSONObject().put("id",fixture.identity));
        }
    }
    @Test public void playerDislikeOnlyChangesThePlaylistThatStartedTheSong() throws Exception {
        Context c = ApplicationProvider.getApplicationContext();
        SharedPreferences prefs = c.getSharedPreferences("phone-playlists", 0);
        String original = prefs.getString("lists", null);
        MediaItem a = new MediaItem.Builder().setMediaId("qa-a").setUri("content://fixture/a").build();
        MediaItem b = new MediaItem.Builder().setMediaId("qa-b").setUri("content://fixture/b").build();
        JSONObject list = new JSONObject().put("id", UUID.randomUUID().toString()).put("name", "One")
                .put("smart", false).put("songs", new JSONArray().put("qa-a").put("qa-b").put("qa-a"));
        JSONObject other = new JSONObject(list.toString()).put("id", UUID.randomUUID().toString())
                .put("name", "Two").put("smart", true);
        try {
            assertTrue(prefs.edit().putString("lists", new JSONArray().put(list).put(other).toString()).commit());
            assertNull(PlaylistPlaybackSource.editableSource(c, a));
            List<MediaItem> regular = PlaylistPlaybackSource.bind(c, Arrays.asList(a, b, a), list);
            List<MediaItem> smart = PlaylistPlaybackSource.bind(c, Arrays.asList(a, b), other);
            JSONObject first = PlaylistPlaybackSource.editableSource(c, regular.get(0));
            JSONObject second = PlaylistPlaybackSource.editableSource(c, smart.get(0));
            InstrumentationRegistry.getInstrumentation().runOnMainSync(() -> {
                androidx.media3.exoplayer.ExoPlayer player = new androidx.media3.exoplayer.ExoPlayer.Builder(c).build();
                try {
                    player.setMediaItems(regular);
                    assertFalse(PlaylistPlaybackSource.dislikeCurrent(c, player, regular.get(0), second));
                    assertEquals(3, player.getMediaItemCount());
                    assertTrue(PlaylistPlaybackSource.dislikeCurrent(c, player, regular.get(0), first));
                    assertEquals(1, player.getMediaItemCount());
                    assertEquals("qa-b", player.getCurrentMediaItem().mediaId);
                    assertFalse(PlaylistPlaybackSource.dislikeCurrent(c, player, regular.get(0), first));
                    assertFalse(PhonePlaylists.local(c).getJSONObject(1).has("excluded"));
                    player.setMediaItems(smart);
                    assertTrue(PlaylistPlaybackSource.dislikeCurrent(c, player, smart.get(0), second));
                    assertEquals("qa-b", player.getCurrentMediaItem().mediaId);
                    assertEquals("qa-a", PhonePlaylists.local(c).getJSONObject(1).getJSONArray("excluded").getString(0));
                    assertEquals(1, PhonePlaylists.local(c).getJSONObject(0).getJSONArray("songs").length());
                } catch (Exception error) {
                    throw new AssertionError(error);
                } finally {
                    player.release();
                }
            });
        } finally {
            prefs.edit().putString("lists", original).commit();
        }
    }
    @Test public void wifiRefreshOnlyUpdatesSavedPlaylistsAndKeepsSkippedSongs() throws Exception {
        Context c = ApplicationProvider.getApplicationContext();
        org.junit.Assume.assumeNotNull(LibraryOffline.wifi(c));
        boolean previous = LibraryOffline.wifiUpdates(c);
        LibraryOffline.setWifiUpdates(c, false);
        try (Fixture fixture = new Fixture()) {
            String id = "normal_wifi";
            JSONObject original = fixture.envelope(id, false, "Wi-Fi fixture");
            original.getJSONObject("document").put("tracks", new JSONArray().put(fixture.ref("a.wav")).put(fixture.ref("b.wav")));
            fixture.published.put(id, original);
            PlaylistSync.enable(c, fixture.base(), "", fixture.identity, fixture.library);
            await(() -> PlaylistSync.connectedTo(list(c, "Wi-Fi fixture").getString("_sync_binding")));
            JSONObject row = list(c, "Wi-Fi fixture");
            Set<String> skipped = Collections.singleton(PlaylistSyncModel.trackKey("b.wav"));
            LibraryOffline.startSelected(c, row, skipped);
            finish(c, row);
            assertEquals("", LibraryOffline.job(row).error);
            assertEquals(1, LibraryOffline.items(c, row).size());
            JSONObject updated = new JSONObject(original.toString()).put("revision", "revision-2");
            updated.getJSONObject("document").getJSONArray("tracks").put(fixture.ref("c.wav"));
            fixture.published.put(id, updated);
            fixture.changed();
            await(() -> "revision-2".equals(list(c, "Wi-Fi fixture").getJSONObject("_sync_envelope").optString("revision")));
            assertEquals("revision-1", LibraryOffline.saved(c, row).getString("revision"));
            LibraryOffline.setWifiUpdates(c, true);
            await(() -> "revision-2".equals(LibraryOffline.saved(c, row).optString("revision")));
            finish(c, row);
            assertEquals(2, LibraryOffline.items(c, row).size());
            assertEquals(skipped, LibraryOffline.skippedSongs(c, row));
            assertNull(LibraryOffline.saved(c, list(c, "edm")));
            assertEquals(2, fixture.requests.stream().filter(x -> x.startsWith("GET /api/player/audio?")).count());
            assertFalse(fixture.requests.stream().anyMatch(x -> x.startsWith("GET /api/player/audio?") && x.contains("b.wav")));

            JSONObject third = new JSONObject(updated.toString()).put("revision", "revision-3");
            third.getJSONObject("document").getJSONArray("tracks").put(fixture.ref("d.wav"));
            fixture.published.put(id, third);
            fixture.changed();
            await(() -> "revision-3".equals(LibraryOffline.saved(c, row).optString("revision")));
            finish(c, row);
            assertEquals(3, LibraryOffline.items(c, row).size());
            assertEquals(3, fixture.requests.stream().filter(x -> x.startsWith("GET /api/player/audio?")).count());
            LibraryOffline.remove(c, row);
        } finally {
            if (PlaylistSync.hasBinding(c)) PlaylistSync.pause(c);
            LibraryOffline.setWifiUpdates(c, previous);
        }
    }
}
