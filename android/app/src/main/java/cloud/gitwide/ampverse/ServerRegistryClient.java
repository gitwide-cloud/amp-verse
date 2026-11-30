package cloud.gitwide.ampverse;

import android.content.Context;
import android.database.ContentObserver;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import java.util.Set;
import java.util.concurrent.CopyOnWriteArraySet;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONObject;

/** Process-local subscribed view of the host registry, including separately installed add-ons. */
final class ServerRegistryClient {
    interface Listener {void changed(JSONObject snapshot,String error);}
    private static ServerRegistryClient instance;
    static synchronized ServerRegistryClient get(Context context){if(instance==null)instance=new ServerRegistryClient(context.getApplicationContext());return instance;}
    private final Context app;
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private final Set<Listener> listeners=new CopyOnWriteArraySet<>();
    private JSONObject snapshot;
    private String error="";
    private ServerRegistryClient(Context context){
        app=context;
        app.getContentResolver().registerContentObserver(Uri.parse("content://cloud.gitwide.ampverse.modules/servers"),true,new ContentObserver(main){@Override public void onChange(boolean self){refresh();}});
        refresh();
    }
    void listen(Listener listener){listeners.add(listener);main.post(()->listener.changed(snapshot,error));}
    void unlisten(Listener listener){listeners.remove(listener);}
    void refresh(){command("servers_read",null);}
    void disconnected(String id){if(id==null||id.isEmpty())return;try{command("servers_disconnected",new JSONObject().put("id",id));}catch(Exception invalid){android.util.Log.w("AMPServers","Could not share disconnected state",invalid);}}
    void command(String action,JSONObject args){worker.execute(()->{
        try{JSONObject value=ModuleRpc.call(app,action,args);main.post(()->publish(value,""));}
        catch(Exception failure){main.post(()->publish(snapshot,"Saved servers are unavailable. Open AMP Verse to reconnect."));}
    });}
    private void publish(JSONObject value,String message){snapshot=value;error=message;for(Listener listener:listeners)listener.changed(value,message);}
}
