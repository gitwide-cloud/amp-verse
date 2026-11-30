package cloud.gitwide.ampverse;

import android.content.Context;
import android.content.SharedPreferences;

/** Application-scoped host selection survives view/activity replacement; no Activity or secret is persisted. */
final class CastHostSession {
    private static CastHostSession instance;
    static synchronized CastHostSession get(Context context){
        if(instance==null)instance=new CastHostSession(context.getApplicationContext());
        return instance;
    }
    final CastHostSelection selection;
    private final SharedPreferences settings;
    private final Context app;
    private CastClient authenticated;
    private CastHostSession(Context app){
        this.app=app;settings=app.getSharedPreferences("settings",Context.MODE_PRIVATE);
        selection=new CastHostSelection(null);
        ServerRegistryClient.get(app).listen((snapshot,error)->{
            if(snapshot==null)return;
            try{String id=snapshot.getJSONObject("selected").optString("listen");if(id.isEmpty()){selection.disconnect();return;}org.json.JSONArray servers=snapshot.getJSONArray("servers");
                for(int i=0;i<servers.length();i++){org.json.JSONObject row=servers.getJSONObject(i);if(id.equals(row.getString("id"))&&!row.optString("station_id").isEmpty()){
                    CastHostSelection.Host current=selection.selected();if(current==null||!current.base.equals(row.getString("base"))||!current.matches(id,row.getString("station_id")))selection.select(new CastHostSelection.Host(row.getString("base"),id,row.getString("station_id")));
                }}
            }catch(Exception invalid){android.util.Log.w("AMPServers","Saved listening server unavailable",invalid);}
        });

    }
    synchronized CastClient client(){return authenticated;}
    synchronized void remember(CastClient client,String server,String station){
        selection.select(new CastHostSelection.Host(client.base,server,station));authenticated=client;
        try{ServerRegistryClient.get(app).command("servers_add",new org.json.JSONObject().put("base",client.base).put("id",server).put("role","listen"));}catch(Exception invalid){android.util.Log.w("AMPServers","Listening server could not be saved",invalid);}
    }
    synchronized void disconnect(){
        authenticated=null;

    }
}
