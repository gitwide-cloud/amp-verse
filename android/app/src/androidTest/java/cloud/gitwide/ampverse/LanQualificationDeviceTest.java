package cloud.gitwide.ampverse;

import static org.junit.Assert.*;

import android.content.Context;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.net.Uri;
import android.os.Bundle;
import android.os.SystemClock;
import androidx.annotation.OptIn;
import androidx.media3.common.MediaItem;
import androidx.media3.common.PlaybackException;
import androidx.media3.common.Player;
import androidx.media3.common.util.UnstableApi;
import androidx.media3.exoplayer.ExoPlayer;
import androidx.test.platform.app.InstrumentationRegistry;
import java.io.File;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.InetAddress;
import java.net.Proxy;
import java.net.URL;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;
import java.util.concurrent.atomic.AtomicInteger;
import okhttp3.OkHttpClient;
import okhttp3.Request;
import okhttp3.Response;
import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Assume;
import org.junit.Test;

/** Runs against a named throwaway server only when the physical test runner supplies its identity. */
public class LanQualificationDeviceTest {
    @Test public void phonePairsAndReadsTheSameWindowsLibraryWithoutAControlPassword() throws Exception {
        Bundle args=InstrumentationRegistry.getArguments();
        String base=args.getString("ampQualifyBase");
        Assume.assumeNotNull(base);
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        assertEquals("cloud.gitwide.ampverse.qualification",context.getPackageName());
        String server=args.getString("ampQualifyServer");
        String library=args.getString("ampQualifyLibrary");
        assertNotNull(server);
        assertNotNull(library);
        DeviceKey.init(context);
        LibraryDiscovery.Host host;
        if("usb".equals(args.getString("ampQualifyTransport"))){
            assertTrue("USB fixture uses only a forwarded loopback port",base.matches("http://127\\.0\\.0\\.1:[0-9]{1,5}"));
            PlaylistSyncHttp probe=new PlaylistSyncHttp(base,"",server,library);
            PlaylistSyncHttp.Reply reply=probe.request("/api/status",null);
            assertEquals(200,reply.code);
            host=LibraryDiscovery.fromStatus(base,reply.body);
        }else host=LibraryDiscovery.probe(base);
        assertTrue("Only the isolated Windows library can be changed",host.matches(server,library));
        assertTrue("The fixture protects server management",host.passwordRequired);
        assertEquals(1,host.capabilities.optInt("paired_receiver"));

        if (!"usb".equals(args.getString("ampQualifyTransport"))) {
            try {
                PlaylistSync.enable(context, host.base, "", server, library);
                assertEquals("", PlaylistSync.rememberedAccess(context, host.base, server, library).getString("password"));
                assertEquals(1, PlaylistSync.lists(context).length());
            } finally {
                PlaylistSync.pause(context);
            }
        }
        assertTrue("Pairing does not require the management password",DeviceKey.ensurePaired(context,host.base,host.server));
        PlaylistSyncHttp sync=new PlaylistSyncHttp(host.base,"",host.server,host.library);
        JSONObject snapshot=sync.snapshot();
        assertEquals(server,snapshot.getString("server_id"));
        assertEquals(library,snapshot.getString("library_id"));
        JSONArray documents=snapshot.getJSONArray("documents");
        assertEquals("The isolated server exposes one generated playlist",1,documents.length());
        JSONObject playlist=documents.getJSONObject(0).getJSONObject("document");
        assertEquals("Generated LAN qualification playlist",playlist.getString("name"));
        assertEquals(200,sync.request("/api/devices/keys",null).code);
        verifyStreamingAndDownload(context,base,server,library);
        if(host.capabilities.optInt("signed_device_roster")==1)
            verifyPairedRemote(context,base,server,library);

        if("silent".equals(args.getString("ampQualifyServerReceiver"))) {
            assertQualificationAddress(base, args.getString("ampQualifyTransport"));
            verifyServerReceiver(base, new PhoneLiveSession.Identity(server, host.station, library));
        }
        if(host.capabilities.optInt("live_presence")==1){
            LiveJoinApi join=new LiveJoinApi(sync);
            assertEquals(host.station,join.station());
            try{
                join.presence(new JSONObject().put("title","Generated phone audio fixture"),"ask");
                assertNotNull(join.requests());
            }finally{
                join.presence(null,"off");
            }
        }
    }

