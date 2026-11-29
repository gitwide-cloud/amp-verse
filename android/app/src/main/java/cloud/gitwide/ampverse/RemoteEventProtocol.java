package cloud.gitwide.ampverse;
import org.json.*;import java.io.IOException;
/** Subscription capability is mandatory; outdated peers never trigger status polling. */
final class RemoteEventProtocol {
 static boolean supported(JSONObject info){JSONObject capabilities=info.optJSONObject("capabilities");if(capabilities!=null)return "websocket".equals(capabilities.optString("events"));JSONArray values=info.optJSONArray("capabilities");if(values!=null)for(int i=0;i<values.length();i++)if("websocket".equals(values.optString(i)))return true;return false;}
 static void requireSession(JSONObject state,String identity)throws IOException{JSONObject control=state.optJSONObject("control");if(control==null||!identity.equals(control.optString("session"))||state.optJSONObject("amp")==null)throw new IOException("Source event identity changed or snapshot is unsupported");}
}
