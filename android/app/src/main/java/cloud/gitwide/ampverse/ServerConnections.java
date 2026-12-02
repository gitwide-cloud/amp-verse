package cloud.gitwide.ampverse;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.Uri;
import java.io.IOException;
import java.util.concurrent.Executors;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.atomic.AtomicBoolean;
import org.json.*;

/** Host-owned registry. Add-ons access this owner through the signed module provider. */
final class ServerConnections {
    static final Uri URI=Uri.parse("content://cloud.gitwide.ampverse.modules/servers");
    private static ServerConnections instance;
    final ServerRegistry registry;
    private final Context app;
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private final AtomicBoolean checking=new AtomicBoolean();
    private final AtomicBoolean pendingNetworkChange=new AtomicBoolean();
    private static final okhttp3.OkHttpClient HTTP=new okhttp3.OkHttpClient.Builder().proxy(java.net.Proxy.NO_PROXY).retryOnConnectionFailure(false).followRedirects(false).followSslRedirects(false).callTimeout(2,java.util.concurrent.TimeUnit.SECONDS).build();
    static synchronized ServerConnections get(Context context)throws Exception{
        if(instance==null)instance=new ServerConnections(context.getApplicationContext());
        return instance;
    }
    private ServerConnections(Context context)throws Exception{
        app=context;
        SharedPreferences prefs=app.getSharedPreferences("server-registry",0);
        registry=new ServerRegistry(new ServerRegistry.Store(){
            public String read(){return prefs.getString("document","");}
            public void write(String value)throws Exception{if(!prefs.edit().putString("document",value).commit())throw new IOException("Could not save servers");}
        });
        if(!prefs.getBoolean("legacy-imported",false)){
            SharedPreferences cast=app.getSharedPreferences("settings",0);
            String id=cast.getString("cast-server-id",""),base=cast.getString("cast-server","");
            if(!id.isEmpty()&&!base.isEmpty()){
                registry.remember(new JSONObject().put("id",id).put("base",base).put("kind","library").put("station_id",cast.getString("cast-station-id","")).put("name","AMP Verse server"));
                registry.select("listen",id);registry.state(id,"offline");
            }
            String key=app.getSharedPreferences("playlist-sync-selection",0).getString("active","");
            if(!key.isEmpty()){
                JSONObject old=PlaylistSync.read(app,key);
                registry.remember(new JSONObject().put("id",old.getString("server_id")).put("base",old.getString("base")).put("library_id",old.getString("library_id")).put("name",old.optString("server_name","Library server")).put("kind","library"));
                registry.select("library",old.getString("server_id"));registry.state(old.getString("server_id"),"offline");
            }
            if(!prefs.edit().putBoolean("legacy-imported",true).commit())throw new IOException("Could not migrate saved servers");
        }
        registry.listen(()->{app.getContentResolver().notifyChange(URI,null);PlaylistSync.registryChanged(app);});
        android.net.ConnectivityManager network=app.getSystemService(android.net.ConnectivityManager.class);
        if(network!=null){
            LibraryConnectionLifecycle.Networks<android.net.Network> networks=new LibraryConnectionLifecycle.Networks<>(network.getActiveNetwork());
            network.registerDefaultNetworkCallback(new android.net.ConnectivityManager.NetworkCallback(){
                @Override public void onAvailable(android.net.Network available){if(networks.available(available))reconnectSelected(true);}
                @Override public void onLost(android.net.Network lost){if(networks.lost(lost))worker.execute(()->{try{offline();}catch(Exception failure){android.util.Log.w("AMPServers","Could not mark saved servers offline",failure);}});}
            });
        }
        reconnectSelected(true);
    }
    void remember(LibraryDiscovery.Host host)throws Exception{registry.remember(describe(host));}
    private JSONObject describe(LibraryDiscovery.Host host)throws Exception{
        return new JSONObject().put("id",host.server).put("base",host.base).put("library_id",host.library).put("name",host.name).put("station_id",host.station).put("capabilities",host.capabilities).put("password_required",host.passwordRequired).put("kind","library").put("observation",host.observation);
    }
    private JSONObject control(String address,String expected)throws Exception{
        String base=ServerRegistry.base(address);
        try(okhttp3.Response response=HTTP.newCall(new okhttp3.Request.Builder().url(base+"/api/v1/identity").build()).execute()){
            if(response.code()!=200||response.body()==null)throw new IOException("Remote player unavailable");
            String text;
            try(java.io.InputStream input=response.body().byteStream();java.io.ByteArrayOutputStream bytes=new java.io.ByteArrayOutputStream()){
                byte[] buffer=new byte[2048];int count;while((count=input.read(buffer))!=-1){if(bytes.size()+count>65536)throw new IOException("Remote identity too large");bytes.write(buffer,0,count);}text=bytes.toString("UTF-8");
            }
            JSONObject info=new JSONObject(text);String id=info.optString("source_id");
            if(info.optInt("protocol")!=1||!"amp-control".equals(info.optString("service"))||id.isEmpty()||!expected.isEmpty()&&!id.equals(expected))throw new IOException("Remote player identity changed or needs an update");
            return new JSONObject().put("id",id).put("base",base).put("kind","control").put("name",info.optString("name","AMP Verse player")).put("capabilities",new JSONObject().put("remote",true).put("player",true).put("dj",true)).put("password_required",info.optBoolean("password_required"));
        }
    }
    /** A launch/network edge performs metadata reads only, never playback commands. */
    void reconnectOffline()throws Exception{for(String role:new String[]{"listen","remote","library"}){JSONObject saved=registry.selected(role);if(saved!=null&&"offline".equals(saved.optString("status"))){reconnectSelected(true);return;}}}
    void reconnectSelected(){reconnectSelected(false);}
    void reconnectSelected(boolean networkChanged){
        if(!checking.compareAndSet(false,true)){if(networkChanged)pendingNetworkChange.set(true);return;}
        worker.execute(()->{try{
            SavedServerReconnect.run(registry,networkChanged,new SavedServerReconnect.Transport(){
                public JSONObject probe(JSONObject saved)throws Exception{
                    if("control".equals(saved.optString("kind")))return control(saved.getString("base"),saved.getString("id"));
                    if("receiver".equals(saved.optString("kind")))return ReceiverDiscovery.probe(saved.getString("base"));
                    LibraryDiscovery.Host host=LibraryDiscovery.probe(saved.getString("base"));return describe(host);
                }
                public java.util.List<JSONObject> discover()throws Exception{
                    java.util.List<JSONObject> records=new java.util.ArrayList<>();
                    for(LibraryDiscovery.Host host:LibraryDiscovery.find())records.add(describe(host));
                    for(ControlDiscovery.Server host:ControlDiscovery.find())try{records.add(control(host.url,""));}catch(IOException unavailable){android.util.Log.i("AMPServers","A discovered control source could not be verified");}
                    return records;
                }
            });
        }catch(Exception unavailable){android.util.Log.w("AMPServers","Saved server check could not finish",unavailable);}finally{checking.set(false);if(pendingNetworkChange.getAndSet(false))reconnectSelected(true);}});
    }
    void offline()throws Exception{
        JSONArray rows=registry.snapshot().getJSONArray("servers");
        for(int i=0;i<rows.length();i++)registry.state(rows.getJSONObject(i).getString("id"),"offline");
    }
    JSONObject command(String action,JSONObject args)throws Exception{
        switch(action){
            case "servers_read":return registry.snapshot();
            case "servers_select":registry.select(args.getString("role"),args.getString("id"));break;
            case "servers_rename":registry.rename(args.getString("id"),args.getString("name"));break;
            case "servers_remove":{
                String id=args.getString("id");JSONObject library=registry.selected("library");
                if(library!=null&&id.equals(library.getString("id"))){PlaylistSync.pause(app);if(!app.getSharedPreferences("server-registry",0).edit().putBoolean("initial-selection-disabled",true).commit())throw new IOException("Could not save server removal");}
                PlaylistSync.forgetServerCredential(app,id);registry.remove(id);break;
            }
            case "servers_observed":{JSONObject status=args.getJSONObject("status");registry.observe(status.getString("server_id"),status);break;}
            case "servers_disconnected":registry.state(args.getString("id"),"offline");break;
            case "servers_retry":{
                JSONObject saved=registry.server(args.getString("id"));if(saved==null)throw new IOException("Saved server removed");
                try{if("control".equals(saved.optString("kind")))registry.remember(control(saved.getString("base"),saved.getString("id")));else{LibraryDiscovery.Host host=LibraryDiscovery.probe(saved.getString("base"));if(!saved.getString("id").equals(host.server))throw new IOException("Saved server identity changed");remember(host);}}
                catch(Exception unavailable){registry.state(saved.getString("id"),"offline");throw unavailable;}break;
            }
            case "servers_control":{
                JSONObject record=control(args.getString("base"),args.optString("id"));registry.remember(record);
                if(args.has("password"))PlaylistSync.serverCredential(app,record.getString("id"),args.getString("password"));
                if(args.optBoolean("select"))registry.select("remote",record.getString("id"));
                break;
            }
            case "servers_access":{
                JSONObject saved=registry.server(args.getString("id"));if(saved==null)throw new IOException("Saved server removed");
                if("control".equals(saved.optString("kind")))registry.remember(control(saved.getString("base"),saved.getString("id")));
                else{LibraryDiscovery.Host host=LibraryDiscovery.probe(saved.getString("base"));if(!saved.getString("id").equals(host.server))throw new IOException("Saved server identity changed");remember(host);}
                return new JSONObject().put("server",registry.server(saved.getString("id"))).put("password",PlaylistSync.serverCredential(app,saved.getString("id")));
            }
            case "servers_add":{
                LibraryDiscovery.Host host=LibraryDiscovery.probe(args.getString("base"));
                String expected=args.optString("id");if(!expected.isEmpty()&&!expected.equals(host.server))throw new IOException("This address belongs to a different server");
                remember(host);if(args.has("role"))registry.select(args.getString("role"),host.server);break;
            }
            case "servers_refresh":
                offline();
                for(LibraryDiscovery.Host host:LibraryDiscovery.find())remember(host);
                for(ControlDiscovery.Server host:ControlDiscovery.find())registry.remember(control(host.url,""));
                break;
            default:throw new IllegalArgumentException("Unknown server action");
        }
        return registry.snapshot();
    }
}