    @Test public void phoneBacksUpMusicOutsidePlaylistsAndReusesExistingServerAudio() throws Exception {
        Bundle args = InstrumentationRegistry.getArguments();
        String base = args.getString("ampQualifyBase");
        Assume.assumeNotNull(base);
        assertQualificationAddress(base, args.getString("ampQualifyTransport"));
        Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
        assertEquals("cloud.gitwide.ampverse.qualification", context.getPackageName());
        String server = args.getString("ampQualifyServer");
        String library = args.getString("ampQualifyLibrary");
        PlaylistSyncHttp sync = new PlaylistSyncHttp(base, "", server, library);
        JSONObject status = sync.request("/api/status", null).body;
        assertTrue(LibraryDiscovery.fromStatus(base, status).matches(server, library));
        DeviceKey.init(context);
        assertEquals("The isolated phone paired in the main check", 200,
                sync.request("/api/devices/keys", null).code);

        File audioFolder = new File(context.getFilesDir(), "audio");
        assertTrue(audioFolder.mkdirs() || audioFolder.isDirectory());
        File original = File.createTempFile("qa-unlisted-", ".mp3", audioFolder);
        File duplicate = File.createTempFile("qa-already-backed-up-", ".wav", audioFolder);
        LibraryStore.Snapshot before = LibraryStore.snapshot(context);
        assertTrue("The disposable phone starts with an empty Library", before.items.isEmpty());
        AtomicReference<String> originalPath = new AtomicReference<>(), duplicatePath = new AtomicReference<>();
        CountDownLatch available = new CountDownLatch(2);
        try {
            try (InputStream fixture = InstrumentationRegistry.getInstrumentation().getContext()
                    .getAssets().open("loudness-probe-tone.mp3")) {
                Files.write(original.toPath(), fixture.readAllBytes());
            }
            try (Response response = fetch(base, server, library, trackUrl(base, library, "audio", false), null)) {
                assertEquals(200, response.code());
                Files.write(duplicate.toPath(), response.body().bytes());
            }
            byte[] originalBytes = Files.readAllBytes(original.toPath());
            byte[] duplicateBytes = Files.readAllBytes(duplicate.toPath());
            JSONObject originalLookup = backupLookup(originalBytes);
            assertFalse(sync.request("/api/library/ingest/lookup", originalLookup).body.optBoolean("present"));

            LibraryStore.write(context, before, java.util.List.of(
                    new MediaItem.Builder().setMediaId("qa-original").setUri(Uri.fromFile(original)).build(),
                    new MediaItem.Builder().setMediaId("qa-duplicate").setUri(Uri.fromFile(duplicate)).build()));
            JSONObject access = new JSONObject().put("base", base).put("server_id", server)
                    .put("library_id", library).put("password", "");
            PlaylistSyncMusic.wake(context, access, () -> true, (relative, id, title) -> {
                if ("qa-original".equals(id)) originalPath.set(relative);
                if ("qa-duplicate".equals(id)) duplicatePath.set(relative);
                available.countDown();
            });
            boolean completed = available.await(40, TimeUnit.SECONDS);
            assertTrue(PlaylistSyncMusic.status, completed);
            assertNotNull(originalPath.get());
            assertEquals("fixture.wav", duplicatePath.get());
            assertEquals(originalPath.get(),
                    sync.request("/api/library/ingest/lookup", originalLookup).body.getString("relative_path"));
            assertArrayEquals(originalBytes, Files.readAllBytes(original.toPath()));
            assertArrayEquals(duplicateBytes, Files.readAllBytes(duplicate.toPath()));
        } finally {
            PlaylistSyncMusic.cancel();
            LibraryStore.write(context, LibraryStore.snapshot(context), before.items);
            Files.deleteIfExists(original.toPath());
            Files.deleteIfExists(duplicate.toPath());
        }
    }

