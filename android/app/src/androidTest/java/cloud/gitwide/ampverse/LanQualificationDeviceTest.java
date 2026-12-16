package cloud.gitwide.ampverse;

import static org.junit.Assert.*;

import android.content.Context;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.net.Uri;
import android.os.Bundle;
import androidx.test.platform.app.InstrumentationRegistry;
import java.io.File;
import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.security.MessageDigest;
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
}
