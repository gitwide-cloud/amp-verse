package cloud.gitwide.ampverse;

import org.json.*;
import java.io.IOException;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.CopyOnWriteArraySet;

/** Durable server identity and role selection. No network, credentials or playback commands. */
final class ServerRegistry {
    interface Store {String read()throws Exception;void write(String json)throws Exception;}
    private final Store store;
    private JSONObject document;
    private final Map<String,String> states=new HashMap<>();
    private final Map<String,JSONObject> observations=new HashMap<>();
    private final Set<Runnable> listeners=new CopyOnWriteArraySet<>();
    private long revision;
    ServerRegistry(Store store)throws Exception{
        this.store=store;String saved=store.read();
        if(saved==null||saved.isEmpty())document=new JSONObject().put("version",1).put("servers",new JSONObject()).put("selected",new JSONObject());
        else{if(saved.getBytes(StandardCharsets.UTF_8).length>4*1024*1024)throw new IOException("Saved server list exceeds its limit");document=new JSONObject(saved);if(document.getInt("version")!=1||document.getJSONObject("servers").length()>1000)throw new IOException("Unsupported saved server list");document.getJSONObject("selected");}
        // A persisted connection is remembered, never assumed online after a restart.
    }
    void listen(Runnable listener){listeners.add(listener);}void unlisten(Runnable listener){listeners.remove(listener);}
    private void changed(){for(Runnable listener:listeners)listener.run();}
    private static String role(String value){if(!Arrays.asList("listen","remote","library").contains(value))throw new IllegalArgumentException("Unknown server role");return value;}
    private static String identity(String id){if(id==null||id.isEmpty()||id.length()>256||id.chars().anyMatch(Character::isISOControl))throw new IllegalArgumentException("Verified server identity required");return id;}
    static String base(String text)throws Exception{
        URI value=new URI(text.trim());String path=value.getPath();
        if(!Arrays.asList("http","https").contains(value.getScheme())||value.getHost()==null||value.getUserInfo()!=null||value.getQuery()!=null||value.getFragment()!=null||path!=null&&!path.isEmpty()&&!path.equals("/")||value.getPort()>65535)throw new IOException("Enter the server address without passwords or page paths");
        return new URI(value.getScheme(),null,value.getHost().toLowerCase(Locale.ROOT),value.getPort(),null,null,null).toString();
    }
    private void save(JSONObject next)throws Exception{
        String encoded=next.toString();if(encoded.getBytes(StandardCharsets.UTF_8).length>4*1024*1024)throw new IOException("Saved server list exceeds its limit");store.write(encoded);document=next;revision++;
    }
    /** Called only after the connection layer verifies the advertised identity anonymously. */
    void remember(JSONObject observed)throws Exception{
        String id=identity(observed.getString("id")),address=base(observed.getString("base"));boolean notify=false;
        synchronized(this){
            JSONObject next=new JSONObject(document.toString()),servers=next.getJSONObject("servers"),old=servers.optJSONObject(id),record=old==null?new JSONObject().put("id",id):new JSONObject(old.toString());
            if(old==null&&servers.length()>=1000)throw new IOException("Saved server list is full; remove an unused server first");
            record.put("base",address);
            if(observed.has("password_required"))record.put("password_required",observed.getBoolean("password_required"));
            for(String key:new String[]{"name","library_id","station_id","kind"})if(observed.has(key)&&!observed.optString(key).isEmpty()){String value=observed.getString(key);if(value.length()>256)throw new IOException("Server description is too long");record.put(key,value);}
            if(observed.has("capabilities")){
                JSONObject input=observed.getJSONObject("capabilities"),caps=new JSONObject();
                if(input.toString().length()>8192)throw new IOException("Server capabilities exceed their limit");
                for(Iterator<String> keys=input.keys();keys.hasNext();){String key=keys.next();if(key.matches("[a-z][a-z0-9_]{0,63}")&&!key.matches(".*(password|secret|token|credential).*"))caps.put(key,input.get(key));}
                record.put("capabilities",caps);
            }
            if(old==null||!old.toString().equals(record.toString())||!"online".equals(states.get(id))){record.put("last_seen",System.currentTimeMillis());servers.put(id,record);save(next);notify=true;}
            if(!"online".equals(states.put(id,"online"))&&!notify){revision++;notify=true;}
        }
        if(notify)changed();
        if(observed.has("observation"))observe(id,observed.getJSONObject("observation"));
    }
    void observe(String id,JSONObject snapshot)throws Exception{
        synchronized(this){
            JSONObject saved=document.getJSONObject("servers").optJSONObject(id);
            if(saved==null||!id.equals(snapshot.optString("server_id"))||!saved.optString("station_id").equals(snapshot.optString("station_id")))return;
            JSONObject source=snapshot.optJSONObject("casting");if(source==null)return;
            JSONObject casting=new JSONObject();for(String key:new String[]{"version","owner_server_id","owner_station_id","host_label","source_label","control_target"})if(source.has(key))casting.put(key,source.get(key));
            JSONArray outputs=new JSONArray(),incoming=source.optJSONArray("outputs");
            if(incoming!=null)for(int i=0;i<Math.min(16,incoming.length());i++){JSONObject input=incoming.optJSONObject(i);if(input==null)continue;JSONObject output=new JSONObject();for(String key:new String[]{"protocol","receiver_name","state","confirmed_active","controller_active"})if(input.has(key))output.put(key,input.get(key));outputs.put(output);}
            casting.put("outputs",outputs);if(casting.toString().length()>16384)throw new IOException("Casting status exceeds its limit");
            JSONObject value=new JSONObject().put("server_id",id).put("station_id",snapshot.optString("station_id")).put("running",snapshot.optBoolean("running")).put("casting",casting);
            JSONObject prior=observations.get(id);if(prior!=null&&prior.toString().equals(value.toString()))return;
            observations.put(id,value);revision++;
        }changed();
    }
    void select(String purpose,String id)throws Exception{
        purpose=role(purpose);identity(id);
        synchronized(this){if(!document.getJSONObject("servers").has(id))throw new IOException("Choose a remembered server first");if(id.equals(document.getJSONObject("selected").optString(purpose)))return;JSONObject next=new JSONObject(document.toString());next.getJSONObject("selected").put(purpose,id);save(next);}changed();
    }
    void clearSelection(String purpose)throws Exception{
        purpose=role(purpose);synchronized(this){if(!document.getJSONObject("selected").has(purpose))return;JSONObject next=new JSONObject(document.toString());next.getJSONObject("selected").remove(purpose);save(next);}changed();
    }
    synchronized JSONObject selected(String purpose)throws Exception{return server(document.getJSONObject("selected").optString(role(purpose)));}
    synchronized JSONObject server(String id)throws Exception{JSONObject value=document.getJSONObject("servers").optJSONObject(id);if(value==null)return null;JSONObject copy=new JSONObject(value.toString());copy.put("status",states.getOrDefault(id,"offline"));if("online".equals(states.get(id))&&observations.containsKey(id))copy.put("observation",new JSONObject(observations.get(id).toString()));return copy;}
    synchronized JSONObject snapshot()throws Exception{
        JSONObject servers=document.getJSONObject("servers");List<JSONObject> records=new ArrayList<>();for(Iterator<String> ids=servers.keys();ids.hasNext();)records.add(server(ids.next()));
        records.sort(Comparator.<JSONObject,Boolean>comparing(record->!"online".equals(record.optString("status"))).thenComparing(record->label(record).toLowerCase(Locale.ROOT)));
        return new JSONObject().put("version",1).put("revision",revision).put("servers",new JSONArray(records)).put("selected",new JSONObject(document.getJSONObject("selected").toString()));
    }
    static String label(JSONObject server){String alias=server.optString("alias");return alias.isEmpty()?server.optString("name","AMP Verse server"):alias;}
    void state(String id,String value)throws Exception{
        if(!Arrays.asList("online","offline","connecting","password_required").contains(value))throw new IllegalArgumentException("Invalid connection state");
        synchronized(this){if(!document.getJSONObject("servers").has(id)||value.equals(states.getOrDefault(id,"offline")))return;states.put(id,value);revision++;}changed();
    }
    void rename(String id,String name)throws Exception{
        String alias=name.trim();if(alias.getBytes(StandardCharsets.UTF_8).length>200)throw new IOException("Enter a name of at most 200 bytes");
        synchronized(this){JSONObject next=new JSONObject(document.toString()),record=next.getJSONObject("servers").optJSONObject(id);if(record==null)throw new IOException("Saved server is unavailable");if(alias.isEmpty())record.remove("alias");else record.put("alias",alias);save(next);}changed();
    }
    void remove(String id)throws Exception{
        synchronized(this){JSONObject next=new JSONObject(document.toString());if(next.getJSONObject("servers").remove(id)==null)return;JSONObject selected=next.getJSONObject("selected");for(String role:new String[]{"listen","remote","library"})if(id.equals(selected.optString(role)))selected.remove(role);save(next);states.remove(id);observations.remove(id);}changed();
    }
}