    private static JSONObject backupLookup(byte[] bytes) throws Exception {
        StringBuilder hash = new StringBuilder(64);
        for (byte value : MessageDigest.getInstance("SHA-256").digest(bytes)) {
            hash.append(Character.forDigit((value >>> 4) & 15, 16));
            hash.append(Character.forDigit(value & 15, 16));
        }
        return new JSONObject().put("sha256", hash.toString()).put("size", bytes.length);
    }
    @Test public void reviewedSmartMembershipIsStableOnPhoneAndServer() throws Exception {
        Bundle args = InstrumentationRegistry.getArguments();
        String base = args.getString("ampQualifyBase");
        Assume.assumeNotNull(base);
        assertQualificationAddress(base, args.getString("ampQualifyTransport"));
        Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
        assertEquals("cloud.gitwide.ampverse.qualification", context.getPackageName());
        DeviceKey.init(context);
        String server = args.getString("ampQualifyServer");
        String library = args.getString("ampQualifyLibrary");
        assertTrue(DeviceKey.ensurePaired(context, base, server));
        PlaylistSyncHttp sync = new PlaylistSyncHttp(base, "", server, library);
        String id = args.getString("ampQualifyCurated");
        boolean matched = false;
        JSONArray documents = sync.snapshot().getJSONArray("documents");
        for (int n = 0; n < documents.length(); n++) {
            JSONObject envelope = documents.getJSONObject(n);
            if (!id.equals(envelope.optString("document_id"))) continue;
            JSONArray saved = envelope.getJSONObject("document").getJSONArray("curated_tracks");
            assertEquals(1, saved.length());
            assertEquals(PlaylistSyncModel.trackKey("fixture.wav"), saved.getString(0));
            matched = true;
        }
        assertTrue("The paired phone can see the reviewed server membership", matched);

        LibraryStore.Snapshot original = LibraryStore.snapshot(context);
        File audioFolder = new File(context.getFilesDir(), "audio");
        assertTrue(audioFolder.mkdirs() || audioFolder.isDirectory());
        File first = File.createTempFile("curated-first-", ".mp3", audioFolder);
        File second = File.createTempFile("curated-new-", ".mp3", audioFolder);
        MediaItem existing = new MediaItem.Builder().setMediaId("curated-first").setUri(Uri.fromFile(first)).build();
        MediaItem added = new MediaItem.Builder().setMediaId("curated-new").setUri(Uri.fromFile(second)).build();
        try {
            try (InputStream fixture = InstrumentationRegistry.getInstrumentation().getContext()
                    .getAssets().open("loudness-probe-tone.mp3")) {
                byte[] audio = fixture.readAllBytes();
                Files.write(first.toPath(), audio);
                Files.write(second.toPath(), audio);
            }
            JSONObject phone = new JSONObject().put("id", "curated-qa").put("name", "Generated Smart Playlist")
                    .put("smart", true).put("source", "all");
            LibraryStore.write(context, original, java.util.List.of(existing));
            assertEquals("The generated fixture was indexed", 1, LibraryStore.read(context).size());
            phone.put("curated_tracks", PhonePlaylists.proposeMembership(context, phone));
            LibraryStore.write(context, LibraryStore.snapshot(context), java.util.List.of(existing, added));
            assertEquals(1, PhonePlaylists.tracks(context, phone).size());
            JSONArray reviewed = PhonePlaylists.proposeMembership(context, phone);
            assertEquals(2, reviewed.length());
            assertEquals(1, PhonePlaylists.tracks(context, phone).size());
            phone.put("curated_tracks", reviewed);
            assertEquals(2, PhonePlaylists.tracks(context, phone).size());
        } finally {
            LibraryStore.write(context, LibraryStore.snapshot(context), original.items);
            Files.deleteIfExists(first.toPath());
            Files.deleteIfExists(second.toPath());
        }
    }

