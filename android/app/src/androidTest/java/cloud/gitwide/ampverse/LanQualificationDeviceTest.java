package cloud.gitwide.ampverse;

import static org.junit.Assert.*;

import android.content.Context;
import android.os.Bundle;
import androidx.test.platform.app.InstrumentationRegistry;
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
        assertNotNull(snapshot.optJSONArray("documents"));
        assertEquals(200,sync.request("/api/devices/keys",null).code);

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
}
