package cloud.gitwide.ampverse;
import org.json.*;import java.io.IOException;
/** Subscription capability is mandatory; outdated peers never trigger status polling. */
final class RemoteEventProtocol {
 static boolean supported(JSONObject info){JSONObject capabilities=info.optJSONObject("capabilities");if(capabilities!=null)return "websocket".equals(capabilities.optString("events"))&&capabilities.optInt("state_events")==1;JSONArray values=info.optJSONArray("capabilities");if(values==null)return false;boolean socket=false,changes=false;for(int i=0;i<values.length();i++){socket|="websocket".equals(values.optString(i));changes|="state_events_v1".equals(values.optString(i));}return socket&&changes;}
 static void requireSession(JSONObject state,String identity)throws IOException{JSONObject control=state.optJSONObject("control");if(control==null||!identity.equals(control.optString("session"))||state.optJSONObject("amp")==null)throw new IOException("Source event identity changed or snapshot is unsupported");}
}
