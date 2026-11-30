package cloud.gitwide.ampverse;

import java.io.IOException;
import java.util.*;
import org.json.JSONObject;

/** Reconnection changes metadata only. A different host is never a substitute for a saved ID. */
final class SavedServerReconnect {
    interface Transport {
        JSONObject probe(JSONObject saved)throws Exception;
        List<JSONObject> discover()throws Exception;
    }
    static void run(ServerRegistry registry,boolean addressRepair,Transport transport)throws Exception{
        Set<String> seen=new HashSet<>();List<JSONObject> nearby=null;
        for(String role:new String[]{"listen","remote","library"}){
            JSONObject saved=registry.selected(role);if(saved==null||!seen.add(saved.getString("id")))continue;
            String id=saved.getString("id");registry.state(id,"connecting");
            JSONObject verified=null;
            try{verified=verify(id,transport.probe(saved));}catch(Exception unavailable){registry.state(id,"offline");}
            if(verified==null&&addressRepair){
                if(nearby==null)nearby=transport.discover();
                for(JSONObject candidate:nearby)if(id.equals(candidate.optString("id"))){
                    try{verified=verify(id,transport.probe(candidate));}catch(Exception unavailable){registry.state(id,"offline");}
                    break;
                }
            }
            // Removing a saved server during a network request must win over its late response.
            JSONObject current=registry.server(id);
            if(verified!=null&&current!=null&&saved.getString("base").equals(current.getString("base")))registry.remember(verified);
        }
    }
    private static JSONObject verify(String expected,JSONObject observed)throws Exception{
        if(!expected.equals(observed.optString("id")))throw new IOException("Saved server identity changed");
        return observed;
    }
}
