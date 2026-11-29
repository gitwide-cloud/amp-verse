package cloud.gitwide.ampverse;
import org.json.*;import org.junit.Test;import static org.junit.Assert.*;import java.io.IOException;
public class RemoteEventProtocolTest {
 @Test public void onlyExplicitWebSocketPeersAreSupported()throws Exception{assertTrue(RemoteEventProtocol.supported(new JSONObject().put("capabilities",new JSONObject().put("events","websocket").put("state_events",1))));assertTrue(RemoteEventProtocol.supported(new JSONObject().put("capabilities",new JSONArray().put("websocket").put("state_events_v1"))));assertFalse(RemoteEventProtocol.supported(new JSONObject().put("capabilities",new JSONObject().put("events","poll"))));assertFalse(RemoteEventProtocol.supported(new JSONObject()));}
 @Test public void eventsCannotChangeHostIdentity()throws Exception{JSONObject state=new JSONObject().put("control",new JSONObject().put("session","source-a")).put("amp",new JSONObject());RemoteEventProtocol.requireSession(state,"source-a");try{RemoteEventProtocol.requireSession(state,"source-b");fail("foreign event accepted");}catch(IOException expected){}}
}
