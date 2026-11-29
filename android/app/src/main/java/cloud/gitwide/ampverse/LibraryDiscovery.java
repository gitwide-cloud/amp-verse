package cloud.gitwide.ampverse;

import java.io.*;
import java.net.*;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

/** Read-only library discovery. Never selects a station, requests playback, or carries credentials. */
final class LibraryDiscovery {
    static final class Host {
        final String base,server,library,name;final boolean passwordRequired;
        Host(String base,String server,String library,String name,boolean passwordRequired){this.base=base;this.server=server;this.library=library;this.name=name;this.passwordRequired=passwordRequired;}
        boolean matches(String server,String library){return this.server.equals(server)&&this.library.equals(library);}
    }
    interface Probe {Host read(String base)throws Exception;}
    interface Nearby {List<CastDiscovery.Server> find()throws Exception;}
    private static final okhttp3.OkHttpClient HTTP=new okhttp3.OkHttpClient.Builder().proxy(Proxy.NO_PROXY).followRedirects(false).followSslRedirects(false).connectTimeout(700,TimeUnit.MILLISECONDS).readTimeout(1000,TimeUnit.MILLISECONDS).callTimeout(1500,TimeUnit.MILLISECONDS).build();
    static String normalize(String value)throws Exception{
        if(!value.contains("://"))value="http://"+value;URI uri=new URI(value.trim());
        String host=uri.getHost();
        if(!Arrays.asList("http","https").contains(uri.getScheme())||host==null||uri.getUserInfo()!=null||uri.getQuery()!=null||uri.getFragment()!=null||!(uri.getPath().isEmpty()||uri.getPath().equals("/"))||host.equalsIgnoreCase("localhost")||host.startsWith("127.")||host.equals("0.0.0.0")||host.equals("[::]")||host.equals("[::1]"))throw new IOException("Enter the library server's LAN address");
        return new URI(uri.getScheme(),null,host,uri.getPort(),null,null,null).toString();
    }
    static Host fromStatus(String base,JSONObject status)throws Exception{
        if(status.has("catalog_state")&&!"ready".equals(status.optString("catalog_state")))throw new IOException("The server Library is loading. It will reconnect when ready.");
        if(status.isNull("server_id")||status.isNull("library_id"))throw new IOException("The server Library is not ready yet.");
        String server=status.optString("server_id"),library=status.optString("library_id");JSONObject caps=status.optJSONObject("capabilities");
        if(server.isEmpty()||library.isEmpty()||caps==null||!"library_path_v1".equals(caps.optString("player_track_refs"))||!"library_path_v1".equals(caps.optString("playlist_snapshot")))throw new IOException("This host does not offer the server library");
        JSONObject casting=status.optJSONObject("casting");String name=status.optString("host_label",casting==null?"":casting.optString("host_label"));
        return new Host(base,server,library,CastDiscovery.displayLabel(name,"Library server"),status.optBoolean("password_required"));
    }
    static Host probe(String value)throws Exception{
        String base=normalize(value);
        try(okhttp3.Response response=HTTP.newCall(new okhttp3.Request.Builder().url(base+"/api/status").build()).execute()){
            if(response.code()!=200||response.body()==null)throw new IOException("Library server unavailable");
            try(InputStream input=response.body().byteStream();ByteArrayOutputStream out=new ByteArrayOutputStream()){
                byte[] bytes=new byte[2048];int count;while((count=input.read(bytes))!=-1){if(out.size()+count>65536)throw new IOException("Library status is too large");out.write(bytes,0,count);}return fromStatus(base,new JSONObject(out.toString("UTF-8")));
            }
        }
    }
    static List<Host> find()throws Exception{
        List<CastDiscovery.Server> discovered=CastDiscovery.find();List<Host> hosts=new ArrayList<>();ExecutorService workers=Executors.newFixedThreadPool(3);CompletionService<Host> done=new ExecutorCompletionService<>(workers);List<Future<Host>> requests=new ArrayList<>();
        try{
            for(CastDiscovery.Server server:discovered)requests.add(done.submit(()->{Host host=probe(server.url);if(!server.id.startsWith(host.server+"/"))throw new IOException("Discovered server identity changed");return host;}));
            long deadline=System.nanoTime()+TimeUnit.SECONDS.toNanos(5);Set<String> seen=new HashSet<>();
            for(int i=0;i<requests.size();i++){long remaining=deadline-System.nanoTime();if(remaining<=0)break;Future<Host> ready=done.poll(remaining,TimeUnit.NANOSECONDS);if(ready==null)break;try{Host host=ready.get();if(seen.add(host.server+"/"+host.library))hosts.add(host);}catch(ExecutionException ignored){}}
            return hosts;
        }finally{for(Future<Host> request:requests)request.cancel(true);workers.shutdownNow();}
    }
    static List<Host> collections(List<Host> hosts){
        Map<String,Host> collections=new LinkedHashMap<>();for(Host host:hosts){Host previous=collections.get(host.library);if(previous==null||previous.passwordRequired&&!host.passwordRequired||previous.passwordRequired==host.passwordRequired&&host.server.compareTo(previous.server)<0)collections.put(host.library,host);}return new ArrayList<>(collections.values());
    }
    static Host automatic(List<Host> hosts){
        Set<String> libraries=new HashSet<>();for(Host host:hosts)libraries.add(host.library);if(libraries.size()!=1)return null;
        Host selected=null;for(Host host:hosts)if(!host.passwordRequired&&(selected==null||host.server.compareTo(selected.server)<0))selected=host;return selected;
    }
    static Host reconnect(String base,String server,String library)throws Exception{return reconnect(base,server,library,LibraryDiscovery::probe,CastDiscovery::find);}
    static Host reconnect(String base,String server,String library,Probe probe,Nearby nearby)throws Exception{
        try{Host remembered=probe.read(base);if(remembered.matches(server,library))return remembered;}catch(Exception unavailable){}
        for(CastDiscovery.Server candidate:nearby.find()){
            if(!candidate.id.startsWith(server+"/"))continue;
            try{Host found=probe.read(candidate.url);if(found.matches(server,library))return found;}catch(Exception unavailable){}
        }
        throw new IOException("Paired library is unavailable. Saved playlists and edits are kept; no other server was selected.");
    }
}