    @Test public void pairedPhoneCastsAcrossLinkedWindowsAndLinuxServers() throws Exception {
        Bundle args = InstrumentationRegistry.getArguments();
        String base = args.getString("ampQualifyBase");
        Assume.assumeNotNull(base);
        assertQualificationAddress(base, "usb");
        Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
        assertEquals("cloud.gitwide.ampverse.qualification", context.getPackageName());
        String primary = args.getString("ampQualifyAuthorityBase");
        assertQualificationAddress(primary, "wifi");
        String primaryServer = args.getString("ampQualifyAuthorityServer");
        String server = args.getString("ampQualifyServer");
        String library = args.getString("ampQualifyLibrary");
        assertNotEquals(primaryServer, server);
        assertTrue("Paired with the main Linux server", DeviceKey.ensurePaired(context, primary, primaryServer));

        PlaylistSyncHttp linked = new PlaylistSyncHttp(base, "", server, library);
        JSONObject status = linked.request("/api/status", null).body;
        assertEquals(server, status.getString("server_id"));
        assertEquals(library, status.getString("library_id"));
        assertTrue("Recognized for casting by the linked Windows server",
                DeviceKey.ensureReceiverPaired(context, base, server));
        assertEquals("The pairing link does not grant a second library account", 401,
                linked.request("/api/devices/self", null).code);
        verifyServerReceiver(base, new PhoneLiveSession.Identity(server, status.getString("station_id"), library));
    }

