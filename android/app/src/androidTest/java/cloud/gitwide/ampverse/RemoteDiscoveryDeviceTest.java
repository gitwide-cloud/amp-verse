package cloud.gitwide.ampverse;

import android.content.Intent;
import androidx.test.core.app.ActivityScenario;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import androidx.test.uiautomator.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;
import static org.junit.Assert.*;

@RunWith(AndroidJUnit4.class)
public class RemoteDiscoveryDeviceTest {
    @Test public void controlReplyUsesSenderAndRetainsPasswordRequirement() throws Exception {
        byte[] bytes=new JSONObject().put("protocol",1).put("service","amp-control")
            .put("session","test-session").put("name","Test desktop").put("port",8790)
            .put("url","http://untrusted.invalid").put("password_required",true)
            .toString().getBytes(StandardCharsets.UTF_8);
        ControlDiscovery.Server host=ControlDiscovery.parse(bytes,bytes.length,InetAddress.getByName("127.0.0.1"));
        assertEquals("http://127.0.0.1:8790",host.url);
        assertTrue(host.passwordRequired);
        try{ControlDiscovery.parse("{}".getBytes(StandardCharsets.UTF_8),2,InetAddress.getLoopbackAddress());fail("Malformed reply accepted");}
        catch(java.io.IOException expected){}
    }

    @Test public void remoteRefreshRemembersVerifiedHostAndRequiresExplicitPasswordConnect()throws Exception{
        android.content.Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();
        UiDevice device=UiDevice.getInstance(InstrumentationRegistry.getInstrumentation());device.wakeUp();device.executeShellCommand("wm dismiss-keyguard");
        PhoneRemoteServer.Backend backend=new PhoneRemoteServer.Backend(){
            public JSONObject state(){return new JSONObject();}
            public org.json.JSONArray playlists(){return new org.json.JSONArray();}
            public void command(JSONObject command){fail("Discovery and saved-server selection must not control playback");}
        };
        String id="device-test-persistent-remote";
        try(PhoneRemoteServer server=new PhoneRemoteServer(InetAddress.getByName("127.0.0.1"),8799,ControlDiscovery.PORT,"Discovery test desktop","configured-password",backend,id);
            ActivityScenario<MainActivity> scenario=ActivityScenario.launch(new Intent(context,MainActivity.class).putExtra("module","AMP Remote").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))){
            assertTrue(device.wait(Until.hasObject(By.desc("Discover AMP Verse devices")),5000));device.findObject(By.desc("Discover AMP Verse devices")).click();
            boolean visible=device.wait(Until.hasObject(By.text("Discovery test desktop")),18000);
            CardScreenshots.capture("remote-registry-discovery-result.png");
            JSONObject discovered=ModuleRpc.call(context,"servers_read",null);
            assertTrue("Verified remote host should be remembered and visible: "+discovered,visible);
            assertEquals(1,device.findObjects(By.text("Discovery test desktop")).size());
            assertFalse("IP should remain in advanced settings",device.hasObject(By.text("http://127.0.0.1:8799")));
            device.findObject(By.desc("Control · Discovery test desktop")).click();
            assertTrue("Password guidance must be beside its field",device.wait(Until.hasObject(By.textContains("Enter its control password")),5000));
            assertTrue(device.wait(Until.hasObject(By.desc("Desktop control password")),3000));CardScreenshots.capture("remote-password-handoff.png");
            JSONObject saved=ModuleRpc.call(context,"servers_read",null);boolean found=false;org.json.JSONArray servers=saved.getJSONArray("servers");for(int i=0;i<servers.length();i++)if(id.equals(servers.getJSONObject(i).getString("id")))found=true;assertTrue(found);
        }finally{ModuleRpc.call(context,"servers_remove",new JSONObject().put("id",id));}
    }
}