    private static void assertQualificationAddress(String base, String transport) throws Exception {
        java.net.URI address = java.net.URI.create(base);
        assertEquals("http", address.getScheme());
        assertNotNull(address.getHost());
        if ("usb".equals(transport)) {
            assertEquals("127.0.0.1", address.getHost());
        } else {
            assertEquals("wifi", transport);
            assertTrue(address.getHost().matches("[0-9.]+"));
            assertTrue(InetAddress.getByName(address.getHost()).isSiteLocalAddress());
        }
    }
    private static void verifyServerReceiver(String base, PhoneLiveSession.Identity expected)
            throws Exception {
        byte[] mp3;
        try (InputStream fixture = InstrumentationRegistry.getInstrumentation().getContext()
                .getAssets().open("loudness-probe-tone.mp3")) {
            mp3 = fixture.readAllBytes();
        }
        assertTrue(mp3.length > 0 && mp3.length <= 65_536);
        PhoneLiveHttpTransport transport = new PhoneLiveHttpTransport(base, expected);
        assertEquals(expected.server, transport.verify().server);
        PhoneLiveSession.Started first = transport.start(null);
        try {
            assertTrue(first.sequenced && first.guardedResume);
            assertEquals(0, first.nextSequence);
            assertEquals(1, transport.upload(first.token, 0, mp3));
            assertEquals("Retrying the same frame leaves its acknowledgement alone", 1,
                    transport.upload(first.token, 0, mp3));
            PhoneLiveSession.Started resumed = transport.start(first.token);
            assertEquals(first.token, resumed.token);
            assertEquals(1, resumed.nextSequence);
            assertEquals(2, transport.upload(first.token, 1, mp3));
        } finally {
            transport.stop(first.token);
        }
        PhoneLiveSession.Started next = transport.start(null);
        try {
            assertNotEquals(first.token, next.token);
            assertEquals(0, next.nextSequence);
        } finally {
            transport.stop(next.token);
        }
    }
    @Test public void windowsPeerCanSendAPairedRemoteCommand() throws Exception {
        Bundle args = InstrumentationRegistry.getArguments();
        String base = args.getString("ampQualifyBase");
        String testId = args.getString("ampQualifyRemoteTest");
        Assume.assumeNotNull(base, testId);
        assertTrue(testId.matches("[a-f0-9]{32}"));
        assertTrue(base.matches("http://127\\.0\\.0\\.1:[0-9]{1,5}"));
        Context context = InstrumentationRegistry.getInstrumentation().getTargetContext();
        assertEquals("cloud.gitwide.ampverse.qualification", context.getPackageName());
        String server = args.getString("ampQualifyServer");
        String library = args.getString("ampQualifyLibrary");
        PlaylistSyncHttp sync = new PlaylistSyncHttp(base, "", server, library);
        JSONObject status = sync.request("/api/status", null).body;
        LibraryDiscovery.Host host = LibraryDiscovery.fromStatus(base, status);
        assertTrue(host.matches(server, library));
        assertEquals(1, host.capabilities.optInt("signed_device_roster"));
        DeviceKey.init(context);
        assertEquals("The phone paired during the main qualification check", 200,
                sync.request("/api/devices/keys", null).code);
        CountDownLatch command = new CountDownLatch(1);
        AtomicReference<JSONObject> received = new AtomicReference<>();
        PhoneRemoteServer.Backend simulatedPlayback = new PhoneRemoteServer.Backend() {
            public JSONObject state() { return new JSONObject(); }
            public JSONArray playlists() { return new JSONArray(); }
            public void command(JSONObject value) {
                received.set(value);
                command.countDown();
            }
        };
        File acknowledgement = new File(context.getCacheDir(), "remote-" + testId + ".ack");
        Files.deleteIfExists(acknowledgement.toPath());
        PeerControlTrust.refresh(context, base, server, library, () -> true);
        try (PhoneRemoteServer receiver = new PhoneRemoteServer(InetAddress.getByName("0.0.0.0"), 0, 0,
                "Generated phone player", "", simulatedPlayback)) {
            android.util.Log.i("AMP-LAN-QUALIFICATION", "remote=" + testId + " port=" + receiver.port());
            assertTrue("The Windows peer did not send the verified command", command.await(25, TimeUnit.SECONDS));
            assertEquals(testId, received.get().getString("id"));
            assertEquals("player_next", received.get().getString("action"));
            long deadline = SystemClock.elapsedRealtime() + TimeUnit.SECONDS.toMillis(5);
            while (!acknowledgement.isFile() && SystemClock.elapsedRealtime() < deadline) {
                Thread.sleep(25);
            }
            assertTrue("Windows received the command response", acknowledgement.isFile());
        } finally {
            PeerControlTrust.clear();
            Files.deleteIfExists(acknowledgement.toPath());
        }
    }
    private static void verifyPairedRemote(Context context,String base,String server,String library) throws Exception {
        AtomicInteger commands=new AtomicInteger();
        PhoneRemoteServer.Backend playback=new PhoneRemoteServer.Backend(){
            public JSONObject state(){return new JSONObject();}
            public JSONArray playlists(){return new JSONArray();}
            public void command(JSONObject ignored){commands.incrementAndGet();}
        };
        PeerControlTrust.refresh(context,base,server,library,()->true);
        try(PhoneRemoteServer local=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),0,0,
                "Generated phone player","",playback)){
            String remote="http://127.0.0.1:"+local.port();
            String session;
            HttpURLConnection identity=(HttpURLConnection)new URL(remote+"/api/v1/identity").openConnection(Proxy.NO_PROXY);
            try{
                identity.setConnectTimeout(1000);identity.setReadTimeout(1000);
                assertEquals(200,identity.getResponseCode());
                try(InputStream in=identity.getInputStream()){
                    session=new JSONObject(new String(in.readAllBytes(),StandardCharsets.UTF_8)).getString("session");
                }
            }finally{identity.disconnect();}
            assertEquals("The server's signed roster admits the paired phone",200,remoteCommand(remote,session,"paired"));
            PeerControlTrust.clear();
            assertEquals("A cleared roster blocks further password-free controls",403,remoteCommand(remote,session,"disconnected"));
            assertEquals(1,commands.get());
        }finally{PeerControlTrust.clear();}
    }

    private static int remoteCommand(String base,String session,String command) throws Exception {
        String path="/api/v1/command";
        byte[] body=new JSONObject().put("id",command).put("action","player_next").toString().getBytes(StandardCharsets.UTF_8);
        HttpURLConnection connection=(HttpURLConnection)new URL(base+path).openConnection(Proxy.NO_PROXY);
        try{
            connection.setConnectTimeout(1000);connection.setReadTimeout(1000);
            connection.setRequestMethod("POST");connection.setDoOutput(true);
            connection.setRequestProperty("x-amp-session",session);
            connection.setRequestProperty("Content-Type","application/json");
            DeviceKey.sign(connection,"POST",DeviceSigning.controlTarget(path,session,body));
            try(var output=connection.getOutputStream()){output.write(body);}
            return connection.getResponseCode();
        }finally{connection.disconnect();}
    }

    private static void verifyStreamingAndDownload(Context context,String base,String server,String library) throws Exception {
        String metadata=trackUrl(base,library,"metadata",false);
        byte[] song;
        JSONObject properties;
        try(Response response=fetch(base,server,library,metadata,null)){
            assertEquals(200,response.code());
            properties=new JSONObject(response.body().string());
        }
        String stream=trackUrl(base,library,"audio",false);
        try(Response response=fetch(base,server,library,stream,"bytes=44-107")){
            assertEquals("A playlist stream must support seeking",206,response.code());
            assertEquals(64,response.body().bytes().length);
        }
        String download=trackUrl(base,library,"audio",true);
        try(Response response=fetch(base,server,library,download,null)){
            assertEquals(200,response.code());
            song=response.body().bytes();
        }
        assertEquals(properties.getLong("bytes"),song.length);
        byte[] hash=MessageDigest.getInstance("SHA-256").digest(song);
        StringBuilder hex=new StringBuilder();
        for(byte value:hash)hex.append(Character.forDigit((value&255)>>>4,16)).append(Character.forDigit(value&15,16));
        assertEquals("The offline file matches the server audio",properties.getString("sha256"),hex.toString());
        File cached=File.createTempFile("lan-qualification-",".wav",context.getCacheDir());
        MediaExtractor extractor=new MediaExtractor();
        try{
            Files.write(cached.toPath(),song);
            extractor.setDataSource(cached.getAbsolutePath());
            assertEquals(1,extractor.getTrackCount());
            assertEquals("audio/raw",extractor.getTrackFormat(0).getString(MediaFormat.KEY_MIME));
            extractor.selectTrack(0);
            assertTrue("The downloaded file contains audio frames",extractor.readSampleData(ByteBuffer.allocate(32768),0)>0);
        }finally{
            extractor.release();
            Files.deleteIfExists(cached.toPath());
        }
    }

    private static String trackUrl(String base,String library,String resource,boolean download){
        Uri.Builder url=Uri.parse(base).buildUpon().path("/api/player/"+resource)
            .appendQueryParameter("library_id",library).appendQueryParameter("path","fixture.wav");
        if(download)url.appendQueryParameter("download","true");
        return url.build().toString();
    }

    private static Response fetch(String base,String server,String library,String target,String range) throws Exception {
        OkHttpClient client=PrivateLibraryHttp.create(base,"",server,library,target);
        Request.Builder request=new Request.Builder().url(target);
        if(range!=null)request.header("Range",range);
        return client.newCall(request.build()).execute();
    }

    @Test
    @OptIn(markerClass=UnstableApi.class)
    public void physicalPhonePlaysGeneratedWindowsJoinStream() throws Exception {
        Bundle args=InstrumentationRegistry.getArguments();
        String source=args.getString("ampQualifyJoinSource");
        Assume.assumeNotNull(source);
        Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        assertEquals("cloud.gitwide.ampverse.qualification",context.getPackageName());
        String base=args.getString("ampQualifyBase");
        assertNotNull(base);
        assertQualificationAddress(base, args.getString("ampQualifyTransport", "usb"));
        String server=args.getString("ampQualifyServer");
        String library=args.getString("ampQualifyLibrary");
        DeviceKey.init(context);
        PlaylistSyncHttp sync=new PlaylistSyncHttp(base,"",server,library);
        assertEquals("The phone paired during the library check",200,sync.request("/api/devices/keys",null).code);
        LiveJoinApi join=new LiveJoinApi(sync);
        JSONArray peers=join.presence();
        assertEquals("Only the generated sender is present",1,peers.length());
        assertEquals(source,peers.getJSONObject(0).getString("device_id"));
        String id=join.request(source);
        try{
            String stream=awaitOffer(join,id);
            java.net.URI audioAddress = java.net.URI.create(stream);
            assertEquals("http", audioAddress.getScheme());
            assertEquals("Only the isolated sender is accepted",
                    java.net.URI.create(base).getHost(), audioAddress.getHost());
            assertTrue(audioAddress.getPath().matches("/live/[a-f0-9-]{36}\\.mp3"));
            assertDecoderAdvances(context,id,stream);
        }finally{
            join.leave(id);
        }
        assertEquals("Leaving does not withdraw the sender",source,
            join.presence().getJSONObject(0).getString("device_id"));
    }

    private static String awaitOffer(LiveJoinApi join,String id) throws Exception {
        long deadline=SystemClock.elapsedRealtime()+15_000;
        while(SystemClock.elapsedRealtime()<deadline){
            JSONArray requests=join.requests();
            for(int i=0;i<requests.length();i++){
                JSONObject request=requests.getJSONObject(i);
                if(id.equals(request.optString("id"))&&"ready".equals(request.optString("status")))
                    return request.getString("stream");
            }
            Thread.sleep(100);
        }
        throw new AssertionError("The generated sender did not answer the Join request");
    }

    @OptIn(markerClass=UnstableApi.class)
    private static void assertDecoderAdvances(Context context,String id,String stream) throws Exception {
        AtomicReference<ExoPlayer> audio=new AtomicReference<>();
        AtomicReference<PlaybackException> error=new AtomicReference<>();
        CountDownLatch started=new CountDownLatch(1);
        long requested=SystemClock.elapsedRealtime();
        var instrumentation=InstrumentationRegistry.getInstrumentation();
        try{
            instrumentation.runOnMainSync(()->{
                ExoPlayer player=new ExoPlayer.Builder(context).setLoadControl(new JoinLoadControl()).build();
                audio.set(player);
                player.setVolume(0);
                player.addListener(new Player.Listener(){
                    @Override public void onIsPlayingChanged(boolean playing){if(playing)started.countDown();}
                    @Override public void onPlayerError(PlaybackException failure){error.set(failure);started.countDown();}
                });
                player.setMediaItem(new MediaItem.Builder().setMediaId("amp-join-"+id).setUri(stream).build());
                player.prepare();
                player.play();
            });
            assertTrue("The direct feed reaches the phone decoder",started.await(12,TimeUnit.SECONDS));
            assertNull(error.get());
            long startupMillis=SystemClock.elapsedRealtime()-requested;
            long deadline=SystemClock.elapsedRealtime()+4_000;
            java.util.concurrent.atomic.AtomicLong current=new java.util.concurrent.atomic.AtomicLong();
            while(SystemClock.elapsedRealtime()<deadline&&current.get()<600){
                instrumentation.runOnMainSync(()->current.set(audio.get().getCurrentPosition()));
                Thread.sleep(50);
            }
            assertNull(error.get());
            assertTrue("The clock advances while the generated feed is live",current.get()>=600);
            android.util.Log.i("AMP-LAN-QUALIFICATION","join="+id+" decoderStartMs="+startupMillis+" positionMs="+current.get());
        }finally{
            instrumentation.runOnMainSync(()->{if(audio.get()!=null)audio.get().release();});
        }
    }
}
